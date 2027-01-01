//! # ns-lean-bridge
//!
//! Lean-source trust auditor — the **audit aggregator** of the CLAY-NS
//! Phase-0 spike. Given a repo checkout and a pinned commit, it produces:
//!
//! - a machine-readable **inventory** (canonical JSON + SHA-256 digest):
//!   every file, every declaration site (`theorem`/`lemma`/`def`/`axiom`/
//!   `instance`/…), every hazard finding with line numbers;
//! - a **proof-graph-lite** uses-edge list (declaration -> uses edges);
//! - a **MAV2 manifest** (manifest-audit-verifier 0.1.1 format) pinning the
//!   artifacts and the corpus tree;
//! - a **re-verify CLI contract**: same checkout + same commit => same
//!   byte-stable inventory digest.
//!
//! It deliberately does NOT duplicate its heritage crates
//! (`lean-trust-scan` 0.1.6 lexer-level hazard scan, `claim-surface` 0.1.6
//! claim-surface extraction): it aggregates file sets, inventories, and
//! digests, with a hazard taxonomy aligned *by name* with lean-trust-scan.
//!
//! ## Program law
//!
//! **Inspectability, not authority.** This crate makes ZERO claims about
//! the mathematical correctness of anything it audits. A sorry-free, axiom-
//! clean inventory does not mean a development is sound; a finding list does
//! not mean it is unsound. Output is evidence for humans and tools to
//! re-check.
//!
//! ## Design
//!
//! - zero third-party dependencies;
//! - `#![forbid(unsafe_code)]`;
//! - hand-written SHA-256 (FIPS 180-4), JSON writer, Lean lexer;
//! - MSRV target 1.70 (edition 2021, no let-chains, no let-else);
//! - deterministic output: no timestamps in inventory.json (the manifest
//!   carries `generated_ms`), sorted file lists, fixed field order.
//!
//! ## Example
//!
//! Lexical scan of one Lean snippet. A `sorry` finding is a source fact,
//! not a verdict on the surrounding mathematics.
//!
//! ```rust
//! use ns_lean_bridge::scan::scan_file;
//!
//! let scan = scan_file("theorem challenge : True := by sorry\n");
//! assert_eq!(scan.decls.len(), 1);
//! assert_eq!(scan.decls[0].fqn.as_deref(), Some("challenge"));
//! assert_eq!(scan.findings.len(), 1);
//! assert_eq!(scan.findings[0].kind, "sorry");
//! assert_eq!(scan.findings[0].line, 1);
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod inventory;
pub mod json;
pub mod lexer;
pub mod manifest;
pub mod scan;
pub mod sha256;
pub mod tree;

pub use inventory::{audit_tree, AuditError, Inventory};
