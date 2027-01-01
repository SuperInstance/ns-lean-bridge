//! The audit aggregator: file-set walker, per-file records, declaration
//! sites, hazard findings, proof-graph-lite uses edges, summary, and the
//! byte-stable canonical JSON inventory + its SHA-256 digest.
//!
//! Byte-stability contract: `Inventory::to_json_pretty()` is a pure function
//! of (checkout contents, commit string). No timestamps, no absolute paths,
//! no filesystem order dependence: files are sorted by relative path, all
//! lists are sorted by their natural keys. The inventory digest is the
//! SHA-256 of exactly the bytes written to `inventory.json`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::json::Json;
use crate::lexer::{count_lines, lex, TokKind};
use crate::scan::{self, DeclSite};
use crate::sha256;

/// Schema id of the inventory document.
pub const SCHEMA_INVENTORY: &str = "ns-lean-bridge/inventory/v1";
/// Schema id of the uses-graph document (`graph.jsonl` lines).
pub const SCHEMA_GRAPH: &str = "ns-lean-bridge/graph/v1";
/// This crate's name (manifest subject).
pub const TOOL_NAME: &str = "ns-lean-bridge";
/// This crate's version (manifest subject).
pub const TOOL_VERSION: &str = "0.1.0";

/// Default declared byte budget for `.lean` content (40 MiB). Auditing
/// refuses to run past the budget unless `--no-budget` (fail loudly, never
/// silently truncate an audit).
pub const DEFAULT_LEAN_BUDGET_BYTES: u64 = 40 * 1024 * 1024;

/// One file of the audited tree.
#[derive(Debug)]
pub struct FileRecord {
    /// Path relative to the audit root, `/`-separated.
    pub path: String,
    /// File size in bytes.
    pub bytes: u64,
    /// SHA-256 of the file bytes, 64 lowercase hex.
    pub sha256: String,
    /// Lines (`.lean` files only; other files 0).
    pub loc: u32,
    /// True for `.lean` files (analyzed); false for other files (recorded).
    pub lean: bool,
    /// Declaration counts by kind (`.lean` only).
    pub decl_counts: BTreeMap<String, u64>,
    /// Hazard counts by kind (`.lean` only).
    pub hazard_counts: BTreeMap<String, u64>,
    /// 1-based lines of every sorry-family finding (`.lean` only).
    pub sorry_lines: Vec<u32>,
    /// Names of `axiom` declarations in this file (`.lean` only).
    pub axioms: Vec<String>,
    /// Lexical coverage diagnostics (unterminated constructs).
    pub lex_diags: u32,
}

/// One declaration site (inventory form).
#[derive(Debug)]
pub struct DeclRecord {
    /// File path relative to the audit root.
    pub file: String,
    /// 1-based line of the declaration head.
    pub line: u32,
    /// Head kind (see [`crate::scan::DECL_KINDS`]).
    pub kind: String,
    /// Name as written (None for anonymous example/instance).
    pub name: Option<String>,
    /// Namespace-resolved FQN.
    pub fqn: Option<String>,
}

/// One hazard finding (inventory form).
#[derive(Debug)]
pub struct HazardRecord {
    /// File path relative to the audit root.
    pub file: String,
    /// 1-based line.
    pub line: u32,
    /// Canonical hazard kind (see [`crate::scan::HAZARD_KINDS`]).
    pub kind: String,
    /// Optional detail (option name, axiom name, referenced target, …).
    pub detail: String,
}

/// One proof-graph-lite uses edge: the declaration in `from_file` (head line
/// `from_line`) references the declaration named `to`.
#[derive(Debug)]
pub struct EdgeRecord {
    /// File of the using declaration.
    pub from_file: String,
    /// 1-based line of the using declaration's head.
    pub from_line: u32,
    /// FQN of the using declaration when known.
    pub from_decl: Option<String>,
    /// Name of the used declaration (as referenced).
    pub to: String,
    /// `fqn` = reference matched a known FQN exactly; `bare` = matched a
    /// bare name (ambiguous across namespaces by design of the lite graph).
    pub match_kind: &'static str,
}

/// A completed audit inventory.
#[derive(Debug)]
pub struct Inventory {
    /// Audit root as given to the CLI (NOT part of the digest; recorded for
    /// humans in run output, not in inventory.json).
    pub root_label: String,
    /// Pinned commit string (part of the digest; empty string allowed).
    pub commit: String,
    /// Every file of the tree, sorted by relative path.
    pub files: Vec<FileRecord>,
    /// Every declaration site, in file then line order.
    pub declarations: Vec<DeclRecord>,
    /// Every hazard finding, in file then line order.
    pub hazards: Vec<HazardRecord>,
    /// Deduplicated, sorted proof-graph-lite uses edges.
    pub edges: Vec<EdgeRecord>,
    /// Total `.lean` bytes vs the declared budget.
    pub lean_bytes: u64,
    /// Declared `.lean` byte budget (0 = unlimited).
    pub lean_budget_bytes: u64,
}

