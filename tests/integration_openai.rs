//! Integration test over the FETCHED openai/NavierStokesAndEuler corpus.
//!
//! Skipped when the corpus is absent (the published crate stays testable
//! without the ~33 MB fixtures). Fixed seeds are the measured values of the
//! audit run of 2026-12-30 against commit
//! f9e8bc5b38b6e212696e8a30e3e91517af887bbd.
//!
//! These assertions are EXTRACTION checks only — nothing here claims the
//! audited mathematics is correct or incorrect.

use ns_lean_bridge::inventory::{audit_tree, SCHEMA_INVENTORY};
use ns_lean_bridge::tree::{tree_digest_hex, TreeFile};
use std::path::{Path, PathBuf};

fn corpus_root(manifest_dir: &Path) -> Option<PathBuf> {
    let sha_path = manifest_dir.join("fixtures/HEAD-SHA.txt");
    let sha = std::fs::read_to_string(&sha_path).ok()?.trim().to_string();
    if sha.is_empty() {
        return None;
    }
    let root = manifest_dir.join("fixtures/fetched").join(&sha);
    if root.is_dir() {
        Some(root)
    } else {
        None
    }
}

#[test]
fn openai_corpus_audit() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = match corpus_root(manifest_dir) {
        Some(r) => r,
        None => {
            eprintln!(
                "SKIP openai_corpus_audit: fixtures/fetched/<sha> absent \
                 (fetch per fixtures/LICENSES.md)"
            );
            return;
        }
    };
    let commit = std::fs::read_to_string(manifest_dir.join("fixtures/HEAD-SHA.txt"))
        .unwrap()
        .trim()
        .to_string();

    // Fixed-seed measurements of the 2026-12-30 audit run.
    let inv = audit_tree(&root, &commit, 40 * 1024 * 1024).expect("audit corpus");

    // File-set shape.
    assert_eq!(inv.files.len(), 2669, "file count");
    assert_eq!(
        inv.files.iter().filter(|f| f.lean).count(),
        2659,
        "lean count"
    );
    let total_loc: u64 = inv.files.iter().map(|f| f.loc as u64).sum();
    assert_eq!(total_loc, 641_332, "total LOC");
    assert_eq!(inv.lean_bytes, 33_721_830, "lean bytes");
    assert!(inv.lean_bytes <= 40 * 1024 * 1024, "within declared budget");

    // Every file record carries a 64-hex digest.
    for f in &inv.files {
        assert_eq!(f.sha256.len(), 64, "sha256 shape for {}", f.path);
        assert!(
            f.sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "sha256 charset for {}",
            f.path
        );
    }

    // Declaration counts (fixed seeds).
    let mut decl_by_kind = std::collections::BTreeMap::new();
    for d in &inv.declarations {
        *decl_by_kind.entry(d.kind.clone()).or_insert(0u64) += 1;
    }
    assert_eq!(inv.declarations.len(), 52_536, "declaration total");
    assert_eq!(decl_by_kind["theorem"], 38_512);
    assert_eq!(decl_by_kind["def"], 10_827);
    assert_eq!(decl_by_kind["instance"], 1_589);
    assert_eq!(decl_by_kind["abbrev"], 899);
    assert_eq!(decl_by_kind["structure"], 667);
    assert_eq!(decl_by_kind["lemma"], 28);
    assert_eq!(decl_by_kind["inductive"], 14);

    // Hazard counts (fixed seeds): sorry x4 (all in ComparatorChallenges
    // statement files), print_axioms x4 (the repo's own axiom-print commands
    // on the headline theorems). Everything else zero.
    let mut haz_by_kind = std::collections::BTreeMap::new();
    for h in &inv.hazards {
        *haz_by_kind.entry(h.kind.clone()).or_insert(0u64) += 1;
    }
    assert_eq!(haz_by_kind.get("sorry").copied().unwrap_or(0), 4);
    assert_eq!(haz_by_kind.get("print_axioms").copied().unwrap_or(0), 4);
    for (k, v) in &haz_by_kind {
        assert!(
            *k == "sorry" || *k == "print_axioms",
            "unexpected hazard kind {k}: {v}"
        );
    }
    // All sorries live in the ComparatorChallenges statement files.
    for h in inv.hazards.iter().filter(|h| h.kind.starts_with("sorry")) {
        assert!(
            h.file.starts_with("ComparatorChallenges/"),
            "sorry outside ComparatorChallenges: {}:{}",
            h.file,
            h.line
        );
    }
    // Full lexical coverage: no unterminated constructs anywhere.
    assert_eq!(
        inv.files.iter().map(|f| f.lex_diags).sum::<u32>(),
        0,
        "lexical coverage must be complete"
    );

    // Headline declarations (repo-asserted names) are all found by the
    // extractor — in both the statement files and the proof files.
    let fqns: Vec<String> = inv
        .declarations
        .iter()
        .filter_map(|d| d.fqn.clone())
        .collect();
    for expected in [
        "NavierStokes.Comparator.navier_stokes_breakdown_R3",
        "NavierStokes.Comparator.navier_stokes_breakdown_periodic",
        "Euler.euler_breakdown_R3",
        "Euler.exists_compact_smooth_euler_singularity",
    ] {
        assert!(
            fqns.iter().any(|f| f == expected),
            "headline declaration not extracted: {expected}"
        );
    }

    // Uses graph is non-trivial.
    assert!(inv.edges.len() > 100_000, "edge count: {}", inv.edges.len());
    assert_eq!(inv.edges.len(), 376_371, "edge count (fixed seed)");

    // MAV2 tree digest matches the independently computed fetch digest
    // (fixtures/TREE-DIGEST.txt, produced by the python fetch pipeline).
    let tree_files: Vec<TreeFile> = inv
        .files
        .iter()
        .map(|f| (f.path.clone(), unhex(&f.sha256)))
        .collect();
    let our_digest = tree_digest_hex(&tree_files);
    let recorded = std::fs::read_to_string(manifest_dir.join("fixtures/TREE-DIGEST.txt"))
        .expect("TREE-DIGEST.txt");
    let recorded_digest = recorded
        .lines()
        .find_map(|l| l.strip_prefix("sha256="))
        .expect("sha256= line in TREE-DIGEST.txt")
        .trim()
        .to_string();
    assert_eq!(our_digest, recorded_digest, "tree digest cross-check");

    // Byte-stability: a second audit of the same tree gives the same digest.
    let inv2 = audit_tree(&root, &commit, 40 * 1024 * 1024).expect("audit again");
    assert_eq!(
        inv.digest_hex(),
        inv2.digest_hex(),
        "inventory digest stability"
    );

    // Schema id is pinned.
    assert_eq!(SCHEMA_INVENTORY, "ns-lean-bridge/inventory/v1");
}

fn unhex(s: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap();
    }
    out
}
