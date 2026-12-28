---
kind: entry
status: open
title: box edit --attach alone reads stdin without a dash, so it blocks on an open idle stdin and eats the rows of a loop
created: 2026-12-28
entry_kind: bug
log:
- '2026-12-28 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
severity: low
status_since: 2026-12-28
---

**What happens** (an Opus review ran it on the builds of `2e921211e` and `ff5892d33`, the same on both):

- `codescout box l edit One --attach f.txt` with an open idle fifo on stdin: `timeout 20` ends it with 124.
- `printf 'One\nTwo\nThree\n' | while read -r r; do codescout box l edit "$r" --attach f.txt; done`: row One is refused with "the input on stdin is not JSON", the other rows are consumed and nothing is attached.

**Cause:** `rewrite_args` in `src/cli/boxes/write/rewrite.rs`: `nothing_to_change` does not look at `a.attach`, so stdin is read for a JSON change.

**Why it is not simply changed:** `532e82337` made it so on purpose, because `--attach` dropped a JSON change on stdin in silence; the test `edit_with_attach_reads_the_json_on_stdin_as_a_plain_edit_does` pins it. Every other flag of `edit` now leaves stdin unread without `-`, and a note says that bytes wait there.

**To decide:** give `--attach` the same rule (`&& a.attach.is_empty()` in `nothing_to_change`, the test passes `-`). A caller that sends JSON beside `--attach` without `-` then gets the note and not the change. The help of `edit` names the exception until then.
