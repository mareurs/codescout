---
kind: entry
status: current
title: 'Read a leased gate slot against the live set of the gate: stale variants, incremental, pins'
blind_spot: The live set comes from one commit and one set of six build commands; a lane the gate gains later is missing from it and its files read as stale. The incremental split rests on the lease evicting the workspace units, so every unit compiles again; with no eviction everything reads as stale. A non-test binary is recognised by inode, which holds only while its hard link in target/debug is the one the run wrote. The live set of one path mode does not fit a slot of the other mode.
created: 2026-11-23
entry_kind: recipe
log:
- '2026-11-23 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
needs: one free disk slot, unprivileged user namespaces for the constant-path mode (none for the plain mode), a new worktree name on each run, about 5 to 10 minutes of builds and about 1 minute of analysis
question: How much of a leased gate slot is outside what the gate builds now, and what is it made of (stale variants, incremental directories, pins)?
run: E=$PWD bash e7.sh  (three blocks saved in one directory; from the main checkout; in the background; SLOT=2 by default)
source: docs/trackers/ledgers/adr/2026-11-23-the-gate-builds-at-one-constant-path-in-nested-namespaces-so.md
status_since: 2026-11-23
verified_at: '2026-11-23, ripper: ran as filed for slot 2; slot 1 ran with the wrapper path deleted from the driver; the generic E and REPO lines were not run again'
---

How much of a leased build tree (`~/.cache/codescout-gate/slot-N`) is outside what the gate needs now, and what is it made of? One run builds a worktree at `HEAD` in a leased slot with the six build commands of the gate, keeps their `--message-format=json` output, and then reads the slot against it.

The method, and why it is this one: the live set is the set of metadata hashes in the `compiler-artifact` and `build-script-executed` messages. A file of `deps/`, and a directory of `build/` and `.fingerprint/`, is live when its name carries a hash of that set. A non-test binary has no hash in those messages (its `executable` is `target/debug/codescout`), so its copy in `deps/` is recognised by its inode. A directory of `incremental/` has no hash: it is live when rustc touched it after the start of the run, which holds because the lease evicts the workspace units of a new lessee and so every one of them compiles again. Sizes are allocated bytes, a hard link counted once. The access time does not do this job: with `relatime` it does not say whether a file was read.

Save the three blocks below into one directory `E` (`e7.sh`, `e7-inner.sh`, `e7_analyze.py`), then run `E=$PWD bash e7.sh` from the main checkout, with `run_in_background=true`. `SLOT=2` is the default; the worktree name must be new on each run, or the lease does not evict and nothing compiles again. For a slot in plain mode, delete the path `"$REPO/scripts/in-canon-ns.sh"` from the line with `with-slot.sh`.

```bash
#!/usr/bin/env bash
# E7: the stale share of a leased slot. One worktree at HEAD, slot 2, through the wrapper.
set -u
E=${E:-$PWD}   # the directory that holds e7-inner.sh and e7_analyze.py
REPO=$(git rev-parse --show-toplevel)   # the main checkout
export E7_OUT=$E/e7; rm -rf "$E7_OUT"; mkdir -p "$E7_OUT"; export E7_PY=$E/e7_analyze.py
SLOT=${SLOT:-2}
for i in $(seq 1 150); do flock -n ~/.cache/codescout-gate/slot-$SLOT.lock true && break; sleep 2; done
git -C "$REPO" worktree add --detach "$REPO/.worktrees/m-e7b" HEAD >/dev/null 2>&1 || { echo "worktree failed"; exit 2; }
echo "commit $(git -C "$REPO/.worktrees/m-e7b" rev-parse --short HEAD), start $(date +%H:%M:%S), load $(cut -d' ' -f1-3 /proc/loadavg)"
( cd "$REPO/.worktrees/m-e7b" && scripts/with-slot.sh --slot "$SLOT" "$REPO/scripts/in-canon-ns.sh" "$E/e7-inner.sh" ) 2>&1 | tail -80
git -C "$REPO" worktree remove --force "$REPO/.worktrees/m-e7b"
echo "end $(date +%H:%M:%S)"; echo DONE
```

```bash
#!/usr/bin/env bash
# E7 inner script: runs inside the wrapper (cwd = the constant checkout path, CARGO_TARGET_DIR preset).
# The gate's four build commands and the two doctest builds, with --message-format=json; then the analysis.
set -u
OUT=$E7_OUT
echo "target: $CARGO_TARGET_DIR  before: $(du -sh "$CARGO_TARGET_DIR" 2>/dev/null | cut -f1)"
t0=$(date +%s); export E7_START=$t0
cargo clippy --workspace --all-targets --features local-embed --message-format=json -- -D warnings >"$OUT/j1.json" 2>"$OUT/j1.err"; echo "clippy local-embed rc=$? $(( $(date +%s) - t0 )) s"
cargo clippy --workspace --all-targets --no-default-features --message-format=json -- -D warnings >"$OUT/j2.json" 2>"$OUT/j2.err"; echo "clippy lean rc=$?"
cargo test --workspace --no-run --no-default-features --message-format=json >"$OUT/j3.json" 2>"$OUT/j3.err"; echo "test lean rc=$?"
cargo test --workspace --no-run --message-format=json >"$OUT/j4.json" 2>"$OUT/j4.err"; echo "test default rc=$?"
cargo test --workspace --doc --no-default-features --message-format=json >"$OUT/j5.json" 2>"$OUT/j5.err"; echo "doc lean rc=$?"
cargo test --workspace --doc --message-format=json >"$OUT/j6.json" 2>"$OUT/j6.err"; echo "doc default rc=$?"
echo "build commands took $(( $(date +%s) - t0 )) s"
python3 -I "$E7_PY" "$CARGO_TARGET_DIR" "$OUT"/j?.json | tee "$OUT/analysis.txt"
```

