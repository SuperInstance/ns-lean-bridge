//! Unit tests: hash vectors, MAV2 tree-digest cross-validation, JSON
//! determinism, path safety, lexer behaviour.

use ns_lean_bridge::json::{path_is_manifest_safe, Json};
use ns_lean_bridge::lexer::{count_lines, lex, TokKind};
use ns_lean_bridge::scan;
use ns_lean_bridge::sha256;
use ns_lean_bridge::tree::{tree_digest, tree_digest_hex, TreeFile};

#[test]
fn sha256_nist_vectors() {
    // Vectors verified against coreutils sha256sum on 2026-12-30.
    assert_eq!(
        sha256::hex(&sha256::sha256(b"")),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256::hex(&sha256::sha256(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256::hex(&sha256::sha256(
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
        )),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

#[test]
fn sha256_one_mib_of_a() {
    let data = vec![b'a'; 1024 * 1024];
    assert_eq!(
        sha256::hex(&sha256::sha256(&data)),
        "9bc1b2a288b26af7257a36277ae3816a7d4f16e89c1e7e77d0a5c48bad62b360"
    );
}

#[test]
fn tree_digest_cross_validates_manifest_audit_verifier() {
    // The MAV2 demo fixture of manifest-audit-verifier 0.1.1 pins tree/
    // (a.txt, b.txt, nested/c.txt) with digest d73f789e...; our independent
    // implementation of the same fold must reproduce it exactly.
    let a = sha256::sha256(b"alpha\n");
    let b = sha256::sha256(b"bravo\n");
    let c = sha256::sha256(b"charlie\n");
    let v: Vec<TreeFile> = vec![
        ("a.txt".to_string(), a),
        ("b.txt".to_string(), b),
        ("nested/c.txt".to_string(), c),
    ];
    assert_eq!(
        tree_digest_hex(&v),
        "d73f789ebddaa96436237df93f2cc9edad781f33a1cac0c87bd6e0c57c41d93f"
    );
    // Order-independence: supplying the files in a different order gives the
    // same digest.
    let v2: Vec<TreeFile> = vec![
        ("nested/c.txt".to_string(), c),
        ("a.txt".to_string(), a),
        ("b.txt".to_string(), b),
    ];
    assert_eq!(tree_digest(&v), tree_digest(&v2));
}

#[test]
fn json_escaping_and_determinism() {
    let v = Json::obj([
        ("s", Json::Str("a\"b\\c\nd\te\u{1}f".to_string())),
        ("n", Json::Null),
        ("b", Json::Bool(true)),
        ("i", Json::Int(-42)),
    ]);
    let compact = v.to_compact();
    assert_eq!(
        compact,
        r#"{"s":"a\"b\\c\nd\te\u0001f","n":null,"b":true,"i":-42}"#
    );
    // Determinism: same value renders to identical bytes every time.
    assert_eq!(compact, v.to_compact());
    let pretty = v.to_pretty();
    assert!(pretty.contains("\n"));
    assert_eq!(pretty, v.to_pretty());
}

#[test]
fn json_object_order_is_preserved() {
    let v = Json::obj([("z", Json::Int(1)), ("a", Json::Int(2))]);
    assert_eq!(v.to_compact(), r#"{"z":1,"a":2}"#);
}

#[test]
fn path_safety_rules() {
    assert!(path_is_manifest_safe("a/b.txt"));
    assert!(path_is_manifest_safe("audit-output/inventory.json"));
    assert!(path_is_manifest_safe("fixtures/fetched/abc123/x.lean"));
    assert!(!path_is_manifest_safe("../x"));
    assert!(!path_is_manifest_safe("a/../b"));
    assert!(!path_is_manifest_safe("/absolute"));
    assert!(!path_is_manifest_safe(""));
    assert!(!path_is_manifest_safe("a b"));
    assert!(!path_is_manifest_safe("a\\b"));
    assert!(!path_is_manifest_safe("./a"));
}

#[test]
fn lexer_skips_whitespace_and_groups_dotted_names() {
    let src = "def base : Nat := 1";
    let (toks, diags) = lex(src);
    assert!(diags.is_empty());
    let kinds: Vec<TokKind> = toks.iter().map(|t| t.kind).collect();
    // NOTE: `:=` is two single-byte Punct tokens (the lexer does not merge
    // operator glyphs; nothing downstream needs them merged).
    assert_eq!(
        kinds,
        vec![
            TokKind::Ident, // def
            TokKind::Ident, // base
            TokKind::Punct, // :
            TokKind::Ident, // Nat
            TokKind::Punct, // :
            TokKind::Punct, // =
            TokKind::Num,   // 1
        ]
    );
    assert_eq!(toks[1].text(src), "base");
}

#[test]
fn lexer_member_access_is_not_a_name() {
    let src = "def f (x : T) := (x).partial";
    let (toks, diags) = lex(src);
    assert!(diags.is_empty());
    let has_member = toks.iter().any(|t| t.kind == TokKind::MemberAccess);
    assert!(has_member, "`.partial` must lex as one MemberAccess token");
    // No free-standing `partial` ident token:
    assert!(!toks
        .iter()
        .any(|t| t.kind == TokKind::Ident && t.text(src) == "partial"));
}

#[test]
fn lexer_unterminated_constructs_are_diagnostics() {
    let (toks, diags) = lex("def x := \"unterminated");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].kind, "unterminated_string");
    let (_, diags2) = lex("/- block comment never closed");
    assert_eq!(diags2.len(), 1);
    assert_eq!(diags2[0].kind, "unterminated_block_comment");
    let (_, diags3) = lex("def x := r#\"raw never closed");
    assert_eq!(diags3.len(), 1);
    assert_eq!(diags3[0].kind, "unterminated_raw_string");
    let _ = toks;
}

#[test]
fn lexer_raw_strings_and_block_comments() {
    // Lean source: def s := r#"sorry inside"# -- real  /  /-- doc -/-
    let src = "def s := r#\"sorry inside\"# -- real\n/-- doc -/-";
    let (toks, diags) = lex(src);
    assert!(diags.is_empty());
    // The raw string and both comments must not produce Ident tokens.
    let idents: Vec<&str> = toks
        .iter()
        .filter(|t| t.kind == TokKind::Ident)
        .map(|t| t.text(src))
        .collect();
    assert_eq!(idents, vec!["def", "s"]);
    // The raw string is one RawStr token covering the whole r#"..."#.
    assert!(toks
        .iter()
        .any(|t| t.kind == TokKind::RawStr && t.text(src) == "r#\"sorry inside\"#"));
}

#[test]
fn lexer_guillemet_quoted_names_scan_to_closing_marker() {
    let src = "def \u{ab}weird name\u{bb} : Nat := 1";
    let (toks, diags) = lex(src);
    assert!(diags.is_empty());
    let idents: Vec<&str> = toks
        .iter()
        .filter(|t| t.kind == TokKind::Ident)
        .map(|t| t.text(src))
        .collect();
    assert_eq!(idents, vec!["def", "\u{ab}weird name\u{bb}", "Nat"]);
    // Unterminated guillemet is a coverage diagnostic, not silent truncation.
    let (_, diags2) = lex("def \u{ab}oops : Nat := 1");
    assert_eq!(diags2.len(), 1);
    assert_eq!(diags2[0].kind, "unterminated_guillemet_name");
    assert!(scan::coverage_incomplete(&diags2));
}

#[test]
fn scan_strips_bom_and_records_diagnostic() {
    let src = "\u{feff}axiom sneaky : False";
    let fs = scan::scan_file(src);
    assert_eq!(fs.findings.len(), 1);
    assert_eq!(fs.findings[0].kind, "axiom");
    assert_eq!(fs.findings[0].detail, "sneaky");
    assert_eq!(fs.decls.len(), 1);
    assert_eq!(
        fs.decls[0].start, 0,
        "offsets are BOM-stripped-source relative"
    );
    assert_eq!(fs.diags.len(), 1);
    assert_eq!(fs.diags[0].kind, "bom_stripped");
    assert!(
        !scan::coverage_incomplete(&fs.diags),
        "a stripped BOM alone must not mark lexical coverage incomplete"
    );
}

#[test]
fn keyword_runs_split_at_non_identifier_bytes() {
    assert_eq!(scan::keyword_runs("sorry"), vec!["sorry"]);
    assert_eq!(scan::keyword_runs("sorryAx_user"), vec!["sorryAx_user"]);
    // Lean allows apostrophes in names: they stay inside a run.
    assert_eq!(scan::keyword_runs("sorry'"), vec!["sorry'"]);
    // Unicode-adjacent hazard tokens split to expose the keyword run.
    assert_eq!(scan::keyword_runs("sorry\u{27e9}"), vec!["sorry"]);
    assert_eq!(
        scan::keyword_runs("\u{27e8}by sorry\u{27e9}"),
        vec!["by", "sorry"]
    );
    // Pure-unicode identifiers have no ASCII runs; partial ones are safe.
    assert_eq!(scan::keyword_runs("\u{3b1}\u{3b2}"), Vec::<&str>::new());
    assert_eq!(scan::keyword_runs("uses_\u{3b1}\u{3b2}"), vec!["uses_"]);
}

#[test]
fn count_lines_semantics() {
    assert_eq!(count_lines(""), 0);
    assert_eq!(count_lines("a"), 1);
    assert_eq!(count_lines("a\n"), 1);
    assert_eq!(count_lines("a\nb"), 2);
    assert_eq!(count_lines("a\nb\n"), 2);
}
