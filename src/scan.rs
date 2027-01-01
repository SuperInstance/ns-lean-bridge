//! Hazard scanning + declaration-site extraction over a lexed Lean file.
//!
//! The hazard taxonomy is aligned *by name* with `lean-trust-scan` 0.1.6
//! (`HazardKind::ALL`), plus two ns-lean-bridge additions called out in the
//! lane brief: `exit` (`#exit`) and `o_bang` (the `O!`-style escape-hatch
//! token). Since the M4 audit round (2027-01-01) six further documented
//! ns-lean-bridge extensions close the metaprogramming blind spot: `csimp`,
//! `macro_rules`, `elab_rules`, `syntax`, `notation`, `declare_syntax_cat`.
//! The heritage names are unchanged and the extensions are appended at the
//! end of [`HAZARD_KINDS`]; see `KNOWN-LIMITS.md`. Detection is lexical
//! triage, not elaboration: no Lean kernel, no macro expansion, no
//! execution. A zero-finding file is NOT known to be sound; this crate
//! makes no semantic-adequacy verdict.
//!
//! Matching rules established by the M4 audit round:
//!
//! - A leading UTF-8 BOM is stripped and recorded as a `bom_stripped`
//!   diagnostic; token offsets are relative to the stripped source.
//! - Hazard keywords are matched against the maximal ASCII identifier runs
//!   inside each identifier token ([`keyword_runs`]), so `sorry⟩` and
//!   `admit→` fire. Structural keywords (declaration heads, `namespace`,
//!   `section`, `end`, `partial`) still match the WHOLE token, keeping
//!   unicode identifier semantics intact.
//! - The name token of a declaration is not a hazard use: `theorem sorry`
//!   declares a name, it does not invoke the `sorry` tactic.
//! - `namespace`/`section`/`end` share one frame stack; `end` pops exactly
//!   one frame, `end X` pops up to and including namespace `X`, and a
//!   section's `end` can never pop a namespace (FQN stability).
//!
//! Declaration heads covered: `theorem lemma def axiom instance structure
//! class inductive coinductive abbrev opaque example`.

use crate::lexer::{lex, LexDiag, TokKind};

/// Canonical hazard-kind names (order = lexical triage order, used in
/// reports). Aligned with lean-trust-scan 0.1.6 where names overlap.
pub const HAZARD_KINDS: &[&str] = &[
    "sorry",
    "sorry_in_instance",
    "sorry_ax",
    "admit",
    "axiom",
    "native_decide",
    "implemented_by",
    "extern",
    "unsafe",
    "macro",
    "elab",
    "run_cmd",
    "eval",
    "exit",
    "guard_msgs",
    "print_axioms",
    "simp_panic",
    "doc_comment_required",
    "set_option",
    "env_mutation",
    "io_process",
    "partial",
    "o_bang",
    // --- ns-lean-bridge extensions (lane brief + M4 audit round) ---------
    // `#exit` and `O!` were the lane-brief additions; the six appended by
    // the M4 audit round cover the metaprogramming surfaces (audit
    // bypass #3: a09 read perfectly clean) and the compiled-implementation
    // swap (audit bypass #1 / ledger row 7: `@[csimp]` was invisible).
    "csimp",
    "macro_rules",
    "elab_rules",
    "syntax",
    "notation",
    "declare_syntax_cat",
];

/// Declaration head kinds recorded in the inventory.
pub const DECL_KINDS: &[&str] = &[
    "theorem",
    "lemma",
    "def",
    "axiom",
    "instance",
    "structure",
    "class",
    "inductive",
    "coinductive",
    "abbrev",
    "opaque",
    "example",
];

/// Commands that mutate the Lean environment (env-mutation hazard family,
/// following lean-trust-scan's command list). `add_decl_doc` is also the
/// trigger for `doc_comment_required` (see below), which fires first.
const ENV_MUTATION_CMDS: &[&str] = &[
    "initialize",
    "builtin_initialize",
    "register_option",
    "register_extension",
    "register_simp_arg_ext",
    "add_decl_doc",
];

/// One hazard finding.
#[derive(Clone, Debug)]
pub struct Finding {
    /// Canonical kind name (see [`HAZARD_KINDS`]).
    pub kind: &'static str,
    /// 1-based line.
    pub line: u32,
    /// Optional detail (e.g. the set_option option name, the axiom name).
    pub detail: String,
}

