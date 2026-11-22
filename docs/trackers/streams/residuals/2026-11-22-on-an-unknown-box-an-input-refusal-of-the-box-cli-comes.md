---
kind: entry
status: open
title: On an unknown box an input refusal of the box CLI comes before the refusal that names the box
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
source: final review of box core part 2, integration of 2026-11-22
status_since: 2026-11-22
---

**Open.** `codescout box nosuch add --title x` with no body answers "`body` is missing" instead of naming the unknown box: `parse` in `src/cli/boxes/write.rs` runs before `open_ctx` and the box lookup. Seen in the live run of Task 10 (2026-11-21); `now` with no text answers "no text was given" in the same way. With a valid input the unknown box is named.

What would close it: look up the box first, so the refusal names what is wrong first (the box), and the input refusals follow. Add a test for each of `add`, `now`, `edit` and `close` on an unknown box with an input that is also bad.

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`.
