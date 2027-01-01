# AUDIT-REPORT — openai/NavierStokesAndEuler

**Tool:** `ns-lean-bridge` 0.1.0 (this crate) · **Audit date:** 2026-12-30 (UTC)
**Target:** https://github.com/openai/NavierStokesAndEuler
**Pinned commit:** `f9e8bc5b38b6e212696e8a30e3e91517af887bbd` (default branch `main` at fetch time)

> **Program law:** inspectability, not authority. This report contains
> **extraction only — zero claims about the mathematical correctness** of the
> audited formalization (or of anything else). "sorry-free" here means
> "the lexical scan found no `sorry` token", not "the proof is sound".

**Evidence labels** (extends the PROGRAM-QWEN key):

- `[fetched-2026-12-30]` — read this session via `gh api` from the pinned commit; per-file digests in `fixtures/PROVENANCE.tsv`.
- `[measured-by-tool]` — produced by running `ns-lean-bridge` (this crate) over the fetched corpus; re-runnable commands at the bottom.
- `[repo-asserted]` — a claim the OpenAI repo itself makes (README / formalization.yaml); extracted and quoted, **not** endorsed or re-verified.
- `[verified-by-fetch]` — external URL read this session.

---

## 1. Fetch provenance `[fetched-2026-12-30]`

| item | value |
|---|---|
| method | `gh api`: repo metadata → `git/trees/<sha>?recursive=1` → **single tarball export at the pinned commit** (content fetch, NOT a git clone) |
| tree listing | 2673 entries, 2669 blobs, `truncated=false` |
| tarball | HTTP 200, 6,535,449 bytes, sha256 `8ac9b0b2db70385f1e466b6ad600476dcad62d687d78a38f24fd1e8662bd04a0` |
| declared .lean budget | 40 MiB; actual .lean content 33,721,830 bytes (32.16 MiB) — **within budget, complete inventory fetched** |
| per-file verification | every extracted file's git blob SHA-1 recomputed and compared against the tree-API listing: **2669/2669 OK, 0 mismatch, 0 missing** (`fixtures/PROVENANCE.tsv`) |
| HTTP log | every API call in `fixtures/fetch-log.tsv` (utc, endpoint, status, bytes, body sha256) |
| re-runnable | `bash scripts/fetch-corpus.sh` |

**Fetch tree digest (MAV2):**
`f4adece8be45c01d6579e4cf5cf38feeb6d067af3d58519a1a90f814db579828` (2669 files;
also in `fixtures/TREE-DIGEST.txt`; recompute: `cargo run --release -- tree-digest fixtures/fetched/<sha>` — the Rust tool and the fetch-time python pipeline independently produced this same digest).

## 2. Inventory summary `[measured-by-tool]`

| metric | value |
|---|---|
| files (all) | 2,669 |
| `.lean` files | 2,659 |
| total LOC (`.lean`) | 641,332 |
| `.lean` bytes | 33,721,830 |
| declarations (total) | 52,536 |
| — theorem | 38,512 |
| — def | 10,827 |
| — instance | 1,589 |
| — abbrev | 899 |
| — structure | 667 |
| — lemma | 28 |
| — inductive | 14 |
| uses edges (proof-graph-lite) | 376,371 |
| lexical-coverage diagnostics | 0 (every file lexed to completion — absence-of-findings claims are meaningful) |
| inventory digest | `7561b95175b64ab310812bb83c8a45b2ae5652c7ee801daceeb9263a2b5a20a7` |
| graph digest | `a84b4a22e0239a4c3a0b05b9064ad889d585a5bc613d03c938e6541128e254bb` |

Artifact layout: `audit-output/inventory.json` (schema `ns-lean-bridge/inventory/v1`),
`audit-output/graph.jsonl` (schema `ns-lean-bridge/graph/v1`),
`audit-output/manifest.mav` (MAV2, pins both artifacts + the corpus tree).

## 3. Hazard inventory `[measured-by-tool]`

**Findings: exactly 8, in exactly two kinds.**

| kind | count | where |
|---|---|---|
| `sorry` | 4 | `ComparatorChallenges/Euler.lean:88`, `:184`; `ComparatorChallenges/NavierStokes.lean:277`, `:284` |
| `print_axioms` | 4 | `Euler/Solution.lean:73` (`Euler.euler_breakdown_R3`), `:75` (`Euler.exists_compact_smooth_euler_singularity`); `NavierStokes/ComparatorSolution.lean:31` (`…breakdown_R3`), `:32` (`…breakdown_periodic`) |

