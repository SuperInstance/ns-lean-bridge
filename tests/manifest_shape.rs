//! MAV2 manifest emission shape tests.

use ns_lean_bridge::manifest::{is_hex64, Mav2, Provides, TreeDir};

fn sample() -> Mav2 {
    Mav2 {
        subject: "ns-lean-bridge@0.1.0".to_string(),
        schema: "ns-lean-bridge/manifest/v1".to_string(),
        generated_ms: 1_767_225_600_000,
        comments: vec!["evidence only".to_string()],
        trees: vec![TreeDir {
            name: "lean-corpus".to_string(),
            root: "fixtures/fetched/abc".to_string(),
            files: 3,
            sha256: "d73f789ebddaa96436237df93f2cc9edad781f33a1cac0c87bd6e0c57c41d93f".to_string(),
        }],
        provides: vec![Provides {
            path: "audit-output/inventory.json".to_string(),
            sha256: "3a3341631e204b9f4abb248b6122779b226ffb581395a9f180f97a00b692768e".to_string(),
            schema: "ns-lean-bridge/inventory/v1".to_string(),
        }],
    }
}

#[test]
fn render_happy_path() {
    let text = sample().render().expect("render");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "MAV2", "magic line");
    assert!(text.ends_with('\n'), "mandatory trailing newline");
    assert!(lines.contains(&"manifest ns-lean-bridge@0.1.0"));
    assert!(lines.contains(&"schema ns-lean-bridge/manifest/v1"));
    assert!(lines.contains(&"generated_ms 1767225600000"));
    assert!(lines
        .iter()
        .any(|l| l.starts_with("tree lean-corpus root=fixtures/fetched/abc files=3 sha256=")));
    assert!(lines.iter().any(|l| l.starts_with(
        "provides ns-lean-bridge@0.1.0 artifact audit-output/inventory.json sha256 "
    )));
    // Comments are rendered as '#' lines after the magic.
    assert!(lines.contains(&"# evidence only"));
}

#[test]
fn render_rejects_unsafe_paths() {
    let mut m = sample();
    m.provides[0].path = "../elsewhere/inventory.json".to_string();
    assert!(m.render().is_err(), "`..` path must be rejected");

    let mut m2 = sample();
    m2.trees[0].root = "/absolute".to_string();
    assert!(m2.render().is_err(), "absolute tree root must be rejected");

    let mut m3 = sample();
    m3.trees[0].name = "bad name!".to_string();
    assert!(m3.render().is_err(), "tree name charset must be enforced");

    let mut m4 = sample();
    m4.provides[0].sha256 = "SHORT".to_string();
    assert!(m4.render().is_err(), "digest shape must be enforced");
}

#[test]
fn hex64_validation() {
    assert!(is_hex64(&"0123456789abcdef".repeat(4).to_string()));
    assert!(!is_hex64(
        "0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDE"
    ));
    assert!(!is_hex64(
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde"
    ));
    assert!(!is_hex64(""));
}
