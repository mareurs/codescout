---
kind: entry
status: promoted
title: 'RC-33: The shortcut prediction named T-syn-in while its rule was defined on T-syn-cross, and the probe''s'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-33
**Author:** 571eb3d6
**Date:** 2026-09-25
**Fix:** 8db4aece (patch-id 22594c83b082b211e6a380f7857fd20065f5eae4)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-25-codex-synthetic-registration-review.md
**Title:** The shortcut prediction named T-syn-in while its rule was defined on T-syn-cross, and the probe's tokenization was not frozen
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § Freeze the whole decision rule, per comparator, before any data

### RC-33 — The shortcut prediction named T-syn-in while its rule was defined on T-syn-cross, and the probe's tokenization was not frozen

**Missed:** the prediction and its decision rule named different sets, and an ordinary word tokenizer can discard the `&&` versus `;` cue.
**Found by:** reading the prediction clauses.
**Lesson:** a prediction names its own set's decision rule, and probe features are frozen so that punctuation survives.