All other hazard kinds: **zero** — `sorry_in_instance`, `sorry_ax`, `admit`,
`axiom` (declarations), `native_decide`, `implemented_by`, `extern`, `unsafe`,
`macro`, `elab`, `run_cmd`, `eval`, `exit` (`#exit`), `guard_msgs`, `simp_panic`,
`doc_comment_required`, `set_option`, `env_mutation`, `io_process`, `partial`,
`o_bang`.

**The sorry list, exactly as asked:** 4 occurrences, all `:= by sorry` in the
**ComparatorChallenges statement files** (the challenge-statement modules that
pose the claims for independent checking — their bodies are intentionally
placeholders). **Zero sorries in the `NavierStokes/` and `Euler/` proof
trees.** Grep cross-check: raw substring `sorry` appears 5× (the 4 above +
one inside a doc comment in `ComparatorChallenges/NavierStokes.lean:29`);
the lexer correctly excludes comment text.

**The `print_axioms` findings** are the repo's own `#print axioms` commands
run against the four headline declarations — the authors' own axiom-checking
steps, recorded here as lexical facts.

Grep ground-truth reconciliation (why naive greps over-count): `partial`
2,816 raw hits are `.partial` member calls (Mathlib API; lexed as
MemberAccess, never the `partial def` modifier); `initialize` 1,238 raw hits
are `initialized…` compounds and prose; `axiom` 11 raw hits are all in
docstrings; `extern` 341 are `external…` compounds; `elab` 8 are
`elaboration…`; `admit` 1 is `admitted` in prose. `native_decide`, `set_option`,
`unsafe`, `#exit`, `#eval`, `O!`, `run_cmd`, `macro`, `quote`, `implemented_by`:
0 raw hits. `[fetched-2026-12-30]` + `[measured-by-tool]`

## 4. THE HEADLINE — what the formalization claims to prove (extraction ONLY)

### 4.1 Repo self-description `[repo-asserted]` (README.md, fetched)

> "For every positive viscosity, we prove two results: **Whole space ℝ³:**
> There exist smooth initial data and forcing for which no global smooth
> solution with uniformly bounded kinetic energy exists. **Periodic torus
> ℝ³/ℤ³:** There exist smooth periodic initial data and forcing for which no
> global smooth solution exists." — and these are called alternatives
> **(C)** and **(D)** of the Clay problem description. Euler: "We construct
> smooth, compactly supported, divergence-free initial velocity on ℝ³ whose
> solution to the unforced incompressible Euler equations develops a
> singularity in finite time."

### 4.2 Repo-asserted main results (formalization.yaml, fetched) `[repo-asserted]`

| paper statement | declaration (repo-asserted FQN) | file | repo-asserted axioms |
|---|---|---|---|
| Theorem 1.1 (NS ℝ³) — alternative (C) | `NavierStokes.Comparator.navier_stokes_breakdown_R3` | `NavierStokes/ComparatorSolution.lean` | propext, Classical.choice, Quot.sound |
| Corollary 10.6 (NS periodic) — alternative (D) | `NavierStokes.Comparator.navier_stokes_breakdown_periodic` | `NavierStokes/ComparatorSolution.lean` | propext, Classical.choice, Quot.sound |
| Theorem 1.1 (Euler) | `Euler.euler_breakdown_R3` | `Euler/Solution.lean` | propext, Classical.choice, Quot.sound |
| Theorem 1.1 (Euler), alternate | `Euler.exists_compact_smooth_euler_singularity` | `Euler/Solution.lean` | propext, Classical.choice, Quot.sound |

formalization.yaml also asserts `sorry_count: 0`, `sorry_in_definitions: 0`,
review status `self-assessed`, and automation method `agent` / models
`GPT-6 Astra` / framework `Codex`. `[repo-asserted]` — quoted, not endorsed.

### 4.3 Independent extraction of the same declarations `[measured-by-tool]`

All four repo-asserted FQNs **were found by this tool's extractor** (in both
the statement files and the proof files):

| declaration (extracted) | site(s) |
|---|---|
| `NavierStokes.Comparator.navier_stokes_breakdown_R3` | `NavierStokes/ComparatorSolution.lean:16`, `NavierStokes/ComparatorR3Theorem.lean:38` (as `NavierStokes.ComparatorBridge.…`), `ComparatorChallenges/NavierStokes.lean:273` |
| `NavierStokes.Comparator.navier_stokes_breakdown_periodic` | `NavierStokes/ComparatorSolution.lean:23`, `NavierStokes/ComparatorTheorem.lean:47` (as `NavierStokes.ComparatorBridge.…`), `ComparatorChallenges/NavierStokes.lean:280` |
| `Euler.euler_breakdown_R3` | `Euler/Solution.lean:33`, `ComparatorChallenges/Euler.lean:85` |
| `Euler.exists_compact_smooth_euler_singularity` | `Euler/Solution.lean:43`, `Euler/EulerSingularity.lean:133` (as `EulerPacketInduction.…`), `ComparatorChallenges/Euler.lean:170` |

