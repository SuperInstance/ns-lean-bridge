//! Deterministic JSON writer (zero dependencies, no parser needed by this
//! crate: this crate only *produces* JSON).
//!
//! Byte-stability rules:
//!
//! - `Json::Object` is an ordered `Vec` of pairs; builders must insert fields
//!   in a fixed order (this crate does: every constructor writes fields in
//!   declaration order).
//! - Strings are escaped minimally and deterministically (`"`, `\\`, and the
//!   C0 control characters; `\n`, `\r`, `\t` get their short forms).
//! - No floating point values are emitted.
//! - Pretty output uses a fixed 2-space indent; compact output no whitespace.

use std::fmt::Write as _;

#[derive(Clone)]
/// A JSON value (write-only in this crate: no parser is needed).
pub enum Json {
    /// JSON `null`.
    Null,
    /// JSON boolean.
    Bool(bool),
    /// JSON signed integer (no floats are ever emitted).
    Int(i64),
    /// JSON string.
    Str(String),
    /// JSON array.
    Array(Vec<Json>),
    /// Ordered key/value pairs (insertion order = output order).
    Object(Vec<(String, Json)>),
}

impl Json {
    /// Build an object from a fixed-order array of pairs.
    pub fn obj<const N: usize>(pairs: [(&str, Json); N]) -> Json {
        Json::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    /// Build an array.
    pub fn arr(items: Vec<Json>) -> Json {
        Json::Array(items)
    }

    /// Compact single-line rendering.
    pub fn to_compact(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, None, 0);
        out
    }

    /// Pretty rendering with 2-space indents.
    pub fn to_pretty(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, Some(2), 0);
        out
    }

    fn write(&self, out: &mut String, indent: Option<usize>, depth: usize) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(i) => {
                let _ = write!(out, "{i}");
            }
            Json::Str(s) => write_string(out, s),
            Json::Array(items) => {
                if items.is_empty() {
                    out.push_str("[]");
                    return;
                }
                out.push('[');
                for (idx, item) in items.iter().enumerate() {
                    if idx > 0 {
                        out.push(',');
                    }
                    newline_indent(out, indent, depth + 1);
                    item.write(out, indent, depth + 1);
                }
                newline_indent(out, indent, depth);
                out.push(']');
            }
            Json::Object(pairs) => {
                if pairs.is_empty() {
                    out.push_str("{}");
                    return;
                }
                out.push('{');
                for (idx, (key, value)) in pairs.iter().enumerate() {
                    if idx > 0 {
                        out.push(',');
                    }
                    newline_indent(out, indent, depth + 1);
                    write_string(out, key);
                    out.push(':');
                    if indent.is_some() {
                        out.push(' ');
                    }
                    value.write(out, indent, depth + 1);
                }
                newline_indent(out, indent, depth);
                out.push('}');
            }
        }
    }
}

fn newline_indent(out: &mut String, indent: Option<usize>, depth: usize) {
    if let Some(unit) = indent {
        out.push('\n');
        for _ in 0..unit * depth {
            out.push(' ');
        }
    }
}

fn write_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Validate that a string is safe as a MAV artifact path: relative, no `.`
/// or `..` segments, no backslashes, charset `[A-Za-z0-9._-/]`.
pub fn path_is_manifest_safe(p: &str) -> bool {
    if p.is_empty() || p.starts_with('/') {
        return false;
    }
    if p.contains('\\') || p.contains(':') || p.contains(' ') {
        return false;
    }
    for seg in p.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return false;
        }
        for b in seg.bytes() {
            let ok = b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-';
            if !ok {
                return false;
            }
        }
    }
    true
}