```python
#!/usr/bin/env python3
"""E7: how much of a leased build tree is outside the live set of the current gate?

usage: e7_analyze.py <target dir> <json file> [<json file> ...]

The json files are the stdout of the gate's build commands run with --message-format=json.
The live set is every 16-hex metadata hash that appears in a `compiler-artifact` file name or
executable, or in the out_dir of a `build-script-executed` message. A file under deps/, a
directory under build/ and a directory under .fingerprint/ is LIVE when its name carries a hash
of that set, and STALE when it carries another hash. incremental/ has no such hash: it is reported
by crate, as dirs and bytes, and is not split into live and stale.
Sizes are allocated bytes (st_blocks * 512); a hard link is counted once.
"""
import json, os, re, sys, collections

HASH = re.compile(r'-([0-9a-f]{16})(?![0-9a-f])')


def tokens(s):
    return set(HASH.findall(s))


def last_hash(name):
    t = HASH.findall(name)
    return t[-1] if t else None


LIVE_INODES = set()


def live_from(paths):
    live = set()
    n_art = n_bs = 0
    for p in paths:
        with open(p, errors='replace') as f:
            for line in f:
                if not line.startswith('{'):
                    continue
                try:
                    m = json.loads(line)
                except ValueError:
                    continue
                r = m.get('reason')
                if r == 'compiler-artifact':
                    n_art += 1
                    for x in m.get('filenames') or []:
                        live |= tokens(x)
                    if m.get('executable'):
                        live |= tokens(m['executable'])
                        try:
                            st = os.stat(m['executable'])
                            LIVE_INODES.add((st.st_dev, st.st_ino))
                        except OSError:
                            pass
                elif r == 'build-script-executed':
                    n_bs += 1
                    live |= tokens(m.get('out_dir') or '')
    return live, n_art, n_bs


seen = set()


def size_of(path, st):
    key = (st.st_dev, st.st_ino)
    if key in seen:
        return 0
    seen.add(key)
    return st.st_blocks * 512


def tree_bytes(path):
    tot = 0
    for root, dirs, files in os.walk(path, followlinks=False):
        for fn in files:
            fp = os.path.join(root, fn)
            try:
                st = os.lstat(fp)
            except OSError:
                continue
            tot += size_of(fp, st)
    return tot


def human(n):
    return '%.2f GB' % (n / 1e9)


def main():
    target = sys.argv[1]
    live, n_art, n_bs = live_from(sys.argv[2:])
    print('live hashes: %d (from %d compiler-artifact and %d build-script-executed messages)' % (len(live), n_art, n_bs))
    total = collections.Counter()   # (area, state) -> bytes
    crate_stale = collections.Counter()
    crate_hashes = collections.defaultdict(set)
    crate_live_hashes = collections.defaultdict(set)
    files_n = collections.Counter()
    profiles = [d for d in sorted(os.listdir(target)) if os.path.isdir(os.path.join(target, d))]
    for prof in profiles:
        pd = os.path.join(target, prof)
        for area in sorted(os.listdir(pd)):
            ap = os.path.join(pd, area)
            if not os.path.isdir(ap) or os.path.islink(ap):
                for fn in ([area] if os.path.isfile(ap) else []):
                    st = os.lstat(ap)
                    state = 'live' if (st.st_dev, st.st_ino) in LIVE_INODES else 'n/a'
                    total[(prof, 'top-level files', state)] += size_of(ap, st)
                continue
            if area == 'deps':
                for fn in os.listdir(ap):
                    fp = os.path.join(ap, fn)
                    try:
                        st = os.lstat(fp)
                    except OSError:
                        continue
                    h = last_hash(fn)
                    b = size_of(fp, st)
                    state = 'no-hash' if h is None else ('live' if (h in live or (st.st_dev, st.st_ino) in LIVE_INODES) else 'stale')
                    total[(prof, area, state)] += b
                    files_n[(prof, area, state)] += 1
                    if h:
                        crate = HASH.split(fn)[0].lstrip('lib')
                        crate_hashes[crate].add(h)
                        if h in live:
                            crate_live_hashes[crate].add(h)
                        else:
                            crate_stale[crate] += b
            elif area in ('build', '.fingerprint'):
                for d in os.listdir(ap):
                    dp = os.path.join(ap, d)
                    if not os.path.isdir(dp):
                        continue
                    h = last_hash(d)
                    b = tree_bytes(dp)
                    state = 'no-hash' if h is None else ('live' if h in live else 'stale')
                    total[(prof, area, state)] += b
                    files_n[(prof, area, state)] += 1
                    if h and area == 'build' and h not in live:
                        crate_stale[HASH.split(d)[0]] += b
            elif area == 'incremental':
                # No hash links a directory here to a unit. A workspace unit whose fingerprint was removed is
                # compiled again by the run, and rustc then touches its incremental directory: a directory
                # whose newest entry is older than the start of the run belongs to no unit of this run.
                start = float(os.environ.get('E7_START', '0'))
                per = collections.Counter(); cnt = collections.Counter(); sper = collections.Counter(); scnt = collections.Counter()
                for d in os.listdir(ap):
                    dp = os.path.join(ap, d)
                    if not os.path.isdir(dp):
                        continue
                    newest = os.lstat(dp).st_mtime
                    for e in os.scandir(dp):
                        newest = max(newest, e.stat(follow_symlinks=False).st_mtime)
                    c = d.rsplit('-', 1)[0]
                    b = tree_bytes(dp)
                    state = 'live' if newest >= start else 'stale'
                    total[(prof, area, state)] += b
                    files_n[(prof, area, state)] += 1
                    per[c] += b; cnt[c] += 1
                    if state == 'stale':
                        sper[c] += b; scnt[c] += 1
                        crate_stale[c + ' (incremental)'] += b
                print('incremental in %s: %d dirs, %s; stale dirs %d, %s; crates with stale dirs:' % (
                    prof, sum(cnt.values()), human(sum(per.values())), sum(scnt.values()), human(sum(sper.values()))))
                for c, b in sper.most_common(6):
                    print('   %-40s %3d of %3d dirs stale  %s' % (c, scnt[c], cnt[c], human(b)))
            else:
                total[(prof, area, 'other area')] += tree_bytes(ap)
    print()
    print('%-10s %-14s %-10s %10s %8s' % ('profile', 'area', 'state', 'size', 'items'))
    grand = 0
    for k in sorted(total):
        print('%-10s %-14s %-10s %10s %8d' % (k[0], k[1], k[2], human(total[k]), files_n[k]))
        grand += total[k]
    live_b = sum(v for k, v in total.items() if k[2] == 'live')
    stale_b = sum(v for k, v in total.items() if k[2] == 'stale')
    ns_b = sum(v for k, v in total.items() if k[2] == 'not split')
    print()
    print('total counted %s: live %s, stale %s, incremental (not split) %s, other %s' % (
        human(grand), human(live_b), human(stale_b), human(ns_b), human(grand - live_b - stale_b - ns_b)))
    if live_b + stale_b:
        print('stale share of the classified bytes: %.1f%%' % (100.0 * stale_b / (live_b + stale_b)))
    print()
    print('crates by stale bytes in deps/ and build/ (distinct hashes in deps, live among them):')
    for c, b in crate_stale.most_common(15):
        print('   %-36s %10s  %2d hashes, %d live' % (c, human(b), len(crate_hashes[c]), len(crate_live_hashes[c])))
    gens = sorted((len(v) for v in crate_hashes.values()), reverse=True)
    if gens:
        print('hashes per crate in deps/: median %d, max %d, crates %d' % (gens[len(gens) // 2], gens[0], len(gens)))


main()
```