Name-pattern sweep (theorem/lemma/def/axiom names matching
`breakdown|blowup|singularity`, case-insensitive): **35 declarations**,
including `EulerPacketInduction.initialDatum_c1_breakdown`,
`NavierStokes.AxisPreservation.origin_blowup`,
`NavierStokes.AxisPreservation.physical_wave_diagonal_origin_blowup`,
`EulerPacketInduction.initialDatum_singularity`. Full list: query
`audit-output/inventory.json` (`declarations`). Extraction only — the tool
makes no claim that any of these theorems is true, proved, or meaningful.

### 4.4 Build instructions (verbatim pins) `[fetched-2026-12-30]`

- `lean-toolchain`: `leanprover/lean4:v4.34.0-rc2`
- `lakefile.toml`: requires `mathlib` (leanprover-community/mathlib4) rev
  `v4.34.0-rc2`; requires `Comparator` (leanprover/comparator) rev
  `v4.34.0-rc2`; libs: `NavierStokes`, `Euler` (leanOptions: `autoImplicit =
  false`, `warningAsError = true`), `ComparatorChallenges`; defaultTargets:
  `NavierStokes`, `Euler`, `ComparatorChallenges`.
- `lake-manifest.json` resolved revs: mathlib
  `85e3a25e006c35636f0e53b0e9296caca2685bc0`; Comparator
  `19e111e2141cf333c7daff0f64c5f24acc91dd2e`; lean4export
  `cacf989bd75f608700820f6afc595f32e7a99a4d` (inherited, inputRev `master`).
- README build steps: with elan installed — `lake exe cache get` then
  `lake build`; independent checking via Comparator per
  `ComparatorChallenges/README.md`.

## 5. Re-verify contract `[measured-by-tool]`

```sh
cd breakthroughs/rnd/ns-lean-bridge
SHA=$(cat fixtures/HEAD-SHA.txt)
# 1. re-fetch (independent evidence; same pin => same tree digest)
bash scripts/fetch-corpus.sh
cargo run --release -- tree-digest "fixtures/fetched/$SHA"
#    expect: f4adece8be45c01d6579e4cf5cf38feeb6d067af3d58519a1a90f814db579828

# 2. audit
cargo run --release -- audit "fixtures/fetched/$SHA" --commit "$SHA" \
  --out audit-output --manifest-root .
#    expect INVENTORY-DIGEST: 7561b95175b64ab310812bb83c8a45b2ae5652c7ee801daceeb9263a2b5a20a7

# 3. verify (byte-compare; exit 0 = PASS)
cargo run --release -- verify "fixtures/fetched/$SHA" --commit "$SHA" --out audit-output
#    observed 2026-12-30: VERIFY: PASS (bytes and digests agree)

# 4. spot-check pinned artifacts
cargo run --release -- digest audit-output/inventory.json
cargo run --release -- digest audit-output/graph.jsonl
```

Byte-stability note: `inventory.json` carries no timestamps; the commit
string is part of the digest; file lists and edges are sorted; the digest is
the SHA-256 of exactly the bytes on disk (trailing newline included).

## 6. Gates (run 2026-12-30, rustc 1.99.1) `[measured-by-tool]`

| gate | result |
|---|---|
| `cargo fmt --check` | clean |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo test` | 34 passed, 0 failed (lib 2, cli 3, golden hazards 14, MAV2 shape 3, unit 11, OpenAI-corpus integration 1 — the last skips when `fixtures/fetched/` is absent) |
| MSRV 1.70 | `rust-version = "1.70"` declared; code avoids post-1.70 features (no let-chains/let-else); gates executed on 1.99.1 only (no 1.70 toolchain on this machine — **attempted, not machine-verified**) |

## 7. Known limitations of this audit

1. Lexical triage, not elaboration: no Lean kernel, no macro expansion, no
   execution. A construct can hide behind a macro, a `quote`, or a notation
   and evade this scan (the scan flags the classic escape list precisely so
   such constructs are *visible*, not so their absence proves anything).
2. `sorry_in_instance` uses a token-order heuristic (most recent declaration
   head), not scope analysis.
3. Namespace/FQN resolution pops on every `end` (sections included).
4. Uses edges are name-match edges (FQN or bare), not elaborated references;
   `bare` matches are intentionally namespace-ambiguous (documented in the
   schema).
5. The audit covers the fetched tree at the pinned commit only; a different
   checkout yields a different digest (by design).
