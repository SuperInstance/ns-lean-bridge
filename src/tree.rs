//! Canonical MAV2 tree digests.
//!
//! Algorithm copied *in spirit and in detail* from `manifest-audit-verifier`
//! 0.1.1 (`src/tree.rs`), so that manifests emitted by this crate can be
//! verified by that crate's tooling:
//!
//! 1. Collect every regular file under the tree root.
//! 2. Compute each file's SHA-256.
//! 3. Sort by path relative to the tree root, ascending byte order.
//! 4. Concatenate `"<relpath>\n<sha256hex>\n"` for each file in order.
//! 5. The tree digest is the SHA-256 of that concatenation.
//!
//! Cross-validated in `tests/unit.rs` against the `manifest-audit-verifier`
//! demo fixture digest (`d73f789e…`).

use crate::sha256;

/// One file of a tree: its path relative to the tree root, and its SHA-256
/// digest.
pub type TreeFile = (String, [u8; 32]);

/// The canonical byte string a tree digest is computed over.
pub fn canonical_bytes(files: &[TreeFile]) -> Vec<u8> {
    let mut sorted: Vec<&TreeFile> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let mut out = Vec::new();
    for (path, digest) in sorted {
        out.extend_from_slice(path.as_bytes());
        out.push(b'\n');
        out.extend_from_slice(sha256::hex(digest).as_bytes());
        out.push(b'\n');
    }
    out
}

/// The tree digest of a set of files.
pub fn tree_digest(files: &[TreeFile]) -> [u8; 32] {
    sha256::sha256(&canonical_bytes(files))
}

/// The tree digest as lowercase hex.
pub fn tree_digest_hex(files: &[TreeFile]) -> String {
    sha256::hex(&tree_digest(files))
}
