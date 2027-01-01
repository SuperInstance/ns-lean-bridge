//! CLI contract tests: the audit -> verify round trip, tree-digest,
//! schema. These pin the re-verify contract: same checkout + same commit
//! => byte-identical inventory; a different commit string => FAIL.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ns-lean-bridge")
}

fn scratch(name: &str) -> PathBuf {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-scratch")
        .join(name);
    // Hermetic: remove any stale contents from previous runs.
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn audit_then_verify_round_trip() {
    // MAV2 artifact paths must be reachable from the manifest root without
    // `..`, so root/out/manifest-root share a common base here.
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-scratch");
    let dir = base.join("cli-roundtrip");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("clean.lean"), "theorem t : True := trivial\n").unwrap();
    // NOTE: --out must live OUTSIDE the audit root, or the artifacts would
    // be inventoried by subsequent runs (the CLI warns about this).
    let out = base.join("cli-roundtrip-out");
    let _ = std::fs::remove_dir_all(&out);
    let dir_s = dir.to_str().unwrap();
    let out_s = out.to_str().unwrap();
    let base_s = base.to_str().unwrap();

    let audit = Command::new(bin())
        .args([
            "audit",
            dir_s,
            "--commit",
            "cli-test",
            "--out",
            out_s,
            "--manifest-root",
            base_s,
        ])
        .output()
        .unwrap();
    assert!(audit.status.success());
    let stdout = String::from_utf8_lossy(&audit.stdout);
    assert!(stdout.contains("INVENTORY-DIGEST:"), "{stdout}");
    assert!(out.join("inventory.json").is_file());
    assert!(out.join("graph.jsonl").is_file());
    assert!(out.join("manifest.mav").is_file());

    // Same checkout + same commit => VERIFY: PASS.
    let verify = Command::new(bin())
        .args(["verify", dir_s, "--commit", "cli-test", "--out", out_s])
        .output()
        .unwrap();
    let vstdout = String::from_utf8_lossy(&verify.stdout);
    assert!(verify.status.success(), "{vstdout}");
    assert!(vstdout.contains("VERIFY: PASS"), "{vstdout}");

    // Different commit string => different digest => VERIFY: FAIL (exit 2).
    let bad = Command::new(bin())
        .args(["verify", dir_s, "--commit", "wrong-commit", "--out", out_s])
        .output()
        .unwrap();
    let bstdout = String::from_utf8_lossy(&bad.stdout);
    assert_eq!(bad.status.code(), Some(2), "{bstdout}");
    assert!(bstdout.contains("VERIFY: FAIL"), "{bstdout}");
}

#[test]
fn tree_digest_and_schema_subcommands() {
    let dir = scratch("cli-digest");
    std::fs::write(dir.join("a.txt"), b"alpha\n").unwrap();
    let td = Command::new(bin())
        .args(["tree-digest", dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(td.status.success());
    let hex = String::from_utf8_lossy(&td.stdout).trim().to_string();
    assert_eq!(hex.len(), 64);
    assert!(hex
        .bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));

    let schema = Command::new(bin()).args(["schema"]).output().unwrap();
    assert!(schema.status.success());
    let sout = String::from_utf8_lossy(&schema.stdout);
    assert!(sout.contains("ns-lean-bridge/inventory/v1"));
    assert!(sout.contains("sorry"));
}

#[test]
fn audit_refuses_to_exceed_budget() {
    let dir = scratch("cli-budget");
    std::fs::write(dir.join("clean.lean"), "theorem t : True := trivial\n").unwrap();
    let out = scratch("cli-budget-out");
    let audit = Command::new(bin())
        .args([
            "audit",
            dir.to_str().unwrap(),
            "--commit",
            "cli-test",
            "--out",
            out.to_str().unwrap(),
            "--max-mib",
            "0",
        ])
        .output()
        .unwrap();
    // --max-mib 0 saturates to 0 bytes of budget => any lean content fails.
    assert!(!audit.status.success());
    let err = String::from_utf8_lossy(&audit.stderr);
    assert!(err.contains("budget"), "{err}");
}
