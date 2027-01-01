//! ns-lean-bridge CLI — the re-verify contract:
//!
//! - `audit <root> --commit <sha>`: walk + scan + inventory + graph + MAV2
//!   manifest; prints the byte-stable inventory digest.
//! - `verify <root> --commit <sha> [--out <dir>]`: re-run the audit in memory
//!   and compare digests (and bytes, when `<dir>/inventory.json` exists).
//! - `tree-digest <dir>`: MAV2 tree digest of a directory.
//! - `digest <file>`: SHA-256 of a file's bytes (spot-check pinned artifacts).
//! - `schema`: print schema ids + hazard taxonomy.
//!
//! Exit codes: 0 = ok, 1 = usage/IO error, 2 = verify FAIL,
//! 3 = verify MISSING-ARTIFACT (no stored inventory to compare against —
//! verify never fails open, M4 audit hole #28).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ns_lean_bridge::inventory::{
    audit_tree, Inventory, DEFAULT_LEAN_BUDGET_BYTES, SCHEMA_GRAPH, SCHEMA_INVENTORY, TOOL_NAME,
    TOOL_VERSION,
};
use ns_lean_bridge::manifest::{Mav2, Provides, TreeDir};
use ns_lean_bridge::sha256;
use ns_lean_bridge::tree::{tree_digest_hex, TreeFile};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        usage();
        return ExitCode::from(1);
    }
    match args[0].as_str() {
        "audit" => match cmd_audit(&args[1..]) {
            Ok(code) => code,
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::from(1)
            }
        },
        "verify" => match cmd_verify(&args[1..]) {
            Ok(code) => code,
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::from(1)
            }
        },
        "tree-digest" => cmd_tree_digest(&args[1..]),
        "digest" => cmd_digest(&args[1..]),
        "schema" => cmd_schema(),
        "-h" | "--help" | "help" => {
            usage();
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("error: unknown subcommand '{other}'");
            usage();
            ExitCode::from(1)
        }
    }
}

fn usage() {
    eprintln!("ns-lean-bridge {TOOL_VERSION} — Lean-source trust auditor (evidence only; no math-correctness claims)");
    eprintln!();
    eprintln!("USAGE:");
    eprintln!("  ns-lean-bridge audit <root> --commit <sha> [--out <dir>] [--manifest-root <dir>]");
    eprintln!("                        [--max-mib <N>] [--no-budget]");
    eprintln!("      --manifest-root: base dir for the manifest's relative artifact paths");
    eprintln!("                        (MAV2 forbids `..`, so it must reach --out without");
    eprintln!("                        climbing above itself); default: --out itself");
    eprintln!("  ns-lean-bridge verify <root> --commit <sha> [--out <dir>]");
    eprintln!("      verify exits: 0 = PASS, 2 = FAIL, 3 = MISSING-ARTIFACT (no stored");
    eprintln!("      inventory to compare against; verify never fails open).");
    eprintln!("  ns-lean-bridge tree-digest <dir>");
    eprintln!("  ns-lean-bridge digest <file>");
    eprintln!("  ns-lean-bridge schema");
}

struct AuditArgs {
    root: PathBuf,
    commit: String,
    out: PathBuf,
    manifest_root: Option<PathBuf>,
    max_mib: u64,
    no_budget: bool,
}

fn parse_audit_args(args: &[String]) -> Result<AuditArgs, String> {
    let mut root: Option<PathBuf> = None;
    let mut commit: Option<String> = None;
    let mut out = PathBuf::from("audit-output");
    let mut manifest_root: Option<PathBuf> = None;
    let mut max_mib: u64 = 40;
    let mut no_budget = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--commit" => {
                i += 1;
                if i >= args.len() {
                    return Err("--commit needs a value".into());
                }
                commit = Some(args[i].clone());
            }
            "--out" => {
                i += 1;
                if i >= args.len() {
                    return Err("--out needs a value".into());
                }
                out = PathBuf::from(&args[i]);
            }
            "--manifest-root" => {
                i += 1;
                if i >= args.len() {
                    return Err("--manifest-root needs a value".into());
                }
                manifest_root = Some(PathBuf::from(&args[i]));
            }
            "--max-mib" => {
                i += 1;
                if i >= args.len() {
                    return Err("--max-mib needs a value".into());
                }
                max_mib = args[i].parse().map_err(|_| "--max-mib must be a number")?;
            }
            "--no-budget" => no_budget = true,
            other => {
                if root.is_none() && !other.starts_with('-') {
                    root = Some(PathBuf::from(other));
                } else {
                    return Err(format!("unexpected argument '{other}'"));
                }
            }
        }
        i += 1;
    }
    let root = root.ok_or("missing <root> checkout path".to_string())?;
    let commit = commit.unwrap_or_default();
    Ok(AuditArgs {
        root,
        commit,
        out,
        manifest_root,
        max_mib,
        no_budget,
    })
}

