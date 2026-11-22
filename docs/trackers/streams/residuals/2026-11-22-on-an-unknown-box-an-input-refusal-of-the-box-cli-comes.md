---
kind: entry
status: done
title: On an unknown box an input refusal of the box CLI comes before the refusal that names the box
closed: 2026-11-22
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
- '2026-11-22 open -> done codescout:150acfa9-7af0-461a-b307-7948c276939a'
source: final review of box core part 2, integration of 2026-11-22
status_since: 2026-11-22
---

**Open.** `codescout box nosuch add --title x` with no body answers "`body` is missing" instead of naming the unknown box: `parse` in `src/cli/boxes/write.rs` runs before `open_ctx` and the box lookup. Seen in the live run of Task 10 (2026-11-21); `now` with no text answers "no text was given" in the same way. With a valid input the unknown box is named.

What would close it: look up the box first, so the refusal names what is wrong first (the box), and the input refusals follow. Add a test for each of `add`, `now`, `edit` and `close` on an unknown box with an input that is also bad.

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`.

## Closed

Fixed in 87a81f5ec (patch-id d81613af7c93f677e1711ae648bf8a232db0b925): `unknown_box` in `src/cli/boxes/write.rs` is the first refusal of add, now, edit, close, supersede, reaffirm and promote, before the input is read; a unit test per verb with a bad input on a box that is not there. `end` has no input and already names the box.
