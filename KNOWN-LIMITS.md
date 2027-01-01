# Known limits and bypass ledger

This crate is a **lexical triage instrument**, not a trust kernel. It does
not run Lean, elaborate, or macro-expand; a clean inventory is evidence for
re-checking, never a soundness certificate. `inventory.json` carries this
scope in its `scope` object for anyone who receives the artifact without
this file.

Every row below is tied to the root M4 adversarial audit (2027-01-01,
`~/fleet-handoff/reports/ns-lean-bridge-audit.md`) and to a committed
regression fixture in `tests/fixtures/attacks/` (byte-exact attack
receipts, provenance in `tests/fixtures/attacks/PROVENANCE.md`) or
`tests/fixtures/kinds/` (per-hazard-kind fires/clean pair, every
HAZARD_KINDS entry covered).

## M4-ledger disposition (b2a7a08 -> fix/audit-round-1)

| attack | before | after | receipt test |
|---|---|---|---|
| a05 BOM before `axiom` | BYPASSED: no finding, decl lost | caught: `axiom`@1 + decl + `bom_stripped` diagnostic | `tests/attacks.rs::a05_bom_axiom_now_fires` |
| u1/a17 hazard token glued to non-ASCII (`sorry⟩`, `sorry→`, `admit⟩`, `⟨by sorry⟩`) | BYPASSED: 1 of 5 fired | caught: ASCII-run keyword matching fires every one; `sorry⟩` inside an instance yields `sorry_in_instance` | `u1_unicode_adjacent_all_fire`, `a17_instance_sorry_now_fires` |
| a09 `declare_syntax_cat`/`syntax`/`macro_rules`/`notation`/`elab_rules` | BYPASSED: clean read | caught: 5 findings (extension kinds) | `a09_meta_surfaces_fire` |
| symtree `.lean` symlink outside root | BYPASSED: external file walked + its sorry reported | never followed; `symlinks_skipped` records path+target; dir-symlink loops impossible | `tests/walker.rs::symlinks_are_never_followed_and_are_recorded` |
| a07 `@[csimp]` | not in taxonomy | caught: `csimp` kind | `a07_csimp_fires` |
| a08 `partial fixpoint` / `partial_fixpoint` | BYPASSED: invisible | caught: 3 `partial` findings with forms in detail | `a08_partial_fixpoint_forms` |
| gt/ `.git` churn moved the digest (935aa776->ccac1a29) | contract hole | fixed: `.git` entries excluded from walk + `tree-digest`; byte-stability = tracked source only | `tests/walker.rs::git_metadata_never_changes_any_digest` |
| verify with no stored artifact | exit 0 (fail-open) | exit 3 `MISSING-ARTIFACT` | `tests/walker.rs::verify_missing_artifact_exits_nonzero` |
| a18 `theorem sorry` / `def admit` | false positives | fixed: a declaration's own name token is not a hazard use | `a18_decl_names_are_not_hazards` |
| a10 `section ... end` popped the namespace | FQN drift (t2 lost A.) | fixed: namespace/section frames; `end X` pops to namespace X | `a10_section_keeps_namespace` |
| a12 `«weird name»` truncated at the space | name `«weird` | fixed: guillemet escape scans one token to `»`; unterminated `«` is a coverage diagnostic | `a12_unicode_and_guillemet_names`, `tests/unit.rs::lexer_guillemet_*` |
| a22 doc_comment_required fired on the `add_decl_doc` command | mislabeled | semantics pinned honestly: the kind fires on `add_decl_doc` (detail `add_decl_doc`). It is NOT a missing-doc-comment check — implementing one would fire on every undocumented declaration, contradicting the golden `clean.lean` fixture. Heritage name kept for taxonomy alignment. | `a21_misc_fires_with_details` |
| a13 uses-graph: `mkS.val` no edge; `have x`/`let x` spurious edges; `sorry` labeled `match=fqn` | partially bypassed | fixed: dot-notation HEAD segment emits a `bare` edge; names bound by `have/let/fun/obtain/intro/assume` inside a declaration's span are shadowed locals, never uses; match tiers are: `fqn` only for QUALIFIED refs matching a known FQN, everything else `bare` | `a13_uses_edges_fixed`, `attacks_all_tree_after_ledger` |
| a23 `UPPER.LEAN` | recorded, not scanned | unchanged, SCOPE RULE: `.lean` matching is case-sensitive; the file is still inventoried+digested | `attacks_all_tree_after_ledger` |
| non-UTF-8 `.lean` | whole audit aborts (exit 1) | unchanged, FAIL-CLOSED by design: a loud whole-audit error, never a silent skip. Per-file tolerance deferred (§D.5 remainder). | audit receipt `nonutf8/` |

