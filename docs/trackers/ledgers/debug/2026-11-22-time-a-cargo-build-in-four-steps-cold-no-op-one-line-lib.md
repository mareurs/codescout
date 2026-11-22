---
kind: entry
status: current
title: 'Time a cargo build in four steps: cold, no-op, one-line lib edit, revert'
blind_spot: One run per step, under a load that varies; wall times move by seconds between runs. Step s4 appended to the first tests/*.rs, which was not a test root in the run (one unit rebuilt), so s4 measured nothing; the filed copy defaults to tests/cli_box.rs and has not run. A cold build with sccache off (172.6 s) is not comparable with one that hit sccache (122.1 s).
created: 2026-11-22
entry_kind: recipe
log:
- '2026-11-22 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
needs: a git worktree (the script edits src/lib.rs); a leased slot for incremental=0; about 7 minutes per variant on 64 cores under the load of peers
question: Where does cargo compile time go, and what does a one-line diff cost, with and without incremental?
run: scripts/with-slot.sh bash steps.sh <label> <0|1> <target-dir|->  from a git worktree of the commit
status_since: 2026-11-22
verified_at: '2026-11-23, e1706ede3, ripper: steps s1 s2 s3 s5 ran; s4 and the two edited lines of the filed copy did not'
---

Runs `cargo test --workspace --no-run --timings` four times on one target dir: a cold path, a no-op, a one-line edit of `src/lib.rs`, and the revert. It prints wall time, `sccache` Rust hits and misses and the target size per step, and keeps each `cargo-timing-*.html`.

Run it from a git worktree of the commit to measure, never from the shared checkout (it edits `src/lib.rs`). With incremental off it runs in a leased slot; with incremental on it takes a target dir of your own, because `sccache` refuses `CARGO_INCREMENTAL` (`sccache: incremental compilation is prohibited: Unset CARGO_INCREMENTAL to continue.`) and the script unsets the wrapper itself.

```
git worktree add --detach <dir> <commit> && cd <dir>
scripts/with-slot.sh bash steps.sh A_ram_noincr 0 -                 # status quo: leased slot, no incremental, sccache on
bash steps.sh B_disk_incr 1 <empty-target-dir>                      # incremental forced on, sccache off
scripts/with-slot.sh --slot 0 bash steps.sh E3_disk - -            # disk slot 0: incremental unset (the disk tier default), sccache on
```

Two lines differ from the version that ran: `OUT` (a variable, it was a scratchpad path) and the file of step `s4` (`TEST_FILE`, default `tests/cli_box.rs`; it was `ls tests/*.rs | head -1`, see the blind spot).

```bash
#!/usr/bin/env bash
# Runs inside a leased slot (scripts/with-slot.sh). $1 = label, $2 = incremental (0|1|-; "-" leaves it unset), $3 = target dir override or "-"
set -u
LABEL="$1"; INCR="$2"; TD="$3"
OUT="${GATE_PROBE_OUT:-$PWD/.gate-probe-out}"; mkdir -p "$OUT"
[ "$TD" = "-" ] || export CARGO_TARGET_DIR="$TD"
case "$INCR" in
  -) unset CARGO_INCREMENTAL ;;   # leave it unset: cargo default (incremental on for workspace crates), sccache stays on
  0) export CARGO_INCREMENTAL=0 ;;
  *) export CARGO_INCREMENTAL="$INCR"; export RUSTC_WRAPPER= CARGO_BUILD_RUSTC_WRAPPER= ;;
esac
echo "label=$LABEL incr=$INCR target=$CARGO_TARGET_DIR"
step() {
  local name="$1"; shift
  local s0 h0; s0=$(date +%s.%N)
  sccache --zero-stats >/dev/null 2>&1
  cargo test --workspace --no-run --timings >"$OUT/$LABEL-$name.out" 2>"$OUT/$LABEL-$name.err"
  local rc=$?
  local s1; s1=$(date +%s.%N)
  printf '%s %s wall=%.1fs rc=%s\n' "$LABEL" "$name" "$(echo "$s1 - $s0" | bc)" "$rc"
  sccache --show-stats 2>/dev/null | grep -E 'Cache hits \(Rust\)|Cache misses \(Rust\)|incremental|crate-type \(bin\)' | sed "s/^/   $name: /"
  latest=$(ls -t "$CARGO_TARGET_DIR"/cargo-timings/cargo-timing-*.html 2>/dev/null | head -1)
  [ -z "$latest" ] || cp "$latest" "$OUT/$LABEL-$name.html"
  du -sm "$CARGO_TARGET_DIR" | sed "s/^/   $name: size_MiB /"
}
step s1_cold_path
step s2_noop
echo '// gate-probe' >> src/lib.rs
printf '\npub const GATE_PROBE_%s: u32 = 1;\n' "$LABEL" | tr '-' '_' >> src/lib.rs
step s3_lib_oneline
f="${TEST_FILE:-tests/cli_box.rs}"
echo '// gate-probe' >> "$f"
step s4_test_oneline_on_top
git checkout -q -- src/lib.rs "$f"
step s5_revert_both
echo DONE
```

## Last result (2026-11-23, e1706ede3, 64 cores, peers running)

| step | A: slot, no incremental, sccache | B: disk, incremental, no sccache |
|---|---|---|
| s1 path change / cold | 122.1 s (slot warm, 74 units) | 172.6 s (cold, 484 units) |
| s2 no-op | 0.3 s | 0.4 s |
| s3 one line in `src/lib.rs` | 116.1 s | 38.3 s |
| s5 revert | 118.4 s | 40.7 s |

Target size: A 9.5 GiB; B 16.1 GiB, of which 5.7 GiB is `debug/incremental`. A first run of A on another slot gave s1 151.8 s and s3 120.6 s.

Disk tier, incremental unset, `sccache` on (`scripts/with-slot.sh --slot 0 bash steps.sh <label> - -`, 2026-11-23): s1 135.5 s after a lessee change (73 units evicted), s2 0.3 s, s3 32.9 s, s4 0.8 s (one unit), s5 32.6 s. The same run from a second worktree of the same commit, with a new path, in the same slot: s1 140.7 s, s3 36.3 s, s4 0.9 s, s5 29.2 s. So a changed lessee costs a full build even with identical content.

## Corrections to the fields above (2026-11-23)

The fields of this entry are older than the body, and `codescout box debug edit` cannot change a field. Read these in place of them.

- `blind_spot`: step s4 first appended to the first `tests/*.rs`, which was not a test root (one unit rebuilt). With the filed default `tests/cli_box.rs` it rebuilt one unit in 0.8 s and 0.9 s: read it as "a test-only edit is cheap", not as the link time of every test. Column B (explicit incremental) ran with `sccache` off and `debug=1`, column A with `line-tables-only`. Two settings changed together, so the 3x is a result for the two configurations, not for incremental alone.
- `verified_at`: the filed copy ran in E3 and E4 on the disk tier. The RAM column and the explicit-incremental column ran with the earlier form of the script.