/// One declaration site.
#[derive(Clone, Debug)]
pub struct DeclSite {
    /// Head kind (see [`DECL_KINDS`]).
    pub kind: &'static str,
    /// Name as written after the head (None for anonymous `example` /
    /// `instance : ...`).
    pub name: Option<String>,
    /// Namespace-resolved fully-qualified name (None when name is None).
    pub fqn: Option<String>,
    /// 1-based line of the head keyword.
    pub line: u32,
    /// Byte offset of the head keyword (BOM-stripped source coordinates).
    pub start: usize,
}

/// Result of scanning one file.
#[derive(Debug)]
pub struct FileScan {
    /// Declaration sites, in token order.
    pub decls: Vec<DeclSite>,
    /// Hazard findings, in token order.
    pub findings: Vec<Finding>,
    /// Lexical coverage diagnostics (unterminated constructs) plus
    /// normalization notices (`bom_stripped`).
    pub diags: Vec<LexDiag>,
}

/// True when `t` is a declaration head keyword; returns the canonical kind.
pub fn is_decl_head(t: &str) -> Option<&'static str> {
    DECL_KINDS.iter().copied().find(|k| *k == t)
}

/// Split off a single leading UTF-8 BOM (`U+FEFF`). Returns the stripped
/// source and whether a BOM was present.
pub fn strip_bom(src: &str) -> (&str, bool) {
    match src.strip_prefix('\u{feff}') {
        Some(rest) => (rest, true),
        None => (src, false),
    }
}

/// The maximal runs of ASCII identifier characters (`[A-Za-z0-9_]`) in
/// `text`. Hazard keywords are matched against these runs so that a keyword
/// glued to non-ASCII bytes (`sorry\u{27e9}`, `admit\u{2192}`) still fires
/// (M4 audit bypass #1). Apostrophes stay inside a run: `sorry'` is a
/// different Lean identifier than `sorry` and must not fire.
pub fn keyword_runs(text: &str) -> Vec<&str> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        if is_ascii_ident(b[i]) {
            let s = i;
            while i < b.len() && is_ascii_ident(b[i]) {
                i += 1;
            }
            out.push(&text[s..i]);
        } else {
            i += 1;
        }
    }
    out
}

/// Apostrophes are Lean identifier-continuation characters; the work-order
/// class `[^A-Za-z0-9_]` is widened by `'` deliberately (a name like
/// `sorry'` is not the `sorry` tactic).
fn is_ascii_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'\''
}

/// One frame of the namespace/section tracking stack.
enum Frame {
    /// `namespace X` — contributes `X.` to declaration FQNs.
    Ns(String),
    /// `section` (named or not) — tracked so its `end` pops the section,
    /// never a surrounding namespace.
    Section,
}

