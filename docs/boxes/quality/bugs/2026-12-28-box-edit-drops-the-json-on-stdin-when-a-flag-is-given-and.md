---
kind: entry
status: open
title: box edit drops the JSON on stdin when a flag is given, and exits 0
created: 2026-12-28
entry_kind: bug
log:
- '2026-12-28 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
severity: med
status_since: 2026-12-28
---

**What happens:** `codescout box <key> edit <entry> --tag slow` with `{"title":"T3","body":"whole\n"}` on stdin writes only the tag, prints the commit line and exits 0. The answer says nothing about the rest, so the caller believes that the title and the body were written.

The same with `--title T2` + stdin `{"body":…}`, `--status working` + stdin `{"old":…,"new":…}`, and `--old A --new B` + stdin `{"title":…}`. With an explicit `-` the answer does say `note: ignored -`.

**Seen:** a review ran these four cases on binaries built from `70e822037` and `6a54012fe`; both do it.

**Cause:** `rewrite_args` in `src/cli/boxes/write/rewrite.rs` reads stdin only when the flags name no change (`nothing_to_change` sets `json_on_stdin`).

**Why it matters more now:** once `edit` takes a frontmatter and a body change in one call (`07d5da239`), a flag next to JSON on stdin is a natural call.

**Wanted:** merge the JSON on stdin with the flags, or refuse and name the fix. Never exit 0 with a part dropped. A stdin that is open but empty must not block or fail the call.
