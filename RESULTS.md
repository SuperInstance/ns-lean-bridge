# RESULTS — ns-lean-bridge Phase-0 spike: asked vs measured

**Date:** 2026-12-30 spike; publish-prep re-measure 2026-12-31 ·
**Scope:** `breakthroughs/rnd/ns-lean-bridge/` only ·
`publish = false` at that session (root flipped at publish). Subsequently published on crates.io (max 0.1.0 at this prose correction).

Evidence labels: `[measured]` from a command run in this crate;
`[repo-asserted]` quoted from the audited repository, not endorsed.

## Asked vs measured

| # | asked | measured |
|---|---|---|
| 1 | Rust crate, zero third-party deps, `forbid(unsafe_code)`, MSRV 1.70 | **Done.** `Cargo.toml`: no `[dependencies]`, no `[dev-dependencies]`, `publish = false` at the 2026-12-31 measurement, `rust-version = "1.70"`, `repository = "https://github.com/SuperInstance/ns-lean-bridge"`. Lib has `#![forbid(unsafe_code)]` + `#![warn(missing_docs)]`. MSRV machine-verified 2026-12-31: `cargo +1.70 test --locked` **34/34** suite tests + **1/1** doctest passed, 0 failed, 0 ignored. Lockfile version 3 was accepted by Cargo 1.70; `Cargo.lock` was not moved aside. `[measured]` |
| 2 | lean file walker + inventory schema + uses-graph + JSON + MAV2 output | **Done.** Walker sorts by relative path; inventory schema `ns-lean-bridge/inventory/v1`; 12 declaration kinds incl. namespace-resolved FQNs; hazard taxonomy aligned by name with lean-trust-scan 0.1.6's `HazardKind::ALL` (21/21 kinds) + 2 additions (`exit`, `o_bang`); proof-graph-lite 376,371 deduped edges; MAV2 manifest pins inventory+graph+corpus tree |
| 3 | synthetic per-hazard tests, golden fixtures, fixed seeds | **Done.** 12/12 golden fixtures (`tests/fixtures/hazards/`); suite split: lib 2, CLI 3, golden hazards 14, MAV2 shape 3, unit 11, OpenAI-corpus integration 1. Sum 34/34 before the publish-prep doctest. |
| 4 | integration test over FETCHED OpenAI files, skip-if-absent | **Done.** `tests/integration_openai.rs` ran on the copied corpus at `fixtures/fetched/f9e8bc5b38b6e212696e8a30e3e91517af887bbd` (stable 25.61 s; MSRV 29.96 s on the final re-measure). Fixed-seed assertions held: file counts, declaration counts, hazard counts, headline decls, tree-digest cross-check. The test still skips when the corpus is absent. |
| 5 | RUN the real audit (file count, LOC, axioms, sorries, native_decide, build instructions, headline extraction; zero correctness claims) | **Done — see AUDIT-REPORT.md.** 2,669/2,669 files inventoried (2,659/2,669 `.lean`), 641,332 LOC, 52,536 declarations. **Sorries found by audit: 4/4**, all `:= by sorry` in ComparatorChallenges statement files (intentional challenge placeholders). Proof trees under `NavierStokes/` and `Euler/`: 0 recorded `sorry` findings. Axiom declarations: 0. `native_decide`: 0. Build pins quoted verbatim (lean v4.34.0-rc2, mathlib rev v4.34.0-rc2 → resolved 85e3a25e…). Headline: 4/4 repo-asserted breakdown/singularity declarations extracted + 35 name-pattern matches. Extraction only, zero correctness claims. |
| 6 | AUDIT-REPORT.md (evidence labels, re-runnable commands) + RESULTS.md | **Done.** Both in crate root. |
| 7 | gates: cargo test / clippy -D warnings / fmt; fetch tree digest recorded | **Done, re-measured 2026-12-31.** See *Publish-prep gates* below. Fetch tree digest `f4adece8be45c01d6579e4cf5cf38feeb6d067af3d58519a1a90f814db579828` recorded in `fixtures/TREE-DIGEST.txt`, AUDIT-REPORT §1, and `audit-output/manifest.mav`. |
| 8 | fetch via gh api (contents + trees recursive; no bulk clone if size unknown; declared byte budget; record every HTTP outcome) | **Done (2026-12-30).** Listed tree first (2,673 entries), declared 40 MiB `.lean` budget (corpus = 32.16 MiB → complete fetch), fetched via metadata + tree API + **single tarball export at the pinned commit** (not a clone); 4/4 HTTP calls logged in `fixtures/fetch-log.tsv` (4/4 status 200); per-file git blob SHA-1 verification **2669/2669 OK**. |

## Publish-prep gates `[measured]` 2026-12-31

Worktree: `/home/proart/tmp/wt-grok3-nslean` on `grok/grok3-nslean-20261231`.
Corpus present, so the OpenAI integration test executed rather than skipped.

