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

/// Keywords that introduce a local binder in the immediately following
/// identifier token. Within one declaration's span, names bound by these
/// are shadowed locals, not references to same-named declarations
/// (M4 audit #13: `have x :=` / `let x :=` produced spurious edges when
/// another file declared a declaration literally named `x`).
const BINDER_INTROS: &[&str] = &["have", "let", "fun", "obtain", "intro", "assume"];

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
    /// Name of the used declaration (as referenced; for dot-notation
    /// fallback edges, the head segment of the dotted reference).
    pub to: String,
    /// Match tier (M4 audit #13 demotion rule): `fqn` = a QUALIFIED
    /// (dotted) reference matched a known FQN exactly; `bare` = any
    /// single-segment name match (even against a top-level FQN, which is
    /// indistinguishable from a bare use) or a dot-notation head.
    /// Cross-file bare-name matches are namespace-ambiguous by design.
    pub match_kind: &'static str,
}

/// A symlink encountered during the walk. Symlinks are NEVER followed
/// (M4 audit bypass #4: an out-of-root `.lean` link was previously walked,
/// read and inventoried as a tree member); each is recorded here with its
/// target so the exclusion itself is auditable.
#[derive(Debug)]
pub struct SkippedSymlink {
    /// Path of the link, relative to the audit root, `/`-separated.
    pub path: String,
    /// Link target as written (may be absolute or outside the root).
    pub target: String,
}

/// A completed audit inventory.
#[derive(Debug)]
pub struct Inventory {
    /// Audit root as given to the CLI (NOT part of the digest; recorded for
    /// humans in run output, not in inventory.json).
    pub root_label: String,
    /// Pinned commit string (part of the digest; empty string allowed).
    pub commit: String,
    /// Every file of the tree, sorted by relative path. `.git`
    /// directories and their contents are excluded (byte-stability
    /// contract = tracked source only, M4 audit hole #27); symlinks are
    /// not files here — see `symlinks_skipped`.
    pub files: Vec<FileRecord>,
    /// Symlinks skipped during the walk, sorted by relative path.
    pub symlinks_skipped: Vec<SkippedSymlink>,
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

/// Walk output: `(relative path, absolute path)` pairs for every included
/// regular file.
type WalkedFiles = Vec<(String, std::path::PathBuf)>;

/// Path of `path` relative to `root`, `/`-separated.
fn rel_of(root: &Path, path: &Path) -> Result<String, AuditError> {
    let rel = path.strip_prefix(root).map_err(AuditError::StripPrefix)?;
    let mut s = String::new();
    for comp in rel.components() {
        if let std::path::Component::Normal(c) = comp {
            s.push_str(&c.to_string_lossy());
            s.push('/');
        }
    }
    s.pop(); // strip trailing '/'
    Ok(s)
}

/// Collect every regular file under `root`, sorted by relative path.
///
/// Walk hygiene (M4 audit bypasses #4/#26, hole #27):
///
/// - symlinks are never followed (lstat semantics): a symlink to a file
///   outside the root is recorded in the returned skip list with its
///   target instead of being read, and a directory symlink is never
///   descended (which also closes the unbounded-loop hazard, ledger #30);
/// - any entry named `.git` is excluded entirely: the inventory and its
///   digest are functions of the tracked source only, so git metadata
///   churn (a refreshed `.git/index`) cannot move the byte-stability
///   digest; other git plumbing files (`.gitignore`, `.gitattributes`)
///   are regular tracked source and stay in scope.
fn walk_files(root: &Path) -> Result<(WalkedFiles, Vec<SkippedSymlink>), AuditError> {
    if !root.is_dir() {
        return Err(AuditError::NotADirectory(root.display().to_string()));
    }
    let mut out = Vec::new();
    let mut skipped: Vec<SkippedSymlink> = Vec::new();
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
            if path.file_name().and_then(|n| n.to_str()) == Some(".git") {
                continue;
            }
            let md = std::fs::symlink_metadata(&path).map_err(AuditError::Io)?;
            if md.file_type().is_symlink() {
                let target = std::fs::read_link(&path)
                    .map(|t| t.to_string_lossy().to_string())
                    .unwrap_or_default();
                skipped.push(SkippedSymlink {
                    path: rel_of(root, &path)?,
                    target,
                });
                continue; // NEVER followed.
            }
            if md.is_dir() {
                stack.push(path);
            } else if md.is_file() {
                let s = rel_of(root, &path)?;
                out.push((s, path));
            }
        }
    }
    out.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    skipped.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    Ok((out, skipped))
}

