# ns-lean-bridge

`ns-lean-bridge` reads a Lean source tree and writes a machine-readable
audit: which files are present, which declarations they contain, which
classic escape hatches appear (with line numbers), a uses-edge list, and
SHA-256 digests a stranger can recompute.

It does **not** run Lean, build `.olean` files, or decide whether a proof
is correct. A clean inventory is evidence for a human or another tool to
re-check. It is not a certificate of soundness.

This crate is the Phase-0 audit aggregator for the CLAY-NS program. The
first corpus it was run on is `openai/NavierStokesAndEuler` at commit
`f9e8bc5b38b6e212696e8a30e3e91517af887bbd`. That audit is recorded in
`AUDIT-REPORT.md`. Version 0.1.0 is published on crates.io; changes on `main`
since then are not released, and the manifest keeps `publish = false`.

## What a scan reports

Given one Lean file, the library returns declaration sites and hazard
findings. The example below is compiled by `cargo test` as a doctest:

```rust
use ns_lean_bridge::scan::scan_file;

let scan = scan_file("theorem challenge : True := by sorry\n");
assert_eq!(scan.decls.len(), 1);
assert_eq!(scan.decls[0].fqn.as_deref(), Some("challenge"));
assert_eq!(scan.findings.len(), 1);
assert_eq!(scan.findings[0].kind, "sorry");
assert_eq!(scan.findings[0].line, 1);
```

The same lexical rules run over a whole checkout:

- walk relative paths in sorted order;
- extract declaration sites for `theorem lemma def axiom instance structure
  class inductive coinductive abbrev opaque example`, with namespace-resolved
  FQNs;
- scan the lean-trust-scan 0.1.6 hazard names, plus documented
  ns-lean-bridge extensions (`exit`, `o_bang`, and — since the M4 audit
  round — the metaprogramming surfaces `csimp`, `macro_rules`,
  `elab_rules`, `syntax`, `notation`, `declare_syntax_cat`): `sorry`,
  `sorry_in_instance`, `sorry_ax`, `admit`, `axiom`, `native_decide`,
  `implemented_by`, `extern`, `unsafe`, `macro`, `elab`, `run_cmd`,
  `eval` (`#eval`), `exit`, `guard_msgs`, `print_axioms` (`#print axioms`),
  `simp_panic`, `doc_comment_required` (fires on the `add_decl_doc`
  command), `set_option`, `env_mutation`, `io_process`, `partial`
  (`partial def` / `partial fixpoint` / `partial_fixpoint`), `o_bang`,
  `csimp`, `macro_rules`, `elab_rules`, `syntax`, `notation`,
  `declare_syntax_cat`;
- emit canonical JSON inventory (self-labelled evidence-only `scope`
  object included), `graph.jsonl`, a MAV2 manifest, and SHA-256 digests;
- re-verify: same checkout + same commit ⇒ byte-identical inventory
  (`verify` exits 0 PASS / 2 FAIL / 3 MISSING-ARTIFACT — it never fails
  open).

## What it does not do

- It does not replace `lean-trust-scan` or `claim-surface`. It aggregates,
  with an independent zero-dependency implementation.
- It does not execute Lean, elaborate, or macro-expand. The scan is
  lexical triage: no kernel, no regex.
- It does not judge semantic adequacy, proof truth, or mathematical
  correctness.
- It does not fetch the corpus. Fetching lives in `scripts/fetch-corpus.sh`
  and `fixtures/`.

Walk hygiene (M4 audit round): symlinks are never followed and are
recorded in `symlinks_skipped` with their targets; `.git` directories are
excluded from the walk and from `tree-digest` (byte-stability = tracked
source only); a leading UTF-8 BOM is stripped with a `bom_stripped`
diagnostic; `«quoted name»` scans as one identifier token; hazard keywords
match the ASCII runs of identifier tokens so `sorry⟩` fires; a
declaration's own name (`theorem sorry`) is not a hazard use; `end` cannot
pop a namespace through a `section` frame.

