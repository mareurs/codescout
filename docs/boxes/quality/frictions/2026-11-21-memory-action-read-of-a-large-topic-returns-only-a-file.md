---
kind: entry
status: inbox
title: '`memory(action="read")` of a large topic returns only a `@file_*` handle: no heading map and no first lines'
created: 2026-11-21
entry_kind: friction
friction_kind: discoverability
log:
- '2026-11-21 inbox created codescout:150acfa9-7af0-461a-b307-7948c276939a'
session: 150acfa9-7af0-461a-b307-7948c276939a
severity: low
status_since: 2026-11-21
tool: memory
---

**Observed 2026-11-21, session 150acfa9 (surface audit).**

**Call:** `memory(action="read", topic="infra/friction-measurement")`.

**Result, whole:** `{"file_id": "@file_fd6a43dd", "total_lines": 173, "hint": "use \"@file_fd6a43dd\" — start_line/end_line to browse the full content"}`. No heading, no summary, no first line of the topic.

**Recovery:** 1 call that could not be aimed. `read_file("@file_fd6a43dd", start_line=1, end_line=173)` showed 45 of 173 lines, because the table rows of this topic are wide. A second read was needed for the rest. The `sections` parameter of `memory(read)` could not be used: it needs section names, and the first response gave none.

**Which admission rule:** the call succeeded but the output was hollow.

**Compare:** `read_file` on a markdown file over the budget returns a heading map, and a wrong heading returns `available headings:` with line numbers. A memory topic is markdown, but it gets the plain-buffer answer.

**Wanted:** an over-budget `memory(read)` returns the section list of the topic (the names that `sections=[…]` accepts) with the handle. Then the second call reads the one section the reader came for.

**Not the same as:** `2026-11-21-memory-section-miss-has-no-did-you-mean` (a wrong section name) and `2026-11-21-memory-has-no-section-edit-action`. This one is the read of a whole topic.

**Not measured:** how many of the 79 topics are over the budget. One observation.