/// Audit a checkout: walk, scan `.lean` files, build the uses graph.
pub fn audit_tree(
    root: &Path,
    commit: &str,
    lean_budget_bytes: u64,
) -> Result<Inventory, AuditError> {
    let (files, symlinks_skipped) = walk_files(root)?;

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
            let src_raw =
                std::str::from_utf8(&data).map_err(|_| AuditError::NonUtf8Lean(rel.clone()))?;
            // scan_file strips a leading BOM itself (and records a
            // bom_stripped diagnostic); store the same normalized source
            // so declaration offsets and graph tokens share coordinates.
            let src = scan::strip_bom(src_raw).0;
            lean_bytes += data.len() as u64;
            rec.loc = count_lines(src);
            let fs = scan::scan_file(src_raw);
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
        symlinks_skipped,
        declarations,
        hazards,
        edges,
        lean_bytes,
        lean_budget_bytes,
    })
}

/// Match a reference token against the known declaration names.
///
/// Tier rules (M4 audit #13):
/// 1. a QUALIFIED (dotted) reference equal to a known FQN -> `fqn`;
/// 2. any other name match (single-segment, even when it equals a
///    top-level FQN — indistinguishable from a bare use) -> `bare`;
/// 3. dot-notation fallback: the HEAD segment of an otherwise-unknown
///    dotted reference matches a known name -> `bare` edge to the head
///    (M4: `mkS.val` produced no edge at all).
fn match_edge<'s>(
    text: &'s str,
    fqn_set: &'s BTreeSet<String>,
    bare_set: &BTreeSet<String>,
) -> Option<(&'s str, &'static str)> {
    if text.contains('.') && fqn_set.contains(text) {
        Some((text, "fqn"))
    } else if fqn_set.contains(text) || bare_set.contains(text) {
        Some((text, "bare"))
    } else if let Some(dot) = text.find('.') {
        let head = &text[..dot];
        if fqn_set.contains(head) || bare_set.contains(head) {
            Some((head, "bare"))
        } else {
            None
        }
    } else {
        None
    }
}

/// Proof-graph-lite: for every declaration site, scan the token span up to
/// the next declaration head (or EOF) for identifiers matching a known
/// declaration name (FQN or bare), excluding local-binder shadowings and
/// including dot-notation heads. Edges are deduplicated and sorted.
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
            // Pass 1: collect local binder names introduced in this span
            // (M4 #13): `have x :=`, `let x :=`, `fun x =>` … Names bound
            // here are shadowed locals; later uses of the same text refer
            // to the local, not to a same-named declaration elsewhere.
            let mut bound: BTreeSet<&str> = BTreeSet::new();
            let mut prev_ident: Option<&str> = None;
            let mut u = lo;
            while u < toks.len() && toks[u].start < span_end {
                if toks[u].kind == TokKind::Ident {
                    let tx = toks[u].text(&ls.src);
                    if let Some(p) = prev_ident {
                        if BINDER_INTROS.contains(&p) {
                            bound.insert(tx);
                        }
                    }
                    prev_ident = Some(tx);
                }
                u += 1;
            }
            // Pass 2: emit edges.
            let mut t = lo;
            while t < toks.len() && toks[t].start < span_end {
                let tok = toks[t];
                if tok.kind == TokKind::Ident {
                    let text = tok.text(&ls.src);
                    let is_head = scan::is_decl_head(text).is_some();
                    let is_own_name = d.name.as_deref() == Some(text);
                    if !is_head && !is_own_name && !bound.contains(text) {
                        if let Some((to, match_kind)) = match_edge(text, &fqn_set, &bare_set) {
                            edges.insert((
                                ls.rel.clone(),
                                d.line,
                                d.fqn.clone(),
                                to.to_string(),
                                match_kind,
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
                "scope",
                Json::obj([
                    ("evidence_only", Json::Bool(true)),
                    (
                        "soundness",
                        Json::Str(
                            "none: lexical triage only; no math-correctness claims".to_string(),
                        ),
                    ),
                    ("method", Json::Str("lexical".to_string())),
                    ("known_limits", Json::Str("KNOWN-LIMITS.md".to_string())),
                    (
                        "excluded",
                        Json::arr(vec![
                            Json::Str(
                                ".git directories (byte-stability = tracked source only)"
                                    .to_string(),
                            ),
                            Json::Str(
                                "symlinks (never followed; listed in symlinks_skipped)".to_string(),
                            ),
                            Json::Str("non-.lean files (recorded, not scanned)".to_string()),
                        ]),
                    ),
                ]),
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
            (
                "symlinks_skipped",
                Json::arr(
                    self.symlinks_skipped
                        .iter()
                        .map(|s| {
                            Json::obj([
                                ("path", Json::Str(s.path.clone())),
                                ("target", Json::Str(s.target.clone())),
                            ])
                        })
                        .collect(),
                ),
            ),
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
