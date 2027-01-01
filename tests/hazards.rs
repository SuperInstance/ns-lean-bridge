//! Golden hazard fixtures (lexer-conformance-corpus pattern: fixed seeds).
//!
//! Every fixture under `tests/fixtures/hazards/` has fixed expected findings
//! (kind + line) and declaration sites. These tests pin the lexical triage
//! behaviour of `scan.rs`.

use ns_lean_bridge::inventory::audit_tree;
use ns_lean_bridge::scan;
use std::path::Path;

fn fixture(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/hazards")
        .join(name);
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("fixture {name}: {e}"))
}

fn findings_lines(src: &str, kind: &str) -> Vec<u32> {
    scan::scan_file(src)
        .findings
        .iter()
        .filter(|f| f.kind == kind)
        .map(|f| f.line)
        .collect()
}

fn total_findings(src: &str) -> usize {
    scan::scan_file(src).findings.len()
}

#[test]
fn sorry_fixture() {
    let src = fixture("sorry.lean");
    let fs = scan::scan_file(&src);
    assert_eq!(findings_lines(&src, "sorry"), vec![5]);
    assert_eq!(findings_lines(&src, "sorry_in_instance"), vec![9]);
    assert_eq!(findings_lines(&src, "sorry_ax"), vec![12]);
    assert_eq!(fs.findings.len(), 3);
    assert!(fs.diags.is_empty());
    // Declarations: theorem@3, instance@7, theorem@12.
    assert_eq!(fs.decls.len(), 3);
    assert_eq!(fs.decls[0].kind, "theorem");
    assert_eq!(fs.decls[0].name.as_deref(), Some("main_result"));
    assert_eq!(fs.decls[1].kind, "instance");
    assert_eq!(fs.decls[2].name.as_deref(), Some("sorryAx_user"));
}

#[test]
fn axiom_fixture() {
    let src = fixture("axiom.lean");
    let fs = scan::scan_file(&src);
    assert_eq!(findings_lines(&src, "axiom"), vec![1, 3]);
    let details: Vec<String> = fs
        .findings
        .iter()
        .filter(|f| f.kind == "axiom")
        .map(|f| f.detail.clone())
        .collect();
    assert_eq!(details, vec!["my_custom_axiom", "other_axiom"]);
    assert_eq!(fs.decls.len(), 2);
    assert!(fs.decls.iter().all(|d| d.kind == "axiom"));
}

#[test]
fn native_decide_fixture() {
    let src = fixture("native_decide.lean");
    assert_eq!(findings_lines(&src, "native_decide"), vec![2]);
    assert_eq!(total_findings(&src), 1);
    assert_eq!(scan::scan_file(&src).decls.len(), 1);
}

#[test]
fn partial_unsafe_fixture() {
    let src = fixture("partial_unsafe.lean");
    let fs = scan::scan_file(&src);
    assert_eq!(findings_lines(&src, "partial"), vec![1]);
    assert_eq!(findings_lines(&src, "unsafe"), vec![5]);
    // Three def heads: loop@1 (same line as `partial`), raw_read@5, safe_fn@7.
    let defs: Vec<(u32, Option<String>)> = fs
        .decls
        .iter()
        .filter(|d| d.kind == "def")
        .map(|d| (d.line, d.name.clone()))
        .collect();
    assert_eq!(
        defs,
        vec![
            (1, Some("loop".to_string())),
            (5, Some("raw_read".to_string())),
            (7, Some("safe_fn".to_string())),
        ]
    );
    // `loop` referenced inside its own body must not self-edge later; here we
    // only pin the scan level.
    assert_eq!(total_findings(&src), 2);
}

#[test]
fn exit_setoption_fixture() {
    let src = fixture("exit_setoption.lean");
    let fs = scan::scan_file(&src);
    assert_eq!(findings_lines(&src, "exit"), vec![4]);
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
            (2, "synthInstance.maxHeartbeats".to_string()),
        ]
    );
    assert_eq!(total_findings(&src), 3);
}

#[test]
fn elab_escape_fixture() {
    let src = fixture("elab_escape.lean");
    let fs = scan::scan_file(&src);
    assert_eq!(findings_lines(&src, "macro"), vec![2]);
    assert_eq!(findings_lines(&src, "elab"), vec![2, 4]); // quote + elab cmd
    assert_eq!(findings_lines(&src, "run_cmd"), vec![6]);
    assert_eq!(findings_lines(&src, "io_process"), vec![7]);
    assert_eq!(findings_lines(&src, "eval"), vec![9]);
    assert_eq!(total_findings(&src), 6);
    // IO.Process.spawn detail recorded.
    let io = fs.findings.iter().find(|f| f.kind == "io_process").unwrap();
    assert_eq!(io.detail, "IO.Process.spawn");
}