/// Relative path of `target` with respect to `base` (both canonicalized).
/// Returns None when the paths cannot be expressed without `..` — MAV2
/// forbids `..` segments.
fn rel_path(base: &Path, target: &Path) -> Option<String> {
    let base_c = base.canonicalize().ok()?;
    let target_c = target.canonicalize().ok()?;
    let comps = |p: &Path| -> Vec<String> {
        let mut v = Vec::new();
        for c in p.components() {
            if let std::path::Component::Normal(n) = c {
                v.push(n.to_string_lossy().to_string());
            }
        }
        v
    };
    let t = comps(&target_c);
    let b = comps(&base_c);
    let mut common = 0;
    while common < t.len() && common < b.len() && t[common] == b[common] {
        common += 1;
    }
    let mut out = String::new();
    for _ in common..b.len() {
        out.push_str("../");
    }
    for seg in &t[common..] {
        out.push_str(seg);
        out.push('/');
    }
    if out.ends_with('/') {
        out.pop();
    }
    if out.is_empty() {
        out = ".".to_string();
    }
    Some(out)
}

fn run_audit(a: &AuditArgs) -> Result<(Inventory, String, Vec<u8>), String> {
    // `--no-budget` => 0 (unlimited). `--max-mib N` => N MiB, with N=0
    // meaning a 1-byte budget (any lean content fails loudly).
    let budget = if a.no_budget {
        0
    } else {
        a.max_mib.saturating_mul(1024 * 1024).max(1)
    };
    let inv = audit_tree(&a.root, &a.commit, budget).map_err(|e| e.to_string())?;
    let json = inv.to_json_pretty() + "\n";
    let digest = sha256::hex(&sha256::sha256(json.as_bytes()));
    Ok((inv, digest, json.into_bytes()))
}

