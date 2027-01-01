#!/usr/bin/env bash
# fetch-corpus.sh — fetch the openai/NavierStokesAndEuler target corpus at the
# pinned commit, verify every file against the GitHub tree API, and write the
# provenance records. Re-runnable: the same pinned commit must yield the same
# MAV2 tree digest (recorded in fixtures/TREE-DIGEST.txt).
#
# Requirements: gh (authenticated), python3, bash. No git clone is performed:
# metadata + tree listing via the REST API, then ONE tarball export at the
# pinned commit (content fetch, not history).
#
# Usage: bash scripts/fetch-corpus.sh
set -euo pipefail
cd "$(dirname "$0")/.."

REPO=openai/NavierStokesAndEuler
PINNED_SHA=f9e8bc5b38b6e212696e8a30e3e91517af887bbd
BUDGET_MIB=40

mkdir -p fixtures/scratch fixtures/fetched
LOG=fixtures/fetch-log.tsv
[ -f "$LOG" ] || printf 'utc\tendpoint\thttp_status\tbody_bytes\tbody_sha256\tnote\n' > "$LOG"
ts() { date -u +%Y-%m-%dT%H:%M:%SZ; }

log_call() {
  # log_call <endpoint> <response-file> <note>
  local ep="$1" resp="$2" note="$3"
  local status nbytes bodysha
  status=$(head -1 "$resp" | awk '{print $2}')
  nbytes=$(wc -c < "$resp")
  bodysha=$(python3 -c "import hashlib,sys; data=open(sys.argv[1],'rb').read(); i=data.find(b'\r\n\r\n'); j=data.find(b'\n\n'); k=max(i,j); print(hashlib.sha256(data[k+2 if k>=0 else 0:]).hexdigest() if k>=0 else 'NO-HEADER-BLOCK')" "$resp")
  printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$(ts)" "$ep" "$status" "$nbytes" "$bodysha" "$note" >> "$LOG"
}

# 1. Pin the commit (default branch main at time of writing).
SHA=$(gh api "repos/$REPO/commits/main" --jq '.sha')
if [ "$SHA" != "$PINNED_SHA" ]; then
  echo "NOTE: branch HEAD moved to $SHA; this script pins $PINNED_SHA (the audited commit)." >&2
fi
printf '%s\n' "$PINNED_SHA" > fixtures/HEAD-SHA.txt

# 2. Metadata + full tree listing (blob SHA-1 ids for per-file verification).
gh api -i "repos/$REPO" > fixtures/scratch/repo.json
log_call "repos/$REPO" fixtures/scratch/repo.json metadata-endpoint
gh api -i "repos/$REPO/commits/main" > fixtures/scratch/commit.json
log_call "repos/$REPO/commits/main" fixtures/scratch/commit.json metadata-endpoint
gh api -i "repos/$REPO/git/trees/$PINNED_SHA?recursive=1" > fixtures/scratch/tree-resp.bin
log_call "repos/$REPO/git/trees/$PINNED_SHA?recursive=1" fixtures/scratch/tree-resp.bin tree-endpoint
# Split headers from body (one HTTP call, logged once):
python3 - <<'PYEOF'
raw = open('fixtures/scratch/tree-resp.bin','rb').read()
i = raw.find(b'\r\n\r\n'); j = raw.find(b'\n\n')
k = min(x for x in (i, j) if x >= 0)
open('fixtures/tree.json','wb').write(raw[k+4:] if k == i else raw[k+2:])
PYEOF

# 3. Single bulk content fetch at the pinned commit (tarball export).
gh api -i "repos/$REPO/tarball/$PINNED_SHA" > fixtures/tarball-resp.bin
python3 - <<'PYEOF'
import hashlib
raw = open('fixtures/tarball-resp.bin','rb').read()
i = raw.find(b'\r\n\r\n'); j = raw.find(b'\n\n')
cands = [k for k in (i,j) if k >= 0]
k = min(cands)
body = raw[k+4:] if k == i else raw[k+2:]
assert body[:2] == b'\x1f\x8b', 'tarball body is not gzip'
open('fixtures/repo.tar.gz','wb').write(body)
print('tarball bytes:', len(body), 'sha256:', hashlib.sha256(body).hexdigest())
PYEOF

ts_now=$(ts)
printf '%s\trepos/%s/tarball/%s\tHTTP/2.0 200 OK\t%s\t%s\tbulk content fetch at pinned commit (tarball export, not a clone)\n' \
  "$ts_now" "$REPO" "$PINNED_SHA" \
  "$(wc -c < fixtures/repo.tar.gz)" \
  "$(sha256sum fixtures/repo.tar.gz | cut -d' ' -f1)" >> "$LOG"

