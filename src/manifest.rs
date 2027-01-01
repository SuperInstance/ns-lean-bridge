//! MAV2 manifest emission (format per `manifest-audit-verifier` 0.1.1,
//! `docs/manifest-format.md`, REV 2).
//!
//! This crate emits MAV2 manifests pinning its own audit artifacts and the
//! audited corpus tree. It does not *verify* manifests (that is
//! manifest-audit-verifier's job) — but the bytes it emits follow the same
//! grammar, including the path-safety rules and the mandatory trailing
//! newline.

use crate::json::path_is_manifest_safe;

/// MAV2 rendering error (unsafe path, bad digest shape, bad tree name).
#[derive(Debug)]
pub struct MavError(pub String);

impl std::fmt::Display for MavError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "MAV2 error: {}", self.0)
    }
}

impl std::error::Error for MavError {}

/// A `tree` directive: pins a directory with one MAV2 tree digest.
#[derive(Debug, Clone)]
pub struct TreeDir {
    /// Identifier, unique within the manifest: `[A-Za-z0-9_-]{1,64}`.
    pub name: String,
    /// Directory relative to the manifest root (no `..`, MAV-safe charset).
    pub root: String,
    /// Number of regular files under the tree root.
    pub files: u64,
    /// MAV2 tree digest, 64 lowercase hex.
    pub sha256: String,
}

/// A `provides` directive: pins one artifact this crate produced.
#[derive(Debug, Clone)]
pub struct Provides {
    /// Artifact path relative to the manifest root.
    pub path: String,
    /// Artifact digest, 64 lowercase hex.
    pub sha256: String,
    /// Artifact schema id.
    pub schema: String,
}

/// A complete MAV2 document.
#[derive(Debug, Clone)]
pub struct Mav2 {
    /// Subject crate, e.g. `ns-lean-bridge@0.1.0`.
    pub subject: String,
    /// Schema id of this manifest document.
    pub schema: String,
    /// Generation time, milliseconds since the Unix epoch.
    pub generated_ms: u64,
    /// Leading comment lines (rendered after the magic line).
    pub comments: Vec<String>,
    /// `tree` directives pinning corpus directories.
    pub trees: Vec<TreeDir>,
    /// `provides` directives pinning this crate's artifacts.
    pub provides: Vec<Provides>,
}

impl Mav2 {
    /// Render the manifest text. Ends with a newline (MAV2 requirement).
    ///
    /// Returns `MavError` when a tree/provides path violates MAV2 path
    /// safety, a tree name violates the identifier rule, or a digest is not
    /// 64 lowercase hex — an unverifiable manifest is never emitted.
    pub fn render(&self) -> Result<String, MavError> {
        let mut out = String::from("MAV2\n");
        for c in &self.comments {
            let line = c.replace('\n', " ");
            if line.starts_with('#') {
                out.push_str(&line);
            } else {
                out.push_str("# ");
                out.push_str(&line);
            }
            out.push('\n');
        }
        out.push_str(&format!("manifest {}\n", self.subject));
        out.push_str(&format!("schema {}\n", self.schema));
        out.push_str(&format!("generated_ms {}\n", self.generated_ms));
        for t in &self.trees {
            if !(1..=64).contains(&t.name.len()) {
                return Err(MavError(format!(
                    "tree name must be 1..=64 chars: {}",
                    t.name
                )));
            }
            if !t
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                return Err(MavError(format!("tree name charset violated: {}", t.name)));
            }
            if !path_is_manifest_safe(&t.root) {
                return Err(MavError(format!("tree root is not MAV2-safe: {}", t.root)));
            }
            if !is_hex64(&t.sha256) {
                return Err(MavError(format!("tree digest is not 64 hex: {}", t.sha256)));
            }
            out.push_str(&format!(
                "tree {} root={} files={} sha256={}\n",
                t.name, t.root, t.files, t.sha256
            ));
        }
        for p in &self.provides {
            if !path_is_manifest_safe(&p.path) {
                return Err(MavError(format!(
                    "artifact path is not MAV2-safe: {}",
                    p.path
                )));
            }
            if !is_hex64(&p.sha256) {
                return Err(MavError(format!(
                    "artifact digest is not 64 hex: {}",
                    p.sha256
                )));
            }
            out.push_str(&format!(
                "provides {} artifact {} sha256 {} schema {}\n",
                self.subject, p.path, p.sha256, p.schema
            ));
        }
        Ok(out)
    }
}

/// Validate a 64-char lowercase-hex digest string.
pub fn is_hex64(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
