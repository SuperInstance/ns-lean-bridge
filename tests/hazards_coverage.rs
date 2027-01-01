//! Fixture-coverage law (audit A15 / backlog D.2): EVERY hazard kind in
//! the taxonomy has a fires-fixture and a clean-does-not-fire fixture
//! under `tests/fixtures/kinds/`.

use ns_lean_bridge::scan;
use std::path::Path;

fn kind_src(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/kinds")
        .join(name);
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("fixture {name}: {e}"))
}

macro_rules! kind_test {
    ($fname:ident, $kind:literal) => {
        #[test]
        fn $fname() {
            let fires = kind_src(concat!($kind, ".lean"));
            let fs = scan::scan_file(&fires);
            assert!(
                fs.findings.iter().any(|f| f.kind == $kind),
                "kind {} must fire on its fixture: got {:?}",
                $kind,
                fs.findings
                    .iter()
                    .map(|f| (f.kind, f.line))
                    .collect::<Vec<_>>()
            );
            let clean = kind_src(concat!($kind, ".clean.lean"));
            let cfs = scan::scan_file(&clean);
            assert!(
                !cfs.findings.iter().any(|f| f.kind == $kind),
                "kind {} must NOT fire on its clean fixture: got {:?}",
                $kind,
                cfs.findings
                    .iter()
                    .map(|f| (f.kind, f.line))
                    .collect::<Vec<_>>()
            );
        }
    };
}

kind_test!(kind_sorry, "sorry");
kind_test!(kind_sorry_in_instance, "sorry_in_instance");
kind_test!(kind_sorry_ax, "sorry_ax");
kind_test!(kind_admit, "admit");
kind_test!(kind_axiom, "axiom");
kind_test!(kind_native_decide, "native_decide");
kind_test!(kind_implemented_by, "implemented_by");
kind_test!(kind_extern, "extern");
kind_test!(kind_unsafe, "unsafe");
kind_test!(kind_macro, "macro");
kind_test!(kind_elab, "elab");
kind_test!(kind_run_cmd, "run_cmd");
kind_test!(kind_eval, "eval");
kind_test!(kind_exit, "exit");
kind_test!(kind_guard_msgs, "guard_msgs");
kind_test!(kind_print_axioms, "print_axioms");
kind_test!(kind_simp_panic, "simp_panic");
kind_test!(kind_doc_comment_required, "doc_comment_required");
kind_test!(kind_set_option, "set_option");
kind_test!(kind_env_mutation, "env_mutation");
kind_test!(kind_io_process, "io_process");
kind_test!(kind_partial, "partial");
kind_test!(kind_o_bang, "o_bang");
kind_test!(kind_csimp, "csimp");
kind_test!(kind_macro_rules, "macro_rules");
kind_test!(kind_elab_rules, "elab_rules");
kind_test!(kind_syntax, "syntax");
kind_test!(kind_notation, "notation");
kind_test!(kind_declare_syntax_cat, "declare_syntax_cat");

/// The taxonomy has exactly the kinds above — 23 heritage-plus-two names
/// plus the six M4 extensions (csimp + five meta surfaces) = 29 — and
/// every one of them has both fixture files.
#[test]
fn taxonomy_is_fully_pinned_and_fixture_covered() {
    assert_eq!(
        scan::HAZARD_KINDS.len(),
        29,
        "taxonomy drift: {:?}",
        scan::HAZARD_KINDS
    );
    for k in scan::HAZARD_KINDS {
        let f = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/kinds")
            .join(format!("{k}.lean"));
        let c = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/kinds")
            .join(format!("{k}.clean.lean"));
        assert!(f.is_file(), "missing fires-fixture for {k}");
        assert!(c.is_file(), "missing clean fixture for {k}");
    }
}