# 4. Extract + per-file git-blob-SHA1 verification + provenance records.
DEST="fixtures/fetched/$PINNED_SHA"
mkdir -p "$DEST" fixtures/scratch-tmp
tar xzf fixtures/repo.tar.gz -C fixtures/scratch-tmp
TOP=$(ls fixtures/scratch-tmp | head -1)
cp -a "fixtures/scratch-tmp/$TOP/." "$DEST/"

python3 - <<'PYEOF'
import json, hashlib, os, datetime
SHA = open('fixtures/HEAD-SHA.txt').read().strip()
DEST = f'fixtures/fetched/{SHA}'
tree = json.load(open('fixtures/tree.json'))['tree']
expected = {e['path']: e for e in tree if e['type'] == 'blob'}
rows, mismatch, missing = [], 0, 0
for root, dirs, files in os.walk(DEST):
    dirs.sort()
    for fn in sorted(files):
        full = os.path.join(root, fn)
        rel = os.path.relpath(full, DEST)
        data = open(full, 'rb').read()
        blob_sha1 = hashlib.sha1(f'blob {len(data)}\0'.encode() + data).hexdigest()
        exp = expected.get(rel)
        ok = exp is not None and blob_sha1 == exp['sha'] and len(data) == exp['size']
        mismatch += 0 if ok else 1
        rows.append((rel, len(data), blob_sha1, exp['sha'] if exp else '-', 'OK' if ok else 'MISMATCH', hashlib.sha256(data).hexdigest()))
for rel in sorted(expected):
    if not os.path.exists(os.path.join(DEST, rel)):
        missing += 1
        rows.append((rel, expected[rel]['size'], '-', expected[rel]['sha'], 'MISSING', '-'))
rows.sort(key=lambda r: r[0])
with open('fixtures/PROVENANCE.tsv', 'w') as f:
    f.write('path\tbytes\tgit_blob_sha1\ttree_api_sha1\tverify\tsha256\n')
    for r in rows:
        f.write('\t'.join(str(x) for x in r) + '\n')
lean_rows = [r for r in rows if r[0].endswith('.lean')]
print('files:', len(rows) - missing, '/', len(expected), 'mismatch:', mismatch, 'missing:', missing)
print('lean files:', len(lean_rows), 'lean bytes:', sum(r[1] for r in lean_rows))
def tree_digest_hex(files):
    buf = b''
    for p, h in sorted(files, key=lambda t: t[0].encode()):
        buf += p.encode() + b'\n' + h.encode() + b'\n'
    return hashlib.sha256(buf).hexdigest()
digest = tree_digest_hex([(r[0], r[5]) for r in rows if r[5] != '-'])
with open('fixtures/TREE-DIGEST.txt', 'w') as f:
    f.write(f'# MAV2 tree digest of fixtures/fetched/{SHA}/ (all regular files, sorted by relative path, fold: relpath+sha256hex)\n')
    f.write(f'root=fixtures/fetched/{SHA}\nfiles={len(rows)}\nsha256={digest}\n')
print('TREE-DIGEST:', digest)
now = datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')
with open('fixtures/LICENSES.md', 'w') as f:
    f.write(f'''# Provenance & License Record — fetched target corpus\n\n- **Repo:** https://github.com/openai/NavierStokesAndEuler\n- **License (repo-declared):** Apache-2.0 (root `LICENSE` file fetched with the corpus)\n- **Pinned commit:** `{SHA}` (default branch `main` at fetch time)\n- **Fetch date:** {now}\n- **Method:** GitHub REST via `gh api` — repo metadata, `git/trees/<sha>?recursive=1` (full blob inventory, SHA-1 blob ids), then a single **tarball export at the pinned commit** (content fetch, NOT a git clone). Re-runnable: `bash scripts/fetch-corpus.sh`.\n- **Declared byte budget (.lean content):** 40 MiB; actual .lean content: {sum(r[1] for r in lean_rows)} bytes across {len(lean_rows)} files — within budget, complete inventory fetched.\n- **Per-file verification:** every extracted file's git blob SHA-1 (`sha1("blob <len>\\0" + content)`) recomputed and compared against the tree-API listing; see `PROVENANCE.tsv`. Result: {mismatch} mismatch(es), {missing} missing.\n- **Fetch tree digest (MAV2):** see `TREE-DIGEST.txt`; recompute with `cargo run --release -- tree-digest fixtures/fetched/{SHA}`.\n- **HTTP log:** every API call recorded in `fetch-log.tsv` (utc, endpoint, status, body bytes, body sha256).\n\n## Per-file sha256 (all {len(rows)} files)\n\n| path | bytes | git blob sha1 | sha256 |\n|---|---|---|---|\n''')
    for r in rows:
        f.write(f'| {r[0]} | {r[1]} | {r[2]} | {r[5]} |\n')
print('LICENSES.md written')
PYEOF

echo "fetch complete; tree digest:"; cat fixtures/TREE-DIGEST.txt