/// Scan one Lean source file: declaration sites + hazard findings +
/// lexical coverage diagnostics. A leading BOM is stripped; all offsets
/// and token slices are relative to the stripped source.
pub fn scan_file(src: &str) -> FileScan {
    let (src, bom) = strip_bom(src);
    let (toks, mut diags) = lex(src);
    if bom {
        diags.insert(
            0,
            LexDiag {
                kind: "bom_stripped",
                line: 1,
            },
        );
    }
    let mut decls: Vec<DeclSite> = Vec::new();
    let mut findings: Vec<Finding> = Vec::new();

    // Namespace/section frame stack for FQN resolution.
    let mut frames: Vec<Frame> = Vec::new();
    // Kind of the most recent declaration head *seen in token order* (used
    // for sorry_in_instance; body tokens do not reset it, so a `sorry`
    // anywhere in an instance's body attributes to that instance).
    let mut last_head: Option<&'static str> = None;
    // Token index of the most recent declaration's OWN NAME — that token is
    // a definition site, not a hazard use (M4 fp #19).
    let mut own_name_idx: Option<usize> = None;

    let mut idx = 0usize;
    while idx < toks.len() {
        let tok = toks[idx];
        if tok.kind != TokKind::Ident {
            // `#exit` / `#eval`: Punct('#') followed by Ident.
            if tok.kind == TokKind::Punct
                && tok.text(src) == "#"
                && idx + 1 < toks.len()
                && toks[idx + 1].kind == TokKind::Ident
            {
                let name = toks[idx + 1].text(src);
                if name == "exit" {
                    findings.push(Finding {
                        kind: "exit",
                        line: tok.line,
                        detail: "#exit".to_string(),
                    });
                } else if name == "eval" {
                    findings.push(Finding {
                        kind: "eval",
                        line: tok.line,
                        detail: "#eval".to_string(),
                    });
                } else if name == "print"
                    && idx + 2 < toks.len()
                    && toks[idx + 2].kind == TokKind::Ident
                    && toks[idx + 2].text(src) == "axioms"
                {
                    // `#print axioms <name>` — an axiom-dependency print command.
                    findings.push(Finding {
                        kind: "print_axioms",
                        line: tok.line,
                        detail: toks
                            .get(idx + 3)
                            .filter(|t| t.kind == TokKind::Ident)
                            .map(|t| t.text(src).to_string())
                            .unwrap_or_default(),
                    });
                }
            }
            idx += 1;
            continue;
        }

        let text = tok.text(src);

        // `O!` escape-hatch token: ident `O` immediately followed by `!`.
        if text == "O"
            && idx + 1 < toks.len()
            && toks[idx + 1].kind == TokKind::Punct
            && toks[idx + 1].text(src) == "!"
            && toks[idx + 1].start == tok.end
        {
            findings.push(Finding {
                kind: "o_bang",
                line: tok.line,
                detail: "O!".to_string(),
            });
        }

        // IO.Process / process.exit style paths (dotted idents, prefix-matched
        // so `IO.Process.spawn`, `process.exit` etc. all fire).
        let lower = text.to_ascii_lowercase();
        if lower.starts_with("io.process")
            || lower.starts_with("process.exit")
            || lower.starts_with("io.process.exit")
        {
            findings.push(Finding {
                kind: "io_process",
                line: tok.line,
                detail: text.to_string(),
            });
        }

        // Structural commands: matched against the WHOLE token (unicode
        // identifier semantics preserved — these are declaration-structure
        // keywords, not hazard keywords).
        match text {
            "namespace" => {
                if let Some(next) = toks.get(idx + 1) {
                    if next.kind == TokKind::Ident {
                        frames.push(Frame::Ns(next.text(src).to_string()));
                    }
                }
            }
            "section" => {
                frames.push(Frame::Section);
            }
            "end" => {
                // `end` pops one frame; `end X` pops up to and including
                // the innermost namespace named X. The next token is only
                // treated as the closed name when it is not itself a
                // structural keyword (a bare `end` is followed by whatever
                // command comes next).
                let target = toks
                    .get(idx + 1)
                    .filter(|t| {
                        t.kind == TokKind::Ident
                            && is_decl_head(t.text(src)).is_none()
                            && !matches!(t.text(src), "end" | "section" | "namespace")
                    })
                    .map(|t| t.text(src));
                match target {
                    None => {
                        frames.pop();
                    }
                    Some(x) => {
                        match frames
                            .iter()
                            .rposition(|f| matches!(f, Frame::Ns(n) if n == x))
                        {
                            Some(pos) => frames.truncate(pos),
                            None => {
                                frames.pop();
                            }
                        }
                    }
                }
            }
            "partial" => {
                // `partial def` / `partial fixpoint` heads (M4 bypass #8:
                // the fixpoint forms produced neither a finding nor any
                // record at all). Mathlib member calls like `(x).partial`
                // are lexed as MemberAccess tokens and never reach here.
                for kw in ["def", "fixpoint"] {
                    let hit = toks
                        .get(idx + 1)
                        .map(|t| t.kind == TokKind::Ident && t.text(src) == kw)
                        .unwrap_or(false);
                    if hit {
                        findings.push(Finding {
                            kind: "partial",
                            line: tok.line,
                            detail: format!("partial {kw}"),
                        });
                        break;
                    }
                }
            }
            "partial_fixpoint" => {
                findings.push(Finding {
                    kind: "partial",
                    line: tok.line,
                    detail: "partial_fixpoint".to_string(),
                });
            }
            _ => {}
        }

        // Hazard keyword matching over the ASCII runs of this token.
        // Skipped on a declaration's own name token (M4 fp #19).
        if own_name_idx != Some(idx) {
            for kw in keyword_runs(text) {
                match kw {
                    "sorry" => {
                        let kind = if last_head == Some("instance") {
                            "sorry_in_instance"
                        } else {
                            "sorry"
                        };
                        findings.push(Finding {
                            kind,
                            line: tok.line,
                            detail: String::new(),
                        });
                    }
                    "sorryAx" => findings.push(Finding {
                        kind: "sorry_ax",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "admit" => findings.push(Finding {
                        kind: "admit",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "native_decide" => findings.push(Finding {
                        kind: "native_decide",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "implemented_by" => findings.push(Finding {
                        kind: "implemented_by",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "csimp" => findings.push(Finding {
                        kind: "csimp",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "extern" => findings.push(Finding {
                        kind: "extern",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "unsafe" => findings.push(Finding {
                        kind: "unsafe",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "macro" => findings.push(Finding {
                        kind: "macro",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "macro_rules" => findings.push(Finding {
                        kind: "macro_rules",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "elab" => findings.push(Finding {
                        kind: "elab",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "elab_rules" => findings.push(Finding {
                        kind: "elab_rules",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "run_cmd" => findings.push(Finding {
                        kind: "run_cmd",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "guard_msgs" => findings.push(Finding {
                        kind: "guard_msgs",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "print_axioms" => findings.push(Finding {
                        kind: "print_axioms",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "simp_panic" => findings.push(Finding {
                        kind: "simp_panic",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "add_decl_doc" => findings.push(Finding {
                        // Honest semantics (M4 fp #22): this heritage kind
                        // fires on the add_decl_doc COMMAND (retroactive
                        // doc attachment), not on a missing doc comment.
                        // See KNOWN-LIMITS.md.
                        kind: "doc_comment_required",
                        line: tok.line,
                        detail: "add_decl_doc".to_string(),
                    }),
                    "set_option" => {
                        let detail = toks
                            .get(idx + 1)
                            .filter(|t| t.kind == TokKind::Ident)
                            .map(|t| t.text(src).to_string())
                            .unwrap_or_default();
                        findings.push(Finding {
                            kind: "set_option",
                            line: tok.line,
                            detail,
                        });
                    }
                    "quote" => findings.push(Finding {
                        kind: "elab",
                        line: tok.line,
                        detail: "quote".to_string(),
                    }),
                    "syntax" => findings.push(Finding {
                        kind: "syntax",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "notation" => findings.push(Finding {
                        kind: "notation",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    "declare_syntax_cat" => findings.push(Finding {
                        kind: "declare_syntax_cat",
                        line: tok.line,
                        detail: String::new(),
                    }),
                    _ => {
                        if ENV_MUTATION_CMDS.contains(&kw) {
                            findings.push(Finding {
                                kind: "env_mutation",
                                line: tok.line,
                                detail: kw.to_string(),
                            });
                        }
                    }
                }
            }
        }

        // Declaration heads.
        if let Some(head) = is_decl_head(text) {
            let mut name: Option<String> = None;
            own_name_idx = None;
            if let Some(next) = toks.get(idx + 1) {
                if next.kind == TokKind::Ident && is_decl_head(next.text(src)).is_none() {
                    name = Some(next.text(src).to_string());
                    own_name_idx = Some(idx + 1);
                }
            }
            let fqn = name.as_ref().map(|nm| {
                let mut s = String::new();
                for frame in frames.iter() {
                    if let Frame::Ns(part) = frame {
                        s.push_str(part);
                        s.push('.');
                    }
                }
                s.push_str(nm);
                s
            });
            if head == "axiom" {
                if let Some(nm) = name.as_ref() {
                    findings.push(Finding {
                        kind: "axiom",
                        line: tok.line,
                        detail: nm.clone(),
                    });
                }
            }
            decls.push(DeclSite {
                kind: head,
                name,
                fqn,
                line: tok.line,
                start: tok.start,
            });
            last_head = Some(head);
        }

        idx += 1;
    }

    FileScan {
        decls,
        findings,
        diags,
    }
}

/// True when lexical coverage is incomplete (some construct ran to EOF).
/// Normalization notices (`bom_stripped`) do NOT count as gaps.
pub fn coverage_incomplete(diags: &[LexDiag]) -> bool {
    diags.iter().any(|d| d.kind.starts_with("unterminated_"))
}