## Pitfalls met while running it

- `cargo test --doc --no-run` is refused (`can't skip running doc tests with --no-run`). Run `cargo test --doc` itself, which also builds the library the doc tests link.
- The same worktree name as the last lessee means no eviction, nothing compiles, no directory of `incremental/` is touched, and the whole of it reads as stale. Use a new name each run.
- A non-test binary is hard-linked to `target/debug/<name>` and has no hash in the messages. Matching by hash alone calls its copy in `deps/` stale: the first run read 0.57 GB wrongly that way.
- The live set of a run at the constant path and the live set of a run at the real path share no hash, though both are for the same manifests. Do not read one slot against the other mode's live set: it reads as 95% stale.
- `du -sh` of a 40 GB tree takes about a minute, and the analysis counts allocated bytes by itself.

## Last result (2026-11-23, ripper)

| Slot | Counted | Live | Stale | Pins `.cli_doc-pin-*` |
|---|---|---|---|---|
| 2, constant path | 40.5 GB | `deps/` 17.55, `incremental/` 16.57 (292 dirs), `build/` 0.65 | about 0 | 4.30 GB, 192 files, 11 inodes |
| 1, real path, plain gates all day | 48.8 GB | `deps/` 17.55, `incremental/` 19.31, `build/` 0.65 | 7.26 GB, about 6.7 GB without live binary copies | 3.15 GB |

Read with `docs/trackers/ledgers/adr/2026-11-23-the-gate-builds-at-one-constant-path-in-nested-namespaces-so.md`, entry E7.
