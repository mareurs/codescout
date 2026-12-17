---
kind: entry
status: fixed
title: A foreground tail -f into grep -m1 waits for its timeout when the log stops growing
closed: 2026-12-17
created: 2026-12-14
entry_kind: bug
log:
- '2026-12-14 open created codescout:83f69e80-d732-4bda-b086-0ade997e270e'
- '2026-12-15 open -> landed codescout:anonymous'
- '2026-12-17 landed -> fixed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: med
status_since: 2026-12-17
---

**Symptom (expected, not reproduced on the current server):** a foreground `run_command("tail -f server.log | grep -m1 ready")` whose log already holds `ready` and then stops growing should end at once, as the plain pipeline does (0.007 s, exit 0). With the IL-3 capture spliced in, it is expected to run until `timeout_secs`. Found by reading the code during the review of the background fix (`712dede8f`); the same shape in the background hung before that fix (spliced: exit 124 after 6 s, measured).

**Cause (from the code):** a foreground splice uses `AfterFilter::Drain(CAPTURE_STORE_LIMIT_BYTES)` (`splice_tee` in `src/tools/command_summary.rs`, called from `inject_tee_in` in `src/tools/run_command/inner.rs`): after the filter exits, `head -c 4194304 >/dev/null` keeps reading the pipe. `tee` and the drain keep a reader on `tail -f`'s stdout, and GNU `tail -f` ends only when every reader closes, so a quiet log holds the call until the timeout. The background run already uses `AfterFilter::StopTee` (kill `tee` after the filter, mark the capture cut).

**Constraint for the fix:** the drain exists on purpose: `a_head_pipe_still_captures_the_whole_stream` keeps the whole stream of a finite producer after `head`. A fix must keep that and still end a quiet endless producer, e.g. StopTee in the foreground too, or a drain bounded by time as well as bytes. Either way the cut capture must keep the `source_cut` marker (`9cc79c8b0`).

**First step:** reproduce in a test (`#[cfg(target_os = "linux")]`, like `a_background_tail_follow_wait_ends_when_its_filter_does` in `src/tools/run_command/tests.rs`), foreground with a short `timeout_secs`, expect exit 0 well under it.

## Now

Reproduced on `89121f28c` with `a_foreground_tail_follow_wait_ends_when_its_filter_does`. The unmodified foreground call reported `timed_out: true` and `exit_code: null` after five seconds even though the partial capture contained the match. In a separate shell control, the regular pipeline and the stop-tee pipeline exited 0, while the pipeline with the drain timed out after three seconds with the same matching line.

Linux foreground `tail` in follow mode now uses the existing stop-tee splice. The filter keeps its exit status and the capture marks its line count as partial when tee was stopped. The bounded drain remains in use for ordinary foreground pipes.

The focused run passed 110 tests covering command summaries, foreground and background tail follow, finite streams, and an unrelated slow endless producer. The full integration gate remains pending on `experiments`.

## Fix provenance

- **SHA:** `73fc46a2eceac48d7622def57ad0ffd996d35cfd` (`fix/foreground-tail-follow`)
- **patch-id:** `e49ea32dd517c5912fbecc76ecc2fabfee90dff6`

## Closed

Verified 2026-12-17 on HEAD 0fb7ddf6d: patch of 73fc46a2e is in HEAD (git cherry); tools::run_command::tests::a_foreground_tail_follow_wait_ends_when_its_filter_does passes in a full nextest --lib run (13210 passed).