The full bypass ledger — every M4 attack, before/after, plus what lexical
triage can NEVER see (macro expansion, elaboration) — lives in
**`KNOWN-LIMITS.md`**. Read it before trusting a clean inventory. A file
with no findings is not known to be sound. Unterminated constructs are
reported as `lex_diags` rather than as a false "clean".

## Design

- zero third-party runtime dependencies;
- `#![forbid(unsafe_code)]` and `#![warn(missing_docs)]`;
- hand-written SHA-256 (FIPS 180-4), JSON writer, Lean lexer, and MAV2
  tree digest (algorithm-compatible with manifest-audit-verifier 0.1.1);
- MSRV 1.70, edition 2021;
- deterministic output: no timestamps in `inventory.json` (the manifest
  carries `generated_ms`), sorted lists, fixed field order.

## CLI

```sh
# audit: walk + scan + inventory + graph + MAV2 manifest; prints digests
cargo run --release -- audit <root> --commit <sha> \
  --out audit-output --manifest-root .

# verify: re-run in memory; byte-compares against <out>/inventory.json
# exit 0 = PASS, 2 = FAIL
cargo run --release -- verify <root> --commit <sha> --out audit-output

# MAV2 tree digest of any directory
cargo run --release -- tree-digest fixtures/fetched/<sha>

# spot-check a pinned artifact
cargo run --release -- digest audit-output/inventory.json

# schema ids + hazard/declaration taxonomy
cargo run --release -- schema
```

`--max-mib N` sets the `.lean` byte budget (default 40). Exceeding it
fails rather than truncating. `--no-budget` audits anyway. `--out` must
live outside the audited root, and `--manifest-root` must reach the
artifacts without `..` (MAV2 rule).

## Schemas

- inventory: `ns-lean-bridge/inventory/v1` (canonical pretty JSON; digest =
  SHA-256 of exactly the file bytes, trailing newline included);
- graph: `ns-lean-bridge/graph/v1` (JSONL, one edge per line);
- manifest: `ns-lean-bridge/manifest/v1` (MAV2).

## First audit, found by this tool

On `openai/NavierStokesAndEuler` @
`f9e8bc5b38b6e212696e8a30e3e91517af887bbd`, the lexical scan found
**4/4 `sorry` occurrences**, all `:= by sorry` in the
`ComparatorChallenges` statement files:

- `ComparatorChallenges/Euler.lean:88`
- `ComparatorChallenges/Euler.lean:184`
- `ComparatorChallenges/NavierStokes.lean:277`
- `ComparatorChallenges/NavierStokes.lean:284`

Those four are intentional challenge placeholders, labelled here as
found-by-audit. **4/4** recorded `sorry` findings sit in those statement
files; **0/4** sit in the `NavierStokes/` or `Euler/` proof trees. The
same run found **4/4** `#print axioms` commands on the headline
declarations, **0** `axiom` declarations, and **0** `native_decide`
tokens. Full tables, digests, and re-run commands are in
`AUDIT-REPORT.md`. Extraction only: none of these counts is a claim that
the formalization is correct or incorrect.

The fetched corpus is gitignored and regenerable. Re-fetch with
`bash scripts/fetch-corpus.sh`; the recorded tree digest is in
`fixtures/TREE-DIGEST.txt`.

## Layout

```
src/            lib + CLI (sha256, tree, json, lexer, scan, inventory, manifest)
tests/          unit, golden hazard fixtures, MAV2 shape, CLI contract,
                integration test over the fetched corpus (skip-if-absent)
fixtures/       fetch provenance (fetched/ corpus itself is gitignored)
scripts/        fetch-corpus.sh
AUDIT-REPORT.md audit of openai/NavierStokesAndEuler
RESULTS.md      asked-vs-measured
LICENSE-MIT     MIT text
LICENSE-APACHE  Apache-2.0 text
```

## Gates

```sh
cargo test --locked
cargo +1.70 test --locked
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## License

MIT OR Apache-2.0. See `LICENSE-MIT` and `LICENSE-APACHE`.
`publish = false` in the manifest; version 0.1.0 is published on crates.io.
Repository: https://github.com/SuperInstance/ns-lean-bridge
