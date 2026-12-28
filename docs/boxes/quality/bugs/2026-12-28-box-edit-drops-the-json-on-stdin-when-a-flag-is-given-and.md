---
kind: entry
status: fixed
title: box edit drops the JSON on stdin when a flag is given, and exits 0
closed: 2026-12-28
created: 2026-12-28
entry_kind: bug
log:
- '2026-12-28 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-28 open -> landed codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-28 landed -> fixed codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
severity: med
status_since: 2026-12-28
---

**What happens:** `codescout box <key> edit <entry> --tag slow` with `{"title":"T3","body":"whole\n"}` on stdin writes only the tag, prints the commit line and exits 0. The answer says nothing about the rest, so the caller believes that the title and the body were written.

The same with `--title T2` + stdin `{"body":…}`, `--status working` + stdin `{"old":…,"new":…}`, and `--old A --new B` + stdin `{"title":…}`. With an explicit `-` the answer does say `note: ignored -`.

**Seen:** a review ran these four cases on binaries built from `70e822037` and `6a54012fe`; both do it.

**Cause:** `rewrite_args` in `src/cli/boxes/write/rewrite.rs` reads stdin only when the flags name no change (`nothing_to_change` sets `json_on_stdin`).

**Why it matters more now:** once `edit` takes a frontmatter and a body change in one call (`07d5da239`), a flag next to JSON on stdin is a natural call.

**Wanted:** merge the JSON on stdin with the flags, or refuse and name the fix. Never exit 0 with a part dropped. A stdin that is open but empty must not block or fail the call.

## Fix provenance

- **SHA:** `76df312f330b3669272aa0d2d73808b3239ad4d5` (`experiments`)
- **patch-id:** `bbf4140b2944a5e03c7ff54a98703d496cab0387`

## Closed

Merged into `experiments` as `fa45711ef` on 2026-12-28 (`76df312f3`, and `ab662d337` after a review). Not installed.

- A lone `-` next to flags reads the JSON object on stdin and merges it with them; a key given twice, an empty stdin and an object with no change are refused, and nothing is written.
- Without `-`, stdin is not consumed, because a `while read` loop may own it; a note says that bytes wait there.
- Verified: an Opus review ran the cases of this entry on a build of the first commit; the tests of the change passed on the merged head (62 lib, 8 `cli_box`). The gate and the whole suite were not run.
- Limits: a writer later than 100 ms gets no note; Windows gets none. `--attach` alone still reads stdin: 2026-12-28-box-edit-attach-alone-reads-stdin-without-a-dash-so-it.