/// Audit errors.
#[derive(Debug)]
pub enum AuditError {
    /// Filesystem error.
    Io(std::io::Error),
    /// The audit root is not a directory.
    NotADirectory(String),
    /// `.lean` content exceeds the declared byte budget.
    BudgetExceeded {
        /// Actual `.lean` bytes found.
        lean_bytes: u64,
        /// Declared budget that was exceeded.
        budget: u64,
    },
    /// A `.lean` file is not valid UTF-8.
    NonUtf8Lean(String),
    /// Relative-path computation failed.
    StripPrefix(std::path::StripPrefixError),
}

impl std::fmt::Display for AuditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuditError::Io(e) => write!(f, "io error: {e}"),
            AuditError::NotADirectory(p) => write!(f, "not a directory: {p}"),
            AuditError::BudgetExceeded { lean_bytes, budget } => write!(
                f,
                ".lean content {lean_bytes} bytes exceeds declared budget {budget} bytes \
                 (use --no-budget to audit anyway)"
            ),
            AuditError::NonUtf8Lean(p) => write!(f, "lean file is not valid UTF-8: {p}"),
            AuditError::StripPrefix(e) => write!(f, "strip prefix error: {e}"),
        }
    }
}

impl std::error::Error for AuditError {}

/// One `.lean` file kept in memory for the graph pass.
struct LeanSource {
    rel: String,
    src: String,
    decls: Vec<DeclSite>,
}

/// Collect every regular file under `root`, sorted by relative path.
fn walk_files(root: &Path) -> Result<Vec<(String, std::path::PathBuf)>, AuditError> {
    if !root.is_dir() {
        return Err(AuditError::NotADirectory(root.display().to_string()));
    }
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir).map_err(AuditError::Io)?;
        let mut here: Vec<std::path::PathBuf> = Vec::new();
        for entry in entries {
            let entry = entry.map_err(AuditError::Io)?;
            here.push(entry.path());
        }
        here.sort();
        for path in here {
            let md = std::fs::metadata(&path).map_err(AuditError::Io)?;
            if md.is_dir() {
                stack.push(path);
            } else if md.is_file() {
                let rel = path.strip_prefix(root).map_err(AuditError::StripPrefix)?;
                let mut s = String::new();
                for comp in rel.components() {
                    if let std::path::Component::Normal(c) = comp {
                        s.push_str(&c.to_string_lossy());
                        s.push('/');
                    }
                }
                s.pop(); // strip trailing '/'
                out.push((s, path));
            }
        }
    }
    out.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    Ok(out)
}

/// Audit a checkout: walk, scan `.lean` files, build the uses graph.
pub fn audit_tree(
    root: &Path,
    commit: &str,
    lean_budget_bytes: u64,
) -> Result<Inventory, AuditError> {
    let files = walk_files(root)?;

    let mut file_records: Vec<FileRecord> = Vec::new();
    let mut declarations: Vec<DeclRecord> = Vec::new();
    let mut hazards: Vec<HazardRecord> = Vec::new();
    let mut lean_sources: Vec<LeanSource> = Vec::new();
    let mut lean_bytes: u64 = 0;

    for (rel, path) in &files {
        let data = std::fs::read(path).map_err(AuditError::Io)?;
        let digest = sha256::hex(&sha256::sha256(&data));
        let lean = rel.ends_with(".lean");
        let mut rec = FileRecord {
            path: rel.clone(),
            bytes: data.len() as u64,
            sha256: digest,
            loc: 0,
            lean,
            decl_counts: BTreeMap::new(),
            hazard_counts: BTreeMap::new(),
            sorry_lines: Vec::new(),
            axioms: Vec::new(),
            lex_diags: 0,
        };
        if lean {
            let src =
                std::str::from_utf8(&data).map_err(|_| AuditError::NonUtf8Lean(rel.clone()))?;
            lean_bytes += data.len() as u64;
            rec.loc = count_lines(src);
            let fs = scan::scan_file(src);
            rec.lex_diags = fs.diags.len() as u32;
            for d in &fs.decls {
                *rec.decl_counts.entry(d.kind.to_string()).or_insert(0) += 1;
                if d.kind == "axiom" {
                    if let Some(nm) = d.name.as_ref() {
                        rec.axioms.push(nm.clone());
                    }
                }
                declarations.push(DeclRecord {
                    file: rel.clone(),
                    line: d.line,
                    kind: d.kind.to_string(),
                    name: d.name.clone(),
                    fqn: d.fqn.clone(),
                });
            }
            for f in &fs.findings {
                *rec.hazard_counts.entry(f.kind.to_string()).or_insert(0) += 1;
                if f.kind == "sorry" || f.kind == "sorry_in_instance" || f.kind == "sorry_ax" {
                    rec.sorry_lines.push(f.line);
                }
                hazards.push(HazardRecord {
                    file: rel.clone(),
                    line: f.line,
                    kind: f.kind.to_string(),
                    detail: f.detail.clone(),
                });
            }
            lean_sources.push(LeanSource {
                rel: rel.clone(),
                src: src.to_string(),
                decls: fs.decls,
            });
        }
        file_records.push(rec);
    }

    if lean_budget_bytes > 0 && lean_bytes > lean_budget_bytes {
        return Err(AuditError::BudgetExceeded {
            lean_bytes,
            budget: lean_budget_bytes,
        });
    }

    let edges = build_edges(&lean_sources, &declarations);

    Ok(Inventory {
        root_label: root.display().to_string(),
        commit: commit.to_string(),
        files: file_records,
        declarations,
        hazards,
        edges,
        lean_bytes,
        lean_budget_bytes,
    })
}