#[test]
fn comments_and_strings_are_inert() {
    let src = fixture("comments_strings.lean");
    let fs = scan::scan_file(&src);
    assert_eq!(
        total_findings(&src),
        0,
        "hazards in comments/strings must not fire"
    );
    assert!(fs.diags.is_empty());
    assert_eq!(fs.decls.len(), 2);
    assert_eq!(fs.decls[0].name.as_deref(), Some("real"));
    assert_eq!(fs.decls[1].name.as_deref(), Some("s"));
}

#[test]
fn o_bang_fixture() {
    let src = fixture("o_bang.lean");
    assert_eq!(findings_lines(&src, "o_bang"), vec![1]);
    assert_eq!(total_findings(&src), 1);
}

#[test]
fn clean_fixture_has_no_findings() {
    let src = fixture("clean.lean");
    let fs = scan::scan_file(&src);
    assert_eq!(total_findings(&src), 0);
    assert!(fs.diags.is_empty());
    assert_eq!(fs.decls.len(), 3);
    assert_eq!(fs.decls[0].fqn.as_deref(), Some("Demo.add_comm_example"));
    assert_eq!(fs.decls[1].fqn.as_deref(), Some("Demo.helper"));
    assert_eq!(fs.decls[2].name.as_deref(), Some("top_level"));
}

#[test]
fn namespace_fqn_resolution() {
    let src = fixture("namespace_fqn.lean");
    let fs = scan::scan_file(&src);
    let fqns: Vec<Option<String>> = fs.decls.iter().map(|d| d.fqn.clone()).collect();
    assert_eq!(
        fqns,
        vec![
            Some("A.B.t1".to_string()),
            Some("C.t2".to_string()),
            Some("t3".to_string()),
        ]
    );
}

#[test]
fn print_axioms_and_exit_fixture() {
    let src = fixture("print_axioms.lean");
    let fs = scan::scan_file(&src);
    assert_eq!(findings_lines(&src, "print_axioms"), vec![1]);
    assert_eq!(findings_lines(&src, "exit"), vec![2]);
    let pa = fs
        .findings
        .iter()
        .find(|f| f.kind == "print_axioms")
        .unwrap();
    assert_eq!(pa.detail, "some_theorem");
}

/// Uses-graph end-to-end over a single-file tree (fixed seed: 2 edges).
#[test]
fn uses_graph_edges() {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-scratch/uses-graph-test");
    std::fs::create_dir_all(&scratch).unwrap();
    std::fs::write(scratch.join("uses.lean"), fixture("uses.lean")).unwrap();
    let inv = audit_tree(&scratch, "fixed-seed", 0).expect("audit");
    let edges: Vec<(u32, String, String, &str)> = inv
        .edges
        .iter()
        .map(|e| {
            (
                e.from_line,
                e.to.clone(),
                e.from_decl.clone().unwrap_or_default(),
                e.match_kind,
            )
        })
        .collect();
    assert_eq!(
        edges,
        vec![
            (5, "base".to_string(), "G.uses_base".to_string(), "bare"),
            (9, "G.base".to_string(), "outside".to_string(), "fqn"),
        ]
    );
}

/// Determinism: auditing the same tree twice yields identical inventory
/// bytes and digests.
#[test]
fn inventory_digest_is_deterministic() {
    let scratch =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-scratch/determinism-test");
    std::fs::create_dir_all(&scratch).unwrap();
    std::fs::write(scratch.join("clean.lean"), fixture("clean.lean")).unwrap();
    let a = audit_tree(&scratch, "seed", 0).expect("audit a");
    let b = audit_tree(&scratch, "seed", 0).expect("audit b");
    assert_eq!(a.digest_hex(), b.digest_hex());
    assert_eq!(a.to_json_pretty(), b.to_json_pretty());
    // Different commit strings => different digests (commit binds the audit).
    let c = audit_tree(&scratch, "other-seed", 0).expect("audit c");
    assert_ne!(a.digest_hex(), c.digest_hex());
}

/// Budget enforcement fails loudly instead of silently truncating.
#[test]
fn budget_exceeded_errors() {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-scratch/budget-test");
    std::fs::create_dir_all(&scratch).unwrap();
    std::fs::write(scratch.join("clean.lean"), fixture("clean.lean")).unwrap();
    let err = audit_tree(&scratch, "seed", 1).unwrap_err();
    assert!(err.to_string().contains("budget"), "got: {err}");
    // --no-budget equivalent (0) audits anyway.
    assert!(audit_tree(&scratch, "seed", 0).is_ok());
}
