//! Hazard scanning + declaration-site extraction over a lexed Lean file.
//!
//! The hazard taxonomy is aligned *by name* with `lean-trust-scan` 0.1.6
//! (`HazardKind::ALL`), plus two ns-lean-bridge additions called out in the
//! lane brief: `exit` (`#exit`) and `o_bang` (the `O!`-style escape-hatch
//! token). Detection is lexical triage, not elaboration: no Lean kernel,
//! no macro expansion, no execution. A zero-finding file is NOT known to be
//! sound; this crate makes no semantic-adequacy verdict.
//!
//! Declaration heads covered: `theorem lemma def axiom instance structure
//! class inductive coinductive abbrev opaque example`. `namespace`/`end`
//! stack tracking resolves declaration FQNs (lite: `end` pops the namespace
//! stack even if it closes a `section` — documented approximation).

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
/// following lean-trust-scan's command list).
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
    /// Byte offset of the head keyword.
    pub start: usize,
}

/// Result of scanning one file.
#[derive(Debug)]
pub struct FileScan {
    /// Declaration sites, in token order.
    pub decls: Vec<DeclSite>,
    /// Hazard findings, in token order.
    pub findings: Vec<Finding>,
    /// Lexical coverage diagnostics (unterminated constructs).
    pub diags: Vec<LexDiag>,
}

/// True when `t` is a declaration head keyword; returns the canonical kind.
pub fn is_decl_head(t: &str) -> Option<&'static str> {
    DECL_KINDS.iter().copied().find(|k| *k == t)
}

/// Scan one Lean source file: declaration sites + hazard findings +
/// lexical coverage diagnostics.
pub fn scan_file(src: &str) -> FileScan {
    let (toks, diags) = lex(src);
    let mut decls: Vec<DeclSite> = Vec::new();
    let mut findings: Vec<Finding> = Vec::new();

    // Namespace stack for FQN resolution (lite semantics).
    let mut ns_stack: Vec<String> = Vec::new();
    // Kind of the most recent declaration head *seen in token order* (used
    // for sorry_in_instance; body tokens do not reset it, so a `sorry`
    // anywhere in an instance's body attributes to that instance).
    let mut last_head: Option<&'static str> = None;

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

        match text {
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
            "elab" => findings.push(Finding {
                kind: "elab",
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
                kind: "doc_comment_required",
                line: tok.line,
                detail: String::new(),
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
            "namespace" => {
                if let Some(next) = toks.get(idx + 1) {
                    if next.kind == TokKind::Ident {
                        ns_stack.push(next.text(src).to_string());
                    }
                }
            }
            "end" => {
                ns_stack.pop();
            }
            "partial" => {
                // `partial def` head only: `partial` must be followed by the
                // `def` keyword. (Mathlib member calls like `(x).partial` are
                // lexed as MemberAccess tokens and never reach here.)
                let next_is_def = toks
                    .get(idx + 1)
                    .map(|t| t.kind == TokKind::Ident && t.text(src) == "def")
                    .unwrap_or(false);
                if next_is_def {
                    findings.push(Finding {
                        kind: "partial",
                        line: tok.line,
                        detail: "partial def".to_string(),
                    });
                }
            }
            _ => {
                if ENV_MUTATION_CMDS.contains(&text) {
                    findings.push(Finding {
                        kind: "env_mutation",
                        line: tok.line,
                        detail: text.to_string(),
                    });
                }
            }
        }

        // Declaration heads.
        if let Some(head) = is_decl_head(text) {
            let mut name: Option<String> = None;
            if let Some(next) = toks.get(idx + 1) {
                if next.kind == TokKind::Ident && is_decl_head(next.text(src)).is_none() {
                    name = Some(next.text(src).to_string());
                }
            }
            let fqn = name.as_ref().map(|nm| {
                let mut s = String::new();
                for part in ns_stack.iter() {
                    s.push_str(part);
                    s.push('.');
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
pub fn coverage_incomplete(diags: &[LexDiag]) -> bool {
    !diags.is_empty()
}
