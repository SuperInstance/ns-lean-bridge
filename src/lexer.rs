//! A small Lean-aware lexical scanner (no regex, no dependencies).
//!
//! Purpose: give `scan.rs` a token stream in which comments, strings and raw
//! strings are *classified* tokens (never identifier/command candidates), so
//! hazard keywords inside prose or data cannot fire. This is the same
//! lexical-discipline the heritage `lean-trust-scan` uses, reimplemented here
//! because this crate has zero dependencies.
//!
//! Known lexical simplifications (documented, heuristic triage only):
//!
//! - Any non-ASCII byte is treated as an identifier character. Lean unicode
//!   identifiers work; unicode *punctuation* (e.g. `→`) is therefore lexed as
//!   an identifier-like token. Since the M4 audit round, hazard keyword
//!   matching in `scan.rs` runs over the maximal ASCII identifier runs of
//!   each token, so a keyword glued to non-ASCII bytes (`sorry⟩`) still
//!   fires while unicode identifier structure is preserved. `«quoted
//!   name»` (Lean's guillemet name escape) scans as ONE identifier token
//!   up to the closing `»`, even across spaces.
//! - Dotted names (`A.B.c`) are merged into one identifier token when the dot
//!   is followed by an identifier start; `x.1` projections and `1.5` numbers
//!   are not.
//! - Unterminated block comments / strings / raw strings produce a
//!   [`LexDiag`] and consume to end of file (coverage-completeness signal,
//!   mirroring lean-trust-scan's diagnostic policy: absence of findings on
//!   incomplete lexical coverage must not be reported as clean).

/// Token classes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TokKind {
    /// Identifier or dotted identifier (includes unicode bytes as ident chars).
    Ident,
    /// Numeric literal (digits with optional `.`-digit, hex, exponent, suffix).
    Num,
    /// `"..."` string (incl. escapes).
    Str,
    /// `r"..."`, `r#"..."#`, ... raw string.
    RawStr,
    /// `-- ...` line comment.
    LineComment,
    /// `/- ... -/` block comment (nested).
    BlockComment,
    /// Field/member access: `.` immediately followed by an identifier
    /// (e.g. `(expr).partial`, `x.field`). Never a free-standing name
    /// reference: excluded from hazard matching and the uses graph.
    MemberAccess,
    /// Single ASCII punctuation byte.
    Punct,
}

/// One lexical token; `start`/`end` are byte offsets into the source.
#[derive(Clone, Copy, Debug)]
pub struct Tok {
    /// Token class.
    pub kind: TokKind,
    /// Byte offset of the token's first byte.
    pub start: usize,
    /// Byte offset one past the token's last byte.
    pub end: usize,
    /// 1-based line of the token's first byte.
    pub line: u32,
}

impl Tok {
    /// Token text as a `&str` slice of the source.
    pub fn text<'a>(&self, src: &'a str) -> &'a str {
        &src[self.start..self.end]
    }
}

/// A lexical coverage diagnostic.
#[derive(Clone, Copy, Debug)]
pub struct LexDiag {
    /// One of: `unterminated_block_comment`, `unterminated_string`,
    /// `unterminated_raw_string`, `unterminated_guillemet_name`,
    /// `bom_stripped` (a normalization notice, not a coverage gap).
    pub kind: &'static str,
    /// 1-based line where the unterminated construct starts.
    pub line: u32,
}

