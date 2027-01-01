//! Walker / CLI contract regression tests from the M4 audit.
//!
//! Pins: (1) symlinks are never followed and are recorded;
//! (2) `.git` metadata never enters the inventory or any digest
//! (byte-stability = tracked source only); (3) `verify` fails loudly
//! (exit 3, MISSING-ARTIFACT) instead of exiting 0 when there is no
//! stored artifact; (4) inventory output carries its own scope object.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ns-lean-bridge")
}

fn scratch(name: &str) -> PathBuf {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-scratch")
        .join(name);
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn audit(dir: &Path, out: &Path, commit: &str) -> (i32, String) {
    let o = Command::new(bin())
        .args([
            "audit",
            dir.to_str().unwrap(),
            "--commit",
            commit,
            "--out",
            out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr),
    )
}

/// HIGH bypass #26 (symtree): a symlink pointing outside the audit root
/// must not be walked/inventoried; it must be recorded as skipped with its
/// target. Directory symlinks (loop risk #30) are likewise never followed.
#[test]
fn symlinks_are_never_followed_and_are_recorded() {
    let dir = scratch("walker-symlink");
    std::fs::write(dir.join("real.lean"), "theorem visible : True := trivial\n").unwrap();
    // Outside file with a sorry the old walker would report as a tree member.
    let outside_dir = dir.parent().unwrap().join("walker-symlink-outside");
    std::fs::create_dir_all(&outside_dir).unwrap();
    let outside = outside_dir.canonicalize().unwrap();
    std::fs::write(
        outside.join("hidden.lean"),
        "theorem hidden : True := by sorry\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(outside.join("hidden.lean"), dir.join("link.lean")).unwrap();
    // Directory symlink loop.
    std::os::unix::fs::symlink(&dir, dir.join("loopdir")).unwrap();

    let out = scratch("walker-symlink-out");
    let (code, text) = audit(&dir, &out, "symtest");
    assert_eq!(code, 0, "audit failed: {text}");
    let inv = std::fs::read_to_string(out.join("inventory.json")).unwrap();
    // The link and the directory loop are NOT file members (the tree is
    // exactly real.lean)…
    assert!(
        inv.contains("\"file_count\": 1"),
        "symlink counted as a tree file: {inv}"
    );
    // …the external file was NOT scanned…
    assert!(!inv.contains("\"path\": \"hidden.lean\""));
    assert!(
        !text.contains("sorry: 1"),
        "external sorry leaked in: {text}"
    );
    // ...and the skip IS recorded with the target.
    assert!(
        inv.contains("symlinks_skipped"),
        "no symlinks_skipped field"
    );
    assert!(inv.contains("link.lean"), "skip record missing path");
    assert!(inv.contains("hidden.lean"), "skip record missing target");
    assert!(inv.contains("loopdir"), "dir symlink not recorded");
    // Determinism across runs with the symlink present.
    let (code2, _) = audit(&dir, &out, "symtest");
    assert_eq!(code2, 0);
    let inv2 = std::fs::read_to_string(out.join("inventory.json")).unwrap();
    assert_eq!(inv, inv2, "symlink skip ordering not deterministic");
}

/// Contract hole #27 (gt/): .git metadata must not enter the file set or
/// move any digest. Receipt: 935aa776 -> ccac1a29 on a .git/index touch.
#[test]
fn git_metadata_never_changes_any_digest() {
    let dir = scratch("walker-git");
    std::fs::write(dir.join("a.lean"), "theorem g : True := trivial\n").unwrap();
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join(".git").join("index"), b"orig-index").unwrap();
    std::fs::write(dir.join(".git").join("HEAD"), b"ref: refs/heads/main\n").unwrap();
    // Nested .git too (submodule-style gitfile directory).
    std::fs::create_dir_all(dir.join("vendor").join("v").join(".git")).unwrap();
    std::fs::write(
        dir.join("vendor").join("v").join(".git").join("config"),
        b"x",
    )
    .unwrap();
    std::fs::write(
        dir.join("vendor").join("v").join("b.lean"),
        "def w : Nat := 1\n",
    )
    .unwrap();

    let out = scratch("walker-git-out1");
    let (c1, t1) = audit(&dir, &out, "gittest");
    assert_eq!(c1, 0, "{t1}");
    let d1 = digest_of(&t1);
    let inv1 = std::fs::read_to_string(out.join("inventory.json")).unwrap();
    assert!(!inv1.contains("\"path\": \".git"), ".git inventoried");
    assert!(
        !inv1.contains(".git/"),
        ".git file inside tree digest input"
    );

    // Touch ONLY .git contents, then re-verify: PASS, identical digest.
    std::fs::write(
        dir.join(".git").join("index"),
        b"refreshed-index-bytes-longer",
    )
    .unwrap();
    std::fs::write(dir.join(".git").join("newfile"), b"junk").unwrap();
    let out2 = scratch("walker-git-out2");
    let (c2, t2) = audit(&dir, &out2, "gittest");
    assert_eq!(c2, 0, "{t2}");
    let d2 = digest_of(&t2);
    assert_eq!(d1, d2, ".git touch moved the inventory digest (audit #27)");

    // tree-digest subcommand must ignore .git too.
    let td = Command::new(bin())
        .args(["tree-digest", dir.to_str().unwrap()])
        .output()
        .unwrap();
    let td1 = String::from_utf8_lossy(&td.stdout).trim().to_string();
    std::fs::write(dir.join(".git").join("index"), b"changed-again").unwrap();
    let td = Command::new(bin())
        .args(["tree-digest", dir.to_str().unwrap()])
        .output()
        .unwrap();
    let td2 = String::from_utf8_lossy(&td.stdout).trim().to_string();
    assert_eq!(td1, td2, ".git touch moved the tree digest");

    // verify against the stored artifact: still PASS after .git churn.
    let v = Command::new(bin())
        .args([
            "verify",
            dir.to_str().unwrap(),
            "--commit",
            "gittest",
            "--out",
            out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    let vs = String::from_utf8_lossy(&v.stdout);
    assert!(v.status.success(), "verify failed after .git churn: {vs}");
    assert!(vs.contains("VERIFY: PASS"), "{vs}");
}

fn digest_of(text: &str) -> String {
    text.lines()
        .find_map(|l| l.strip_prefix("INVENTORY-DIGEST: "))
        .expect("digest line")
        .trim()
        .to_string()
}

/// Contract hole #28 / fix 2b: verify must NOT fail open when there is no
/// stored artifact: exit 3 + MISSING-ARTIFACT.
#[test]
fn verify_missing_artifact_exits_nonzero() {
    let dir = scratch("walker-verify-missing");
    std::fs::write(dir.join("a.lean"), "theorem v : True := trivial\n").unwrap();
    let out = scratch("walker-verify-missing-out"); // empty: no inventory.json
    let v = Command::new(bin())
        .args([
            "verify",
            dir.to_str().unwrap(),
            "--commit",
            "vtest",
            "--out",
            out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&v.stdout).to_string();
    let stderr = String::from_utf8_lossy(&v.stderr).to_string();
    assert_eq!(v.status.code(), Some(3), "stdout={stdout} stderr={stderr}");
    assert!(
        format!("{stdout}{stderr}").contains("MISSING-ARTIFACT"),
        "no MISSING-ARTIFACT marker: stdout={stdout} stderr={stderr}"
    );
}

/// Backlog D.4: the machine-readable artifact carries its own scope so a
/// forwarded inventory.json cannot read as a soundness certificate.
#[test]
fn inventory_carries_scope_object() {
    let dir = scratch("walker-scope");
    std::fs::write(dir.join("a.lean"), "theorem sc : True := trivial\n").unwrap();
    let out = scratch("walker-scope-out");
    let (c, _) = audit(&dir, &out, "sctest");
    assert_eq!(c, 0);
    let inv = std::fs::read_to_string(out.join("inventory.json")).unwrap();
    assert!(inv.contains("\"scope\""), "no scope object");
    assert!(inv.contains("evidence_only"), "scope lacks evidence_only");
    assert!(
        inv.contains("no math-correctness") || inv.contains("soundness\": \"none\""),
        "scope lacks a no-soundness marker"
    );
}