## Permanent limits of lexical triage (never fixable in a lexer)

1. **Elaboration is invisible.** A `notation`/`macro_rules` definition can
   hide arbitrary kernel power behind innocent-looking surface syntax. The
   scanner now FLAGS these surfaces (kinds `syntax`, `notation`,
   `macro_rules`, `elab_rules`, `declare_syntax_cat`, `macro`, `elab`,
   `csimp`, `implemented_by`, `extern`, `native_decide`) but cannot follow
   what they expand to. Treat any hit as "read this file by hand".
2. **`sorryAx`-equivalents by other names.** Anything that produces
   `sorryAx` at the kernel level through metaprogramming is invisible
   lexically.
3. **Unicode lookalikes INSIDE the keyword** (`sοrry` with a Greek
   omicron) are not Lean's `sorry` tactic and correctly do not fire; a
   macro could alias such a name to real `sorry` — see limit 1.
4. **FQN resolution is a token-order heuristic.** Declarations attach to
   the enclosing namespace stack at head-token time; mutual/parameterized
   namespaces beyond `namespace X ... end [X]` idioms are not modeled.
5. **`sorry_in_instance`** attributes to the most recent declaration head
   in token order (a stray `sorry` after an `instance` header but outside
   its body still attributes to it).
6. **Bare-name uses edges are namespace-ambiguous by design** (lite
   graph). A declaration literally NAMED `sorry` elsewhere still makes
   tactic-`sorry` references emit a `bare` edge to it (now correctly
   labeled; exclusion would require scope tracking).
7. **Binder exclusion is immediate-token only**: `have x`/`let x` bind x,
   but binders inside anonymous-constructor patterns (`obtain ⟨a, b⟩`) and
   parameter lists (`def f (x : T)`) are NOT excluded — cross-file
   declarations named like those binders can still produce spurious edges.
8. **The uses span runs to the next declaration head**, so trailing
   comments/whitespace after the last declaration belong to it.

## Digest-compatibility notice

The M4 fix round changed what the scanner emits (new hazard kinds, `scope`
object, `symlinks_skipped`, `.git` exclusion, demotion of single-segment
`fqn` edge labels). Inventory digests produced by `b2a7a08` and earlier DO
NOT reproduce on this tree — expected, pinned by
`taxonomy_is_fully_pinned_and_fixture_covered`. The corpus fixed seeds in
`tests/integration_openai.rs` (2,669 files / 376,371 edges / hazard counts)
predate the taxonomy expansion and must be RE-DERIVED by the author-agent
with the corpus present: Mathlib-heavy corpora will now legitimately
report `notation`/`macro_rules`/`syntax` hits that previously read as zero.
The test still silently skips when the corpus is absent (audit §D.7
remainder).

## Publishing posture

`publish = false` (restored 2027-01-01; the b2a7a08 commit carried the
cargo-normalized `publish = true` while README/RESULTS claimed false —
audit finding A9/§E.4). The gate is root/Casey's to open, and this
ledger + the bypass-ledger table above should ship with any release.
