---
kind: entry
status: fixed
title: A whole background-pipe capture is marked truncated when tee has ended but its parent shell has not reaped it
claimed_by: 9bb52739
closed: 2026-12-30
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:e6292c59-ac37-453e-a513-740893e6257f'
- '2026-12-30 edited:title codescout:e6292c59-ac37-453e-a513-740893e6257f'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-30
---

**Seen:** 2026-12-30, once, in a full `cargo nextest run --workspace` on a busy machine: `a_background_pipe_keeps_the_producers_stream_as_unfiltered_output` (`src/tools/run_command/tests.rs`) read 50001 lines where the producer wrote 50000. It passed 6 times alone and in 3 later full runs.

**Cause (measured):** the extra line fits the marker `--- codescout: BUFFER TRUNCATED`, which `store_capture` appends when `read_tee_stop` says that `tee` was stopped. The background splice (`AfterFilter::StopTee`, `splice_tee` in `src/tools/command_summary.rs`) runs `kill $(cat pid) && echo cut >| pid` after the filter ends, and takes a `kill` that succeeds as "`tee` still ran". A `kill` also succeeds on a `tee` that has ended and that its parent shell has not reaped yet. A run of the same shell text with the parent shell stopped (`kill -STOP $$` at the end of the producer) wrote `cut` in 5 of 5 runs, with all 50000 lines in the capture; with the parent free, 0 of 5. The failing run did not print its extra line, so that it was this marker is inferred from the count.

**Effect:** a whole capture of a background pipe is sometimes marked as cut, and the reader is told that a search in it proves nothing. No data is lost.

**Direction (not tried):** let the `tee` side itself record that it reached the end of the stream, and let `cut` mean that this record is missing. It must still stop a `tee` behind a quiet endless producer (`tail -f log | grep -m1 ready`).

**Close when** the run with the stopped parent shell writes no `cut`, and a test pins it.

## Closed

Fixed in 1bf0a8b81, e29bed22b, and 3cbbb2a19: the tee stage appends end to its record when tee exits 0, and a capture without end is marked as cut; the filter side stops tee via an EXIT trap and a total-ordered append record (12/12 mutants killed, verified in bash and dash).
