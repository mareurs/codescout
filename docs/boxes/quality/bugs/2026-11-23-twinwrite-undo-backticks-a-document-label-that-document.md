---
kind: entry
status: fixed
title: TwinWrite::undo backticks a document label that document_label already backticks, so a failed catalog write names a keyed document as ``[[key]]``
closed: 2026-11-28
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

**Summary:** When a catalog write fails after a file write, `TwinWrite::undo` names the document with doubled backticks. Every caller of `TwinWrite::undo` (`event_create`, `link`, and the E6b derived `append_entry`) shows the label wrong when the document has a key.

**Symptom:** The refusal text reads ``` ``[[log]]`` was written ``` in place of ``` `[[log]]` was written ```. Reported by the E6b Task 9 implementer (branch `feat/e6b-derived-writes-20261123`, commit `12e0d9761`).

**Reproduction:** At `cc62a6e98abe863e8a34c96864c421751c525794` (experiments): make a catalog write fail after `event_create` writes its section into a keyed document (for example, a `BEFORE INSERT` trigger that raises). Read the error text.

**Root cause:** `document_label` (`src/librarian/catalog/dual_write.rs:73-86`) returns the grammar form already in backticks: `` format!("`[[{key}]]`") ``, pinned by `document_label_is_the_grammar_form_or_the_file_name` (`:918`). `TwinWrite::undo` (`:438`) then formats `` after `{label}` was written ``, which adds a second pair. For a keyless document the label is a bare file name, so that case shows one pair, correctly. Measured by reading both functions on experiments at the SHA above.

**Evidence:** `dual_write.rs:84`: `.map_or(name, |key| format!("`[[{key}]]`"))`; `dual_write.rs:438`: `"{}: the catalog write failed after `{label}` was written, so no {} was recorded: \`.

**Fix:** Not started. One choice: `undo` adds backticks only when the label has none, or `document_label` returns the bare form and each caller decides. Check the other `document_label` callers before choosing.

**Tests added:** None yet. A regression test should assert the exact `undo` text for a keyed and a keyless document.

**Resume:** List the callers of `document_label`, choose where the backticks belong, and pin both label shapes in a `TwinWrite::undo` test.

## Closed

Fixed in 19fc7e9aa (patch-id ba2873468f64) on experiments, reviewed by an Opus reviewer and green in the gate: Fixed TwinWrite::undo in src/librarian/catalog/dual_write.rs. It wrapped document_label's output in backticks again, so a keyed document came out as ``[[ledger]]``. undo now adds backticks only when the label has none, so a keyed document shows once as `[[ledger]]` and a keyless file name still show