fn cmd_audit(args: &[String]) -> Result<ExitCode, String> {
    let a = parse_audit_args(args)?;

    // Re-verify hygiene: warn when artifacts would land inside the audited
    // tree — subsequent runs would then inventory the artifacts themselves
    // and break the byte-stability contract.
    let root_c = a.root.canonicalize().ok();
    let out_probe = if a.out.is_dir() {
        a.out.canonicalize().ok()
    } else {
        a.out.parent().and_then(|p| p.canonicalize().ok())
    };
    if let Some(r) = root_c {
        if let Some(o) = out_probe {
            if o.starts_with(&r) {
                eprintln!(
                    "warning: --out ({}) is inside the audit root ({}); later runs \
                     will inventory the artifacts themselves and break re-verify \
                     byte-stability. Use an --out directory outside the root.",
                    a.out.display(),
                    a.root.display()
                );
            }
        }
    }

    let (inv, digest, json_bytes) = run_audit(&a)?;

    std::fs::create_dir_all(&a.out).map_err(|e| e.to_string())?;
    let inv_path = a.out.join("inventory.json");
    std::fs::write(&inv_path, &json_bytes).map_err(|e| e.to_string())?;

    // graph.jsonl: one compact JSON object per edge.
    let mut graph = String::new();
    for e in &inv.edges {
        graph.push_str(
            &ns_lean_bridge::json::Json::obj([
                (
                    "from_file",
                    ns_lean_bridge::json::Json::Str(e.from_file.clone()),
                ),
                (
                    "from_line",
                    ns_lean_bridge::json::Json::Int(e.from_line as i64),
                ),
                (
                    "from_decl",
                    match &e.from_decl {
                        Some(s) => ns_lean_bridge::json::Json::Str(s.clone()),
                        None => ns_lean_bridge::json::Json::Null,
                    },
                ),
                ("to", ns_lean_bridge::json::Json::Str(e.to.clone())),
                (
                    "match",
                    ns_lean_bridge::json::Json::Str(e.match_kind.to_string()),
                ),
            ])
            .to_compact(),
        );
        graph.push('\n');
    }
    let graph_path = a.out.join("graph.jsonl");
    std::fs::write(&graph_path, &graph).map_err(|e| e.to_string())?;
    let graph_digest = sha256::hex(&sha256::sha256(graph.as_bytes()));

    // MAV2 manifest. The tree digest is computed over the checkout files
    // as they are on disk (the inventory's per-file sha256s are the same
    // digests, keyed by relative path).
    let manifest_root = a.manifest_root.clone().unwrap_or_else(|| a.out.clone());
    let mut trees = Vec::new();
    let mut comments = vec![
        "ns-lean-bridge audit manifest — evidence only; no math-correctness claims".to_string(),
        format!(
            "commit: {}",
            if inv.commit.is_empty() {
                "(unpinned)".to_string()
            } else {
                inv.commit.clone()
            }
        ),
        "hazard taxonomy aligned with lean-trust-scan 0.1.6 (independent implementation, zero deps)"
            .to_string(),
    ];
    let on_disk = tree_digest_of_dir(&a.root).map_err(|e| e.to_string())?;
    match rel_path(&manifest_root, &a.root) {
        Some(rel) if ns_lean_bridge::json::path_is_manifest_safe(&rel) => {
            trees.push(TreeDir {
                name: "lean-corpus".to_string(),
                root: rel,
                files: inv.files.len() as u64,
                sha256: on_disk.clone(),
            });
        }
        other => {
            // MAV2 forbids `..` segments; record the digest as a comment so
            // the pin is still recoverable by hand.
            comments.push(format!(
                "tree-digest (not emitted as directive; root {:?} is not MAV2-safe relative to manifest root {:?}): files={} sha256={}",
                a.root.display().to_string(),
                manifest_root.display().to_string(),
                inv.files.len(),
                on_disk
            ));
            let _ = other;
        }
    }
    let inv_sha = sha256::hex(&sha256::sha256(&json_bytes));
    let provides = vec![
        Provides {
            path: rel_from(&manifest_root, &inv_path)
                .unwrap_or_else(|| inv_path.file_name().unwrap().to_string_lossy().to_string()),
            sha256: inv_sha.clone(),
            schema: SCHEMA_INVENTORY.to_string(),
        },
        Provides {
            path: rel_from(&manifest_root, &graph_path).unwrap_or_else(|| {
                graph_path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_string()
            }),
            sha256: graph_digest.clone(),
            schema: SCHEMA_GRAPH.to_string(),
        },
    ];
    let mav = Mav2 {
        subject: format!("{TOOL_NAME}@{TOOL_VERSION}"),
        schema: "ns-lean-bridge/manifest/v1".to_string(),
        generated_ms: now_ms(),
        comments,
        trees,
        provides,
    };
    let mav_path = a.out.join("manifest.mav");
    let mav_text = mav.render().map_err(|e| e.to_string())?;
    std::fs::write(&mav_path, mav_text).map_err(|e| e.to_string())?;

    // Human summary.
    println!("ns-lean-bridge audit — evidence only; no math-correctness claims");
    println!("root:    {}", inv.root_label);
    println!(
        "commit:  {}",
        if inv.commit.is_empty() {
            "(unpinned)"
        } else {
            &inv.commit
        }
    );
    println!(
        "files:   {} (lean: {})",
        inv.files.len(),
        inv.files.iter().filter(|f| f.lean).count()
    );
    let total_loc: u64 = inv.files.iter().map(|f| f.loc as u64).sum();
    println!("loc:     {}", total_loc);
    println!(
        "lean bytes: {} (budget: {})",
        inv.lean_bytes, inv.lean_budget_bytes
    );
    println!("declarations:");
    let mut decl_by_kind = std::collections::BTreeMap::new();
    for d in &inv.declarations {
        *decl_by_kind.entry(d.kind.clone()).or_insert(0u64) += 1;
    }
    for (k, v) in &decl_by_kind {
        println!("  {k}: {v}");
    }
    println!("hazards:");
    let mut haz_by_kind = std::collections::BTreeMap::new();
    for h in &inv.hazards {
        *haz_by_kind.entry(h.kind.clone()).or_insert(0u64) += 1;
    }
    for (k, v) in &haz_by_kind {
        println!("  {k}: {v}");
    }
    let axioms: Vec<String> = inv
        .hazards
        .iter()
        .filter(|h| h.kind == "axiom")
        .map(|h| h.detail.clone())
        .collect();
    let mut uniq: Vec<String> = axioms;
    uniq.sort();
    uniq.dedup();
    if !uniq.is_empty() {
        println!("axiom declarations: {}", uniq.join(", "));
    }
    println!("uses edges: {}", inv.edges.len());
    println!("tree digest (MAV2): {}", on_disk);
    println!("artifacts: {}", a.out.display());
    println!("  inventory.json  sha256 {}", inv_sha);
    println!("  graph.jsonl     sha256 {}", graph_digest);
    println!("INVENTORY-DIGEST: {}", digest);
    Ok(ExitCode::SUCCESS)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn rel_from(base: &Path, target: &Path) -> Option<String> {
    rel_path(base, target)
}

fn cmd_verify(args: &[String]) -> Result<ExitCode, String> {
    let a = parse_audit_args(args)?;
    // `fresh_json` is the canonical inventory byte stream (pretty JSON plus
    // the trailing newline) — exactly what `audit` writes to disk and
    // digests. Byte-stability: same checkout + same commit => same bytes.
    let (inv, digest, fresh_json) = run_audit(&a)?;
    let inv_path = a.out.join("inventory.json");
    if inv_path.is_file() {
        let on_disk = std::fs::read(&inv_path).map_err(|e| e.to_string())?;
        let disk_digest = sha256::hex(&sha256::sha256(&on_disk));
        let fresh_digest = sha256::hex(&sha256::sha256(&fresh_json));
        println!("stored inventory.json: {}", inv_path.display());
        println!("stored digest:  {}", disk_digest);
        println!("fresh digest:   {}", fresh_digest);
        if on_disk == fresh_json && disk_digest == fresh_digest && digest == fresh_digest {
            println!(
                "VERIFY: PASS (bytes and digests agree; commit {})",
                inv.commit
            );
            return Ok(ExitCode::SUCCESS);
        }
        println!("VERIFY: FAIL (digest mismatch)");
        return Ok(ExitCode::from(2));
    }
    // Fail LOUD, not open: without the stored artifact there is nothing
    // to verify against. (M4 audit hole #28: this used to exit 0.)
    println!("INVENTORY-DIGEST: {} (fresh, UNVERIFIED)", digest);
    eprintln!(
        "error: MISSING-ARTIFACT: no stored inventory at {}; run `audit` first",
        inv_path.display()
    );
    Ok(ExitCode::from(3))
}

fn cmd_tree_digest(args: &[String]) -> ExitCode {
    let dir = match args.first() {
        Some(d) => PathBuf::from(d),
        None => {
            eprintln!("error: tree-digest needs <dir>");
            return ExitCode::from(1);
        }
    };
    match tree_digest_of_dir(&dir) {
        Ok(hex) => {
            println!("{hex}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(1)
        }
    }
}

fn tree_digest_of_dir(dir: &Path) -> Result<String, String> {
    if !dir.is_dir() {
        return Err(format!("not a directory: {}", dir.display()));
    }
    let mut files: Vec<TreeFile> = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let entries = std::fs::read_dir(&d).map_err(|e| e.to_string())?;
        let mut here = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            here.push(entry.path());
        }
        here.sort();
        for p in here {
            // Same walk hygiene as inventory.rs (M4 #26/#27): never
            // follow symlinks, never descend/record .git — the MAV2 tree
            // digest is a function of tracked source only.
            if p.file_name().and_then(|n| n.to_str()) == Some(".git") {
                continue;
            }
            let md = std::fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
            if md.file_type().is_symlink() {
                continue;
            }
            if md.is_dir() {
                stack.push(p);
            } else if md.is_file() {
                let rel = p.strip_prefix(dir).map_err(|e| e.to_string())?;
                let mut s = String::new();
                for comp in rel.components() {
                    if let std::path::Component::Normal(c) = comp {
                        s.push_str(&c.to_string_lossy());
                        s.push('/');
                    }
                }
                s.pop();
                let data = std::fs::read(&p).map_err(|e| e.to_string())?;
                files.push((s, sha256::sha256(&data)));
            }
        }
    }
    Ok(tree_digest_hex(&files))
}

fn cmd_digest(args: &[String]) -> ExitCode {
    let path = match args.first() {
        Some(p) => PathBuf::from(p),
        None => {
            eprintln!("error: digest needs <file>");
            return ExitCode::from(1);
        }
    };
    match std::fs::read(&path) {
        Ok(data) => {
            println!("{}", sha256::hex(&sha256::sha256(&data)));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(1)
        }
    }
}

fn cmd_schema() -> ExitCode {
    println!("inventory schema: {SCHEMA_INVENTORY}");
    println!("graph schema:     {SCHEMA_GRAPH}");
    println!("manifest schema:  ns-lean-bridge/manifest/v1 (MAV2)");
    println!("tool:             {TOOL_NAME}@{TOOL_VERSION}");
    println!("default lean budget bytes: {DEFAULT_LEAN_BUDGET_BYTES}");
    println!("hazard kinds:");
    for k in ns_lean_bridge::scan::HAZARD_KINDS {
        println!("  {k}");
    }
    println!("declaration kinds:");
    for k in ns_lean_bridge::scan::DECL_KINDS {
        println!("  {k}");
    }
    ExitCode::SUCCESS
}