/// Lex `src` into tokens + coverage diagnostics.
pub fn lex(src: &str) -> (Vec<Tok>, Vec<LexDiag>) {
    let b = src.as_bytes();
    let mut toks: Vec<Tok> = Vec::with_capacity(b.len() / 8 + 16);
    let mut diags: Vec<LexDiag> = Vec::new();
    let mut i = 0usize;
    let mut line: u32 = 1;
    let n = b.len();

    while i < n {
        let c = b[i];
        let start_line = line;
        let start = i;

        // Line comment: `--` to end of line (newline not included).
        if c == b'-' && i + 1 < n && b[i + 1] == b'-' {
            let mut j = i + 2;
            while j < n && b[j] != b'\n' {
                j += 1;
            }
            toks.push(Tok {
                kind: TokKind::LineComment,
                start,
                end: j,
                line: start_line,
            });
            i = j;
            continue;
        }

        // Block comment: `/-` ... `-/-`, nestable.
        if c == b'/' && i + 1 < n && b[i + 1] == b'-' {
            let mut j = i + 2;
            let mut depth = 1usize;
            let mut closed = false;
            while j < n {
                if b[j] == b'/' && j + 1 < n && b[j + 1] == b'-' {
                    depth += 1;
                    j += 2;
                    continue;
                }
                if b[j] == b'-' && j + 1 < n && b[j + 1] == b'/' {
                    depth -= 1;
                    j += 2;
                    if depth == 0 {
                        closed = true;
                        break;
                    }
                    continue;
                }
                if b[j] == b'\n' {
                    line += 1;
                }
                j += 1;
            }
            toks.push(Tok {
                kind: TokKind::BlockComment,
                start,
                end: j.min(n),
                line: start_line,
            });
            if !closed {
                diags.push(LexDiag {
                    kind: "unterminated_block_comment",
                    line: start_line,
                });
            }
            i = j.min(n);
            continue;
        }

        // String: `"..."` with backslash escapes.
        if c == b'"' {
            let mut j = i + 1;
            let mut closed = false;
            while j < n {
                if b[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if b[j] == b'"' {
                    j += 1;
                    closed = true;
                    break;
                }
                if b[j] == b'\n' {
                    line += 1;
                }
                j += 1;
            }
            toks.push(Tok {
                kind: TokKind::Str,
                start,
                end: j.min(n),
                line: start_line,
            });
            if !closed {
                diags.push(LexDiag {
                    kind: "unterminated_string",
                    line: start_line,
                });
            }
            i = j.min(n);
            continue;
        }

        // Raw string: `r"..."`, `r#"..."#`, `r##"..."##`, ...
        if c == b'r' {
            let mut h = i + 1;
            while h < n && b[h] == b'#' {
                h += 1;
            }
            if h < n && b[h] == b'"' {
                let hashes = h - i - 1;
                let mut j = h + 1;
                let mut closed = false;
                while j < n {
                    if b[j] == b'"' {
                        // The terminator is `"` followed by exactly `hashes`
                        // '#' characters.
                        let mut m = 0;
                        while j + 1 + m < n && b[j + 1 + m] == b'#' {
                            m += 1;
                        }
                        if m == hashes {
                            j += 1 + m;
                            closed = true;
                            break;
                        }
                    }
                    if b[j] == b'\n' {
                        line += 1;
                    }
                    j += 1;
                }
                toks.push(Tok {
                    kind: TokKind::RawStr,
                    start,
                    end: j.min(n),
                    line: start_line,
                });
                if !closed {
                    diags.push(LexDiag {
                        kind: "unterminated_raw_string",
                        line: start_line,
                    });
                }
                i = j.min(n);
                continue;
            }
            // `r` not followed by a raw-string quote: fall through to ident.
        }

        // Guillemet-quoted identifier: « ... » scans as one token even
        // across spaces (Lean's name escape). Unterminated consumes to EOF.
        if c == 0xC2 && i + 1 < n && b[i + 1] == 0xAB {
            let mut j = i + 2;
            let mut closed = false;
            while j < n {
                if b[j] == 0xC2 && j + 1 < n && b[j + 1] == 0xBB {
                    j += 2;
                    closed = true;
                    break;
                }
                if b[j] == b'\n' {
                    line += 1;
                }
                j += 1;
            }
            toks.push(Tok {
                kind: TokKind::Ident,
                start,
                end: j.min(n),
                line: start_line,
            });
            if !closed {
                diags.push(LexDiag {
                    kind: "unterminated_guillemet_name",
                    line: start_line,
                });
            }
            i = j.min(n);
            continue;
        }

        // Identifier (with dotted continuation).
        if is_ident_start(c) {
            let mut j = i;
            while j < n && is_ident_cont(b[j]) {
                j += 1;
            }
            // dotted continuation: `.name` stays in the same token
            loop {
                if j < n && b[j] == b'.' && j + 1 < n && is_ident_start(b[j + 1]) {
                    let mut k = j + 1;
                    while k < n && is_ident_cont(b[k]) {
                        k += 1;
                    }
                    if k > j + 1 {
                        j = k;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            toks.push(Tok {
                kind: TokKind::Ident,
                start,
                end: j,
                line: start_line,
            });
            i = j;
            continue;
        }

        // Numeric literal.
        if c.is_ascii_digit() {
            let mut j = i;
            while j < n {
                if b[j].is_ascii_alphanumeric() || b[j] == b'_' {
                    j += 1;
                } else if b[j] == b'.' && j + 1 < n && b[j + 1].is_ascii_digit() {
                    j += 2;
                } else {
                    break;
                }
            }
            toks.push(Tok {
                kind: TokKind::Num,
                start,
                end: j,
                line: start_line,
            });
            i = j;
            continue;
        }

        // Newline: line bookkeeping only.
        if c == b'\n' {
            line += 1;
            i += 1;
            continue;
        }

        // Whitespace: skipped, never tokenized (space, tab, CR).
        if c == b' ' || c == b'\t' || c == b'\r' {
            i += 1;
            continue;
        }

        // Member access: `.` immediately followed by an identifier start
        // (field notation after `)`/`]`/`}`, or a leading-dot projection).
        // Consumed as one token so `.partial`-style members can never be
        // mistaken for the `partial def` modifier or a name reference.
        if c == b'.' && i + 1 < n && is_ident_start(b[i + 1]) {
            let mut j = i + 1;
            while j < n && is_ident_cont(b[j]) {
                j += 1;
            }
            // dotted continuation inside the member name
            loop {
                if j < n && b[j] == b'.' && j + 1 < n && is_ident_start(b[j + 1]) {
                    let mut k = j + 1;
                    while k < n && is_ident_cont(b[k]) {
                        k += 1;
                    }
                    if k > j + 1 {
                        j = k;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            toks.push(Tok {
                kind: TokKind::MemberAccess,
                start,
                end: j,
                line: start_line,
            });
            i = j;
            continue;
        }

        // Punctuation: one ASCII byte (non-ASCII bytes are ident chars above).
        toks.push(Tok {
            kind: TokKind::Punct,
            start,
            end: i + 1,
            line: start_line,
        });
        i += 1;
    }

    (toks, diags)
}

fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c >= 0x80
}

fn is_ident_cont(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'\'' || c >= 0x80
}

/// Count lines of a source file (trailing newline does not add a line).
pub fn count_lines(src: &str) -> u32 {
    let mut n = 1u32;
    for byte in src.as_bytes() {
        if *byte == b'\n' {
            n += 1;
        }
    }
    if src.ends_with('\n') {
        n -= 1;
    }
    if src.is_empty() {
        n = 0;
    }
    n
}
