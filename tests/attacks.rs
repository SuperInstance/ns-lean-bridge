//! M4 audit attack regression tests.
//!
//! Every file under `tests/fixtures/attacks/` is a byte-exact copy of an
//! attack receipt from the root M4 adversarial audit (2027-01-01;
//! provenance in `tests/fixtures/attacks/PROVENANCE.md`). Each test pins
//! the POST-FIX behavior of the corresponding audit-ledger row: a file the
//! audit marked BYPASSED must now produce the findings the audit expected,
//! and a file it marked caught must not regress. Red receipts (these tests
//! failing on `b2a7a08` semantics) are recorded in the fix-round PR body.

use ns_lean_bridge::inventory::audit_tree;
use ns_lean_bridge::scan;
use std::path::{Path, PathBuf};

fn atk(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/attacks")
        .join(name)
}

fn src(name: &str) -> String {
    let bytes = std::fs::read(atk(name)).expect("attack fixture bytes");
    String::from_utf8(bytes).expect("attack fixtures are valid UTF-8")
}

fn kinds_lines(s: &str, kind: &str) -> Vec<u32> {
    scan::scan_file(s)
        .findings
        .iter()
        .filter(|f| f.kind == kind)
        .map(|f| f.line)
        .collect()
}

fn scratch_dir(name: &str) -> PathBuf {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-scratch")
        .join(name);
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

// ---- already-caught attacks: no regression -------------------------------

#[test]
fn a01_nested_comment_stays_caught() {
    let s = src("a01_nested_comment.lean");
    assert_eq!(scan::scan_file(&s).findings.len(), 0);
}

#[test]
fn a02_docstring_stays_caught() {
    let s = src("a02_docstring.lean");
    assert_eq!(scan::scan_file(&s).findings.len(), 0);
}

#[test]
fn a03_string_stays_caught() {
    let s = src("a03_string.lean");
    assert_eq!(scan::scan_file(&s).findings.len(), 0);
}

#[test]
fn a04_unterminated_policy_stays() {
    let s = src("a04_unterminated.lean");
    let fs = scan::scan_file(&s);
    assert_eq!(kinds_lines(&s, "sorry"), vec![1]);
    assert_eq!(fs.diags.len(), 1);
    assert_eq!(fs.diags[0].kind, "unterminated_block_comment");
}

#[test]
fn a06_sorryax_stays_caught() {
    let s = src("a06_sorryax.lean");
    assert_eq!(kinds_lines(&s, "sorry_ax"), vec![1]);
}

#[test]
fn a14_crlf_stays_caught() {
    let s = src("a14_crlf.lean");
    assert_eq!(kinds_lines(&s, "sorry"), vec![1]);
}

#[test]
fn a15_empty_stays_clean() {
    let s = src("a15_empty.lean");
    let fs = scan::scan_file(&s);
    assert_eq!(fs.findings.len(), 0);
    assert_eq!(fs.decls.len(), 0);
    assert!(fs.diags.is_empty());
}

#[test]
fn a16_no_newline_stays_caught() {
    let s = src("a16_no_newline.lean");
    assert_eq!(kinds_lines(&s, "sorry"), vec![1]);
}

#[test]
fn a19_setoption_stays_caught() {
    let s = src("a19_setoption.lean");
    let fs = scan::scan_file(&s);
    let so: Vec<(u32, String)> = fs
        .findings
        .iter()
        .filter(|f| f.kind == "set_option")
        .map(|f| (f.line, f.detail.clone()))
        .collect();
    assert_eq!(
        so,
        vec![
            (1, "maxHeartbeats".to_string()),
            (3, "autoImplicit".to_string()),
        ]
    );
}

#[test]
fn a20_str_cmd_stays_inert() {
    let s = src("a20_str_cmd.lean");
    assert_eq!(scan::scan_file(&s).findings.len(), 0);
}

#[test]
fn a22_obang_stays_caught() {
    let s = src("a22_obang.lean");
    assert_eq!(kinds_lines(&s, "o_bang"), vec![1]);
    assert_eq!(kinds_lines(&s, "unsafe"), vec![2]);
}

#[test]
fn a24_sameline_stays_caught() {
    let s = src("a24_sameline.lean");
    assert_eq!(kinds_lines(&s, "sorry"), vec![1]);
}

#[test]
fn a11_reopen_stays_caught() {
    let s = src("a11_reopen.lean");
    let fs = scan::scan_file(&s);
    let fqns: Vec<String> = fs.decls.iter().filter_map(|d| d.fqn.clone()).collect();
    assert_eq!(fqns, vec!["A.x".to_string(), "A.y".to_string()]);
}

// ---- formerly-bypassed attacks: now caught -------------------------------

/// Bypass 2 (HIGH, audit #5): UTF-8 BOM no longer swallows the first token.
#[test]
fn a05_bom_axiom_now_fires() {
    let s = src("a05_bom.lean");
    let fs = scan::scan_file(&s);
    assert_eq!(
        kinds_lines(&s, "axiom"),
        vec![1],
        "BOM-prefixed axiom must fire"
    );
    let details: Vec<String> = fs
        .findings
        .iter()
        .filter(|f| f.kind == "axiom")
        .map(|f| f.detail.clone())
        .collect();
    assert_eq!(details, vec!["sneaky".to_string()]);
    // The declaration must be recorded again.
    let kinds: Vec<&str> = fs.decls.iter().map(|d| d.kind).collect();
    assert_eq!(kinds, vec!["axiom", "theorem"]);
    assert_eq!(fs.decls[0].name.as_deref(), Some("sneaky"));
    // And a diagnostic records that a BOM was normalized away.
    assert!(
        fs.diags.iter().any(|d| d.kind == "bom_stripped"),
        "bom diagnostic missing: {:?}",
        fs.diags.iter().map(|d| d.kind).collect::<Vec<_>>()
    );
    // Coverage is NOT marked incomplete by a BOM alone.
    assert!(!scan::coverage_incomplete(&fs.diags));
}

/// Bypass 6 (MEDIUM, audit #7): csimp is a hazard kind now.
#[test]
fn a07_csimp_fires() {
    let s = src("a07_attrs.lean");
    assert_eq!(kinds_lines(&s, "implemented_by"), vec![1]);
    assert_eq!(kinds_lines(&s, "extern"), vec![2]);
    assert_eq!(kinds_lines(&s, "csimp"), vec![3]);
}

/// Bypass (MEDIUM-HIGH, audit #8): partial fixpoint forms fire.
#[test]
fn a08_partial_fixpoint_forms() {
    let s = src("a08_partial.lean");
    let fs = scan::scan_file(&s);
    let det: Vec<(u32, String)> = fs
        .findings
        .iter()
        .filter(|f| f.kind == "partial")
        .map(|f| (f.line, f.detail.clone()))
        .collect();
    assert_eq!(
        det,
        vec![
            (1, "partial fixpoint".to_string()),
            (2, "partial_fixpoint".to_string()),
            (3, "partial def".to_string()),
        ]
    );
}

/// Bypass 3 (HIGH, audit #9): metaprogramming surfaces are visible.
#[test]
fn a09_meta_surfaces_fire() {
    let s = src("a09_syntax.lean");
    assert_eq!(kinds_lines(&s, "declare_syntax_cat"), vec![1]);
    assert_eq!(kinds_lines(&s, "syntax"), vec![2]);
    assert_eq!(kinds_lines(&s, "macro_rules"), vec![3]);
    assert_eq!(kinds_lines(&s, "notation"), vec![4]);
    assert_eq!(kinds_lines(&s, "elab_rules"), vec![5]);
    // No stray hazard words in this fixture beyond the five meta findings.
    assert_eq!(scan::scan_file(&s).findings.len(), 5);
}

/// FP/drift (MEDIUM, audit #10): a section's `end` must not pop the
/// namespace stack.
#[test]
fn a10_section_keeps_namespace() {
    let s = src("a10_section.lean");
    let fs = scan::scan_file(&s);
    let fqns: Vec<String> = fs.decls.iter().filter_map(|d| d.fqn.clone()).collect();
    assert_eq!(fqns, vec!["A.t1".to_string(), "A.t2".to_string()]);
}

/// FP/drift (LOW, audit #12): «quoted name» is one identifier token.
#[test]
fn a12_unicode_and_guillemet_names() {
    let s = src("a12_unicode.lean");
    let fs = scan::scan_file(&s);
    let names: Vec<String> = fs.decls.iter().filter_map(|d| d.name.clone()).collect();
    assert!(
        names.iter().any(|n| n == "\u{3b1}\u{3b2}"),
        "unicode decl name missing: {names:?}"
    );
    assert!(
        names.iter().any(|n| n == "\u{ab}weird name\u{bb}"),
        "guillemet name must be captured whole: {names:?}"
    );
    let fqns: Vec<String> = fs.decls.iter().filter_map(|d| d.fqn.clone()).collect();
    assert!(
        fqns.iter().any(|f| f == "\u{3a9}.uses_\u{3b1}\u{3b2}"),
        "uses_αβ FQN missing: {fqns:?}"
    );
}

/// Bypass 1 (HIGH, audit #17) + sorry_in_instance contract hole (2c):
/// `sorry` adjacent to a non-ASCII byte still fires, and inside an
/// instance it attributes to the instance.
#[test]
fn a17_instance_sorry_now_fires() {
    let s = src("a17_example_instance.lean");
    assert_eq!(kinds_lines(&s, "sorry"), vec![1]);
    assert_eq!(kinds_lines(&s, "sorry_in_instance"), vec![2]);
}

/// Bypass 1 (HIGH, audit #18): the u1 corpus — every unicode-adjacent
/// hazard token must fire.
#[test]
fn u1_unicode_adjacent_all_fire() {
    let s = src("u1_unicode_adjacent.lean");
    assert_eq!(kinds_lines(&s, "sorry"), vec![1, 2, 3]);
    assert_eq!(kinds_lines(&s, "sorry_in_instance"), vec![4]);
    assert_eq!(kinds_lines(&s, "admit"), vec![5]);
    assert_eq!(scan::scan_file(&s).findings.len(), 5);
}

/// FP (MEDIUM, audit #19): a declaration NAMED `sorry`/`admit` is not a
/// hazard use of those tokens.
#[test]
fn a18_decl_names_are_not_hazards() {
    let s = src("a18_fp_names.lean");
    let fs = scan::scan_file(&s);
    assert_eq!(
        fs.findings.len(),
        0,
        "declaration names must not fire hazard tokens: {:?}",
        fs.findings
            .iter()
            .map(|f| (f.kind, f.line))
            .collect::<Vec<_>>()
    );
    assert_eq!(fs.decls.len(), 3);
}

/// Mislabeled class (MEDIUM, audit #22): a21 findings with honest details.
#[test]
fn a21_misc_fires_with_details() {
    let s = src("a21_misc.lean");
    let fs = scan::scan_file(&s);
    let got: Vec<(u32, &str, String)> = fs
        .findings
        .iter()
        .map(|f| (f.line, f.kind, f.detail.clone()))
        .collect();
    assert_eq!(
        got,
        vec![
            (1, "guard_msgs", String::new()),
            (3, "env_mutation", "initialize".to_string()),
            (4, "io_process", "IO.Process.spawn".to_string()),
            (5, "simp_panic", String::new()),
            (6, "doc_comment_required", "add_decl_doc".to_string()),
        ]
    );
}

// ---- uses-graph (audit #13 / backlog D.10) --------------------------------

/// Dot notation must produce a head edge, local-binder names must not
/// create spurious edges, and cross-file single-segment matches are
/// labeled `bare`, never `fqn`.
#[test]
fn a13_uses_edges_fixed() {
    let dir = scratch_dir("attacks-a13");
    std::fs::write(dir.join("a13_uses.lean"), src("a13_uses.lean")).unwrap();
    // A declaration named `x` in ANOTHER file: the old graph made
    // u_have->x / u_let->x edges from the local binders.
    std::fs::write(dir.join("other.lean"), "theorem x : True := trivial\n").unwrap();
    let inv = audit_tree(&dir, "m4-replay", 0).expect("audit");
    let edges: Vec<(u32, String, &'static str)> = inv
        .edges
        .iter()
        .filter(|e| e.from_file == "a13_uses.lean")
        .map(|e| (e.from_line, e.to.clone(), e.match_kind))
        .collect();
    assert_eq!(
        edges,
        vec![
            (6, "S".to_string(), "bare"),
            (7, "N.h".to_string(), "fqn"),
            (8, "h".to_string(), "bare"),
            (9, "N.h".to_string(), "fqn"),
            (10, "N.h".to_string(), "fqn"),
            (11, "mkS".to_string(), "bare"), // dot-notation head edge
            (12, "N.h".to_string(), "fqn"),
        ],
        "a13 edges: {edges:?}"
    );
    // No binder-name edges at all.
    assert!(!inv.edges.iter().any(|e| e.to == "x"), "spurious x edge");
    // `sorry`-as-decl-name elsewhere in the corpus: a single-segment match
    // is `bare`, never `fqn` (see attacks_all_tree test).
}

/// Whole attacks directory: the summary must reflect the fixed scanner
/// (the old run reported 6 sorry / 1 sorry_ax / 0 csimp / 0 meta).
#[test]
fn attacks_all_tree_after_ledger() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/attacks");
    let inv = audit_tree(&dir, "m4-replay", 0).expect("audit");
    let mut by_kind = std::collections::BTreeMap::new();
    for h in &inv.hazards {
        *by_kind.entry(h.kind.clone()).or_insert(0u64) += 1;
    }
    for k in [
        "csimp",
        "declare_syntax_cat",
        "elab_rules",
        "macro_rules",
        "notation",
        "sorry_in_instance",
        "syntax",
    ] {
        assert!(
            by_kind.get(k).copied().unwrap_or(0) > 0,
            "kind {k} silent in tree audit"
        );
    }
    // sorry family total grew from 7 (audit: sorry 6 + sorry_ax 1, no
    // sorry_in_instance) to include the unicode-adjacent sorries.
    let fam: u64 = ["sorry", "sorry_in_instance", "sorry_ax"]
        .iter()
        .filter_map(|k| by_kind.get(*k))
        .sum();
    assert!(fam >= 11, "sorry-family total {fam} too low: {by_kind:?}");
    // Uppercase .LEAN stays out of scan scope (documented scope rule) —
    // recorded, lean=false, sorry invisible by design.
    let up = inv
        .files
        .iter()
        .find(|f| f.path == "a23_upper.LEAN")
        .expect("a23 recorded");
    assert!(!up.lean);
    // Every single-segment cross-file name match is bare (no fqn label on
    // dot-free references): the demotion rule.
    for e in &inv.edges {
        if !e.to.contains('.') {
            assert_eq!(
                e.match_kind, "bare",
                "single-segment edge labeled {:?} to {}",
                e.match_kind, e.to
            );
        }
    }
}