/// Proof-graph-lite: for every declaration site, scan the token span up to
/// the next declaration head (or EOF) for identifiers matching a known
/// declaration name (FQN or bare). Edges are deduplicated and sorted.
fn build_edges(lean_sources: &[LeanSource], declarations: &[DeclRecord]) -> Vec<EdgeRecord> {
    let mut fqn_set: BTreeSet<String> = BTreeSet::new();
    let mut bare_set: BTreeSet<String> = BTreeSet::new();
    for d in declarations {
        if let Some(f) = d.fqn.as_ref() {
            fqn_set.insert(f.clone());
        }
        if let Some(n) = d.name.as_ref() {
            bare_set.insert(n.clone());
        }
    }

    let mut edges: BTreeSet<(String, u32, Option<String>, String, &'static str)> = BTreeSet::new();

    for ls in lean_sources {
        let (toks, _diags) = lex(&ls.src);
        for (i, d) in ls.decls.iter().enumerate() {
            let span_end = ls.decls.get(i + 1).map(|nx| nx.start).unwrap_or(usize::MAX);
            // Tokens are sorted by start; binary-search the first candidate.
            let mut lo = 0usize;
            let mut hi = toks.len();
            while lo < hi {
                let mid = (lo + hi) / 2;
                if toks[mid].start < d.start {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            let mut t = lo;
            while t < toks.len() && toks[t].start < span_end {
                let tok = toks[t];
                if tok.kind == TokKind::Ident {
                    let text = tok.text(&ls.src);
                    let is_head = scan::is_decl_head(text).is_some();
                    let is_own_name = d.name.as_deref() == Some(text);
                    if !is_head && !is_own_name {
                        if fqn_set.contains(text) {
                            edges.insert((
                                ls.rel.clone(),
                                d.line,
                                d.fqn.clone(),
                                text.to_string(),
                                "fqn",
                            ));
                        } else if bare_set.contains(text) {
                            edges.insert((
                                ls.rel.clone(),
                                d.line,
                                d.fqn.clone(),
                                text.to_string(),
                                "bare",
                            ));
                        }
                    }
                }
                t += 1;
            }
        }
    }

    edges
        .into_iter()
        .map(
            |(from_file, from_line, from_decl, to, match_kind)| EdgeRecord {
                from_file,
                from_line,
                from_decl,
                to,
                match_kind,
            },
        )
        .collect()
}

impl Inventory {
    /// Canonical pretty JSON (deterministic; the digest binds to these bytes).
    pub fn to_json_pretty(&self) -> String {
        self.to_json().to_pretty()
    }

    fn to_json(&self) -> Json {
        let mut decl_by_kind: BTreeMap<String, u64> = BTreeMap::new();
        let mut hazard_by_kind: BTreeMap<String, u64> = BTreeMap::new();
        let mut axioms_all: BTreeSet<String> = BTreeSet::new();
        let mut sorry_total: u64 = 0;
        for d in &self.declarations {
            *decl_by_kind.entry(d.kind.clone()).or_insert(0) += 1;
        }
        for h in &self.hazards {
            *hazard_by_kind.entry(h.kind.clone()).or_insert(0) += 1;
            if h.kind == "axiom" && !h.detail.is_empty() {
                axioms_all.insert(h.detail.clone());
            }
            if h.kind == "sorry" || h.kind == "sorry_in_instance" || h.kind == "sorry_ax" {
                sorry_total += 1;
            }
        }
        for f in &self.files {
            for a in &f.axioms {
                axioms_all.insert(a.clone());
            }
        }

        let files_json = Json::arr(
            self.files
                .iter()
                .map(|f| {
                    Json::obj([
                        ("path", Json::Str(f.path.clone())),
                        ("bytes", Json::Int(f.bytes as i64)),
                        ("sha256", Json::Str(f.sha256.clone())),
                        ("loc", Json::Int(f.loc as i64)),
                        ("lean", Json::Bool(f.lean)),
                        ("decl_counts", map_json(&f.decl_counts)),
                        ("hazard_counts", map_json(&f.hazard_counts)),
                        ("sorry_lines", u32_array(&f.sorry_lines)),
                        ("axioms", str_array(&f.axioms)),
                        ("lex_diags", Json::Int(f.lex_diags as i64)),
                    ])
                })
                .collect(),
        );

        let decls_json = Json::arr(
            self.declarations
                .iter()
                .map(|d| {
                    Json::obj([
                        ("file", Json::Str(d.file.clone())),
                        ("line", Json::Int(d.line as i64)),
                        ("kind", Json::Str(d.kind.clone())),
                        ("name", opt_json(&d.name)),
                        ("fqn", opt_json(&d.fqn)),
                    ])
                })
                .collect(),
        );

        let hazards_json = Json::arr(
            self.hazards
                .iter()
                .map(|h| {
                    Json::obj([
                        ("file", Json::Str(h.file.clone())),
                        ("line", Json::Int(h.line as i64)),
                        ("kind", Json::Str(h.kind.clone())),
                        ("detail", Json::Str(h.detail.clone())),
                    ])
                })
                .collect(),
        );

        let edges_json = Json::arr(
            self.edges
                .iter()
                .map(|e| {
                    Json::obj([
                        ("from_file", Json::Str(e.from_file.clone())),
                        ("from_line", Json::Int(e.from_line as i64)),
                        ("from_decl", opt_json(&e.from_decl)),
                        ("to", Json::Str(e.to.clone())),
                        ("match", Json::Str(e.match_kind.to_string())),
                    ])
                })
                .collect(),
        );

        let lean_file_count = self.files.iter().filter(|f| f.lean).count();
        let total_loc: u64 = self.files.iter().map(|f| f.loc as u64).sum();

        Json::obj([
            ("schema", Json::Str(SCHEMA_INVENTORY.to_string())),
            (
                "tool",
                Json::obj([
                    ("name", Json::Str(TOOL_NAME.to_string())),
                    ("version", Json::Str(TOOL_VERSION.to_string())),
                ]),
            ),
            (
                "target",
                Json::obj([("commit", Json::Str(self.commit.clone()))]),
            ),
            (
                "budget",
                Json::obj([
                    ("lean_bytes", Json::Int(self.lean_bytes as i64)),
                    (
                        "lean_budget_bytes",
                        Json::Int(self.lean_budget_bytes as i64),
                    ),
                ]),
            ),
            (
                "summary",
                Json::obj([
                    ("file_count", Json::Int(self.files.len() as i64)),
                    ("lean_file_count", Json::Int(lean_file_count as i64)),
                    ("total_loc", Json::Int(total_loc as i64)),
                    ("decl_by_kind", map_json(&decl_by_kind)),
                    ("hazard_by_kind", map_json(&hazard_by_kind)),
                    ("sorry_family_total", Json::Int(sorry_total as i64)),
                    (
                        "axiom_names",
                        str_array(&axioms_all.into_iter().collect::<Vec<String>>()),
                    ),
                    ("edge_count", Json::Int(self.edges.len() as i64)),
                ]),
            ),
            ("files", files_json),
            ("declarations", decls_json),
            ("hazards", hazards_json),
            ("edges", edges_json),
        ])
    }

    /// SHA-256 digest of the canonical inventory bytes.
    pub fn digest_hex(&self) -> String {
        let bytes = self.to_json_pretty().into_bytes();
        sha256::hex(&sha256::sha256(&bytes))
    }
}

fn map_json(m: &BTreeMap<String, u64>) -> Json {
    Json::Object(
        m.iter()
            .map(|(k, v)| (k.clone(), Json::Int(*v as i64)))
            .collect(),
    )
}

fn str_array(v: &[String]) -> Json {
    Json::Array(v.iter().map(|s| Json::Str(s.clone())).collect())
}

fn u32_array(v: &[u32]) -> Json {
    Json::Array(v.iter().map(|x| Json::Int(*x as i64)).collect())
}

fn opt_json(v: &Option<String>) -> Json {
    match v {
        Some(s) => Json::Str(s.clone()),
        None => Json::Null,
    }
}