| gate | result |
|---|---|
| `cargo test --locked` (rustc 1.99.1) | **34/34** suite tests passed, 0 failed, 0 ignored; **1/1** compiling doctest passed |
| `cargo +1.70 test --locked` (rustc 1.70.0) | **34/34** suite tests passed, 0 failed, 0 ignored; **1/1** compiling doctest passed; lockfile accepted, not regenerated (`Cargo.lock` sha256 `d4f0981bdacee2c3a45bb5f533eaf4116b45a3c1bcd8ed8263fbcf2a754ba187`) |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo fmt --check` | clean |
| LICENSE-MIT + LICENSE-APACHE | copied from `breakthroughs/rnd/bitplane-ternary/` |
| `publish` | remains `false` |
| `cargo package --allow-dirty --no-verify` | 43/43 packaged files, 1.7 MiB unpacked, 579.0 KiB compressed. No packaged file exceeds 1 MiB. Scratch, `target/`, fetched corpus, tarball intermediates, and `audit-output/` stayed out of the crate. |

The four intentional `sorry` placeholders remain labelled as found-by-audit
in README, this file, AUDIT-REPORT §3, and `tests/integration_openai.rs`.
They are not hidden and the kill was not re-tuned.

## Deviations & discrepancies (honest log)

1. **Lane number:** the briefing says "lane 8"; PROGRAM-QWEN.md and
   NAME-CHECKS.tsv assign `ns-lean-bridge` to **lane 5** (lane 8 is
   `ns-metal`). Followed the program doc.
2. **Sorries "ideally zero":** measured **4/4** `sorry` findings, reported
   exactly (locations in AUDIT-REPORT §3). They are intentional challenge
   placeholders in the ComparatorChallenges statement modules, not in proof
   files. The repo's own `formalization.yaml` asserts `sorry_count: 0`
   `[repo-asserted]` — that assertion counts differently than this lexical
   scan (it plausibly excludes the statement files); the discrepancy is
   reported, not adjudicated.
3. **`O!` occurrences:** 0 in the corpus (grep-verified); the detector exists
   and is fixture-tested, the corpus simply has none.
4. **Heritage crate versions:** local clones were older (lean-trust-scan
   0.1.3/0.1.4, claim-surface 0.1.4, manifest-audit-verifier 0.1.0); the
   exact 0.1.6/0.1.6/0.1.1 tarballs were fetched from crates.io (HTTP 200)
   into gitignored `.heritage-refs/` for API reference. ns-lean-bridge does
   **not** depend on them (zero deps, independent implementation).
5. **Sibling-lane firewall respected:** no sibling-lane analysis outputs read;
   the repo was fetched independently via `gh api` this session.
6. **Fetch method nuance:** "fetch .lean files up to a declared byte budget"
   was satisfied via one tarball export at the pinned commit after the tree
   listing established the size (33.7 MB > any small budget) — documented in
   `fixtures/LICENSES.md`; per-file integrity comes from git blob SHA-1
   verification against the tree API, not per-file `contents` calls.
7. **Bugs the re-verify contract caught during development** (both fixed and
   pinned by tests): (a) verify digested JSON without the trailing newline
   that audit wrote; (b) `--out` inside the audit root made later runs
   inventory the artifacts themselves (now warned; tests use sibling dirs).
   Also fixed pre-gate: whitespace lexing, raw-string terminator logic,
   `#print axioms` detection, `IO.Process.spawn` prefix matching, `.partial`
   member-call false positives.
8. **MAV2 tree digest cross-validated three ways:** python fetch pipeline ==
   Rust `tree-digest` CLI == Rust integration test; and this crate's tree.rs
   reproduces manifest-audit-verifier 0.1.1's demo fixture digest exactly
   (unit test).
9. **MSRV note from the 2026-12-30 spike:** that run declared 1.70 but
   executed gates on rustc 1.99.1 only. The 2026-12-31 publish-prep pass
   machine-verified 1.70.0 at 34/34.

## Headline inventory (fetched repo)

| metric | value |
|---|---|
| commit | `f9e8bc5b38b6e212696e8a30e3e91517af887bbd` |
| files | 2,669/2,669 inventoried (2,659 `.lean`) |
| LOC | 641,332 |
| declarations | 52,536 (theorem 38,512 · def 10,827 · instance 1,589 · abbrev 899 · structure 667 · lemma 28 · inductive 14) |
| sorries found by audit | **4/4** (ComparatorChallenges statement files only) |
| axiom declarations | 0 |
| native_decide | 0 |
| print_axioms commands | 4/4 (repo's own checks on the 4 headline theorems) |
| uses edges | 376,371 |
| inventory digest | `7561b95175b64ab310812bb83c8a45b2ae5652c7ee801daceeb9263a2b5a20a7` |
| tree digest (MAV2) | `f4adece8be45c01d6579e4cf5cf38feeb6d067af3d58519a1a90f814db579828` |
| headline decls | `NavierStokes.Comparator.navier_stokes_breakdown_R3` (C), `…breakdown_periodic` (D), `Euler.euler_breakdown_R3`, `Euler.exists_compact_smooth_euler_singularity` — 4/4 extracted; correctness NOT claimed |
| toolchain / mathlib pin | `leanprover/lean4:v4.34.0-rc2` / rev `v4.34.0-rc2` (resolved `85e3a25e006c35636f0e53b0e9296caca2685bc0`) |

## Blockers / remaining risks

- Lexical-triage limits remain (AUDIT-REPORT §7): macros/quotes can hide
  constructs; FQN resolution and `sorry_in_instance` are heuristics;
  bare-name edges are namespace-ambiguous by design.
- The fetched corpus (~33.7 MB) is gitignored by design; re-fetch with
  `bash scripts/fetch-corpus.sh` (must yield tree digest `f4adece8…`).
- `publish = false`. Root gates and publishes. This crate was not uploaded
  to crates.io at that session. It was subsequently published on crates.io (max 0.1.0 at this prose correction).
