---
kind: entry
status: accepted
title: 'A result keeps the one handle its tool gave it: an oversized envelope with an output_id is clipped, not buffered again'
anchors:
- src/tools/core/types.rs#clip_prebuffered_envelope sha256:67ebc709077bffaab703a1a6b05baf14b3ea471ea8118f6053504d864c84fc56
- src/tools/core/types.rs#take_cut_record sha256:3a3a0ae96da055fe49d5fb906a4a78b7555ac5816da38c20c82a928d0f347537
- src/util/text.rs#elide_middle_bytes sha256:55fae269a68a6a8d76a51bad40308d92f7864af0ddd4ff9cec0eb75b87ecb949
confidence: high
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
source: migrated from docs/adrs/2026-10-05-a-result-keeps-the-one-handle-its-tool-gave-it.md on 2026-11-23
status_since: 2026-11-23
---

**Decision:** A tool result that already carries a string `output_id` keeps exactly that handle: when its envelope is over the inline budget, `clip_prebuffered_envelope` clips the envelope's oversized top-level string fields, largest first and only as much as needed, each behind a marker that is true of that field, instead of `call_content` buffering the envelope a second time under `@tool_*`.

**Scope:** Results with a string `output_id` (`run_command`'s `@cmd_*` envelope is the main one), passing through `Tool::call_content`. Not covered: a result with no `output_id`, which is never clipped and is buffered under `@tool_*` as before; a `force_inline` tool, never clipped; an envelope whose bulk is nested, or that cannot fit with every clippable field at the 1,000-byte floor, which is returned unchanged and buffered under `@tool_*`; tools that return their handle as `file_id` (`read_file` real-file reads, `read_markdown`, `memory`), which bound their own summaries: their results pass through `call_content`, but the clip returns them at once, because they carry no string `output_id` (`src/tools/core/types.rs:199-205`), so they are not clipped by it.

**Context:** Decided 2026-10-05, after two `run_command` byte-bound bugs (`e833abeb`). `call_content` was the only non-test site that mints a `@tool_*` handle, and it buffered any over-limit result, whether or not the tool had buffered it already. When `run_command`'s summary envelope (which names its `@cmd_*` as `output_id`) was itself over the limit, the caller held two handles for one result, and the second was a copy of a summary it had never been shown (measured: `@tool_0b92312d`, with the tool's own `@cmd_0b92312a` named only inside the summary). In `usage.db` from 2026-09-21 to 2026-10-03, 95 organic `run_command` calls emitted `@tool_*`, 69 of them naming a `@cmd_` handle.

**Alternatives considered:**
- Fix the hint only. Lost: two handles remain, and the agent still picks the wrong one.
- Keep `@tool_*` and point its hint at the `@cmd_*`. Lost: it keeps the second handle and spends a buffer slot on a copy.
- Remove `@tool_*` for every tool. Lost: `symbols` and `doc` results are read by `json_path` inside `@tool_*`.
- A hard error for an oversized pre-buffered envelope. Lost: loud, and it gives the agent nothing.

**Consequences:** Now easier: one handle per result for every tool that returns an `output_id`. Now harder: the size guarantee for such a tool is partly the tool's job, because the backstop clips only top-level string fields; a field that a summarizer already cut must be named in the reserved envelope key `_cut_fields`, which every tool's top-level result gives up, and which the backstop strips on every path; the 1,000-byte floor is a judgment, not a measurement.

**Change scenarios absorbed:** A `run_command` diagnostic field grows large. A future tool pre-buffers and forgets to bound its summary.

**Revisit-when:** A tool needs a recoverable envelope that is not a copy of its own buffer, or a second tool family adopts `output_id`. A `file_id` tool ships a second handle (then the backstop is extended to `file_id`; see the one-measure decision, its Phase B).

**Evidence:** As of 2026-11-23:
- `src/tools/core/types.rs:194-278` (`clip_prebuffered_envelope`): removes the cut record first (`take_cut_record`) and returns at once for `force_inline` or a result with no string `output_id`; returns unchanged when `response_fits`; sorts the top-level string fields over the floor, largest first, sparing `output_id` and the fields the record names; re-measures the serialized envelope after every cut; the marker names `<handle>` for a `@cmd_` stdout, `<handle>.err` for its stderr, and says "built by the tool and stored nowhere" for any other field; returns the original when the clipped envelope still does not fit.
- `src/tools/core/types.rs:2051` (`Tool::call_content`): the backstop runs before the buffering decision measures the result.
- `src/tools/core/types.rs:92`: `PREBUFFERED_FIELD_FLOOR = 1_000`; `:121`: `CUT_FIELDS_KEY = "_cut_fields"`, reserved in every tool's top-level result (its doc comment); `:142-156` (`take_cut_record`): reads only an array of strings, removes the key whatever it holds.
- `src/util/text.rs:841` (`elide_middle_bytes`): keeps the head and the tail and reports the source length, so `core` does not depend on a `run_command` module.

**Confidence basis:** High on the rule: 23 mutations of the helper, the three `run_command` summary sites and the clip were each killed when it landed. Medium on the 1,000-byte floor, which was chosen.

## Amendments

**2026-10-08: the known gap of `file_id` tools narrowed.** The 2026-10-05 text recorded that `read_file`, `read_markdown` and `memory` return `file_id` and so are outside this rule, and that a whole-file `read_file` once returned `@tool_*` and `@file_*` together. The sibling sweep of 2026-10-06 bounded their summaries, and since 2026-10-08 a read of a buffer ref carries no `file_id` and one real file keeps one handle (the decision "a read keeps the handle it reads"). `file_id` now belongs to real-file reads, `read_markdown` and `memory` only, which still bound their own summaries.
