# Attack fixture provenance

Source: root M4 audit 2027-01-01, `~/nslean-audit-scratch` (auditor work dir
for `~/ns-lean-bridge @ b2a7a08`; see
`~/fleet-handoff/reports/ns-lean-bridge-audit.md`).

Files here are **byte-exact copies** of the auditor's attack receipts
(no inline headers: several attacks depend on byte 0 / EOF / line-1
properties, e.g. the BOM and empty-file cases). The tests in
`tests/attacks.rs` pin the post-fix behaviour of each attack; the
before-behaviour is recorded in the audit's B-ledger and in the fix-round
report `~/fleet-handoff/reports/ns-lean-bridge-fix-round1.md`.

| file | receipt path | sha256 (original == copied) |
|---|---|---|
| a01_nested_comment.lean | ~/nslean-audit-scratch/attacks/a01_nested_comment.lean | ba9223d4de446b0c6f1c227102e11c94099a81060b4defe37914328d4a2bcc87 |
| a02_docstring.lean | ~/nslean-audit-scratch/attacks/a02_docstring.lean | 9624c010e1d0dd51237cbaa21ecfb45ed3bf21d672b9953477bbe2c724d6e068 |
| a03_string.lean | ~/nslean-audit-scratch/attacks/a03_string.lean | 99a8a48f64dcb18e156d7dbe41aee301ddda1bc4f69b56210b9fa793b9aa06b9 |
| a04_unterminated.lean | ~/nslean-audit-scratch/attacks/a04_unterminated.lean | a6f363d941137023646c92d874508e52f0d04758f38c03ae1263bc2cf6edd27e |
| a05_bom.lean | ~/nslean-audit-scratch/attacks/a05_bom.lean | 1e334764241bc31af15519ba9ec5b638d48e9b1d21fbc919b5b9d7010aaa7046 |
| a06_sorryax.lean | ~/nslean-audit-scratch/attacks/a06_sorryax.lean | f4ed8cebb60a1ce6086990a113edcea022d8189107ca03d2628e0a8384bb1905 |
| a07_attrs.lean | ~/nslean-audit-scratch/attacks/a07_attrs.lean | 33a690b33780942ddec5e707d5750ee9a6465e276ff4f317f7bc81518de03db1 |
| a08_partial.lean | ~/nslean-audit-scratch/attacks/a08_partial.lean | 544c9333b3e4e47bd84a83de27d04ee337beb122b8a66e10e492526300a80707 |
| a09_syntax.lean | ~/nslean-audit-scratch/attacks/a09_syntax.lean | 1ad5a2801ddb4f55c6e3a29054208abf261fa9cb95dd542985bf86ec54c9b65d |
| a10_section.lean | ~/nslean-audit-scratch/attacks/a10_section.lean | 10e95e244af6055e72b0331faa4c023e32efbf0362f8894c56e756f8fcc43235 |
| a11_reopen.lean | ~/nslean-audit-scratch/attacks/a11_reopen.lean | 7da824210408f551c1e3d7ee81e44a9de55359767ea06607e8af17cf3aee33e2 |
| a12_unicode.lean | ~/nslean-audit-scratch/attacks/a12_unicode.lean | 9258e4471628a8cca502835af7fc7c2cb0830a603d49bcc5f6dbd211db040875 |
| a13_uses.lean | ~/nslean-audit-scratch/attacks/a13_uses.lean | f54ddbf97e42982b49d10873c54120a1f67998207788bcc686102cf8911b5359 |
| a14_crlf.lean | ~/nslean-audit-scratch/attacks/a14_crlf.lean | 5b33c13717214c856ffa0c147c49c8a9359ac92fca2665d942ae75cf0bd3487e |
| a15_empty.lean | ~/nslean-audit-scratch/attacks/a15_empty.lean | e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 |
| a16_no_newline.lean | ~/nslean-audit-scratch/attacks/a16_no_newline.lean | df1704766b88532c777d42efa6735a9f037fa3e216832d051d9ef88aa95e0bd6 |
| a17_example_instance.lean | ~/nslean-audit-scratch/attacks/a17_example_instance.lean | a318633d37ef816106957069ed79ccc9a0c2792c44c612a43aadc3b45081ea29 |
| a18_fp_names.lean | ~/nslean-audit-scratch/attacks/a18_fp_names.lean | 4969b544c1f5ceb2de726fd8a102ff26dea71b85a170b7c2d3f6ede6971fb1ef |
| a19_setoption.lean | ~/nslean-audit-scratch/attacks/a19_setoption.lean | 0bdf9957aae536dc396a830f8bee36272d3ac2047f5d44388f72391652adbff1 |
| a20_str_cmd.lean | ~/nslean-audit-scratch/attacks/a20_str_cmd.lean | cd199e4e9bdef21fcc8b0796103977e01b6a875eb4ccf2448447106b44004eaa |
| a21_misc.lean | ~/nslean-audit-scratch/attacks/a21_misc.lean | 8526eb91f17049d30c0ef4fdb928876b9300a3a4da7bd4dc472a791fc8bff825 |
| a22_obang.lean | ~/nslean-audit-scratch/attacks/a22_obang.lean | b347d97ced29653d9ea01f85a9ad287bee437f6f5048260fe109259d04c67472 |
| a23_upper.LEAN | ~/nslean-audit-scratch/attacks/a23_upper.LEAN | 8cf0fef7fddc0a42becfec227c5b2a992072b7813f7d5ec9c77b5c75dddce999 |
| a24_sameline.lean | ~/nslean-audit-scratch/attacks/a24_sameline.lean | 6bc3a755af962b412c8358fb329f6ba9b1397201b67b830d460d7d0f519adbfe |
| u1_unicode_adjacent.lean | ~/nslean-audit-scratch/attacks2/u1_unicode_adjacent.lean | 5597ad3a95f3f727e33fae093af6ad0f0ad11d9b6b01b2c488a11a3a55487aec |

Auxiliary receipts referenced by `tests/walker.rs` (rebuilt from the audit
recipes, not copied, because symlinks are not portable through git):

- symlink escape (`~/nslean-audit-scratch/symtree/link.lean ->
  ../outside/hidden.lean`, target sha256
  a32e8c50a3f8b4f2f332bd87590360cca807aad9b10eea2f7ac8f71fdf663d03,
  content `theorem hidden : True := by sorry`)
- `.git` digest sensitivity (`~/nslean-audit-scratch/gt/`, digest pair
  935aa776… -> ccac1a29… when only `.git/index` changed)
- `.git/index` mutation is re-enacted in-test by writing bytes under a
  `.git/` directory inside a scratch tree.
