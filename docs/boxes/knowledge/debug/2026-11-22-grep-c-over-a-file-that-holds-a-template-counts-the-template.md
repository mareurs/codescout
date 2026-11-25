---
kind: entry
status: current
title: grep -c over a file that holds a template counts the template too
blind_spot: The definer pattern must be one that the template does not repeat; check the template before you trust it.
created: 2026-11-22
entry_kind: pitfall
log:
- '2026-11-22 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
question: How do I count the entries of a markdown tracker with grep without counting its template?
run: grep -c a definer line such as ^## OB-[0-9]* —, not a field label
source: docs/trackers/observer-blindness.md:225
status_since: 2026-11-22
verified_at: source text read 2026-11-23; the source verified it 2026-08-31 at 3 entries
---

Copied from `docs/trackers/observer-blindness.md`, "How to mine this" (lines 225 to 251).

**Wrong:** `grep -c '^\*\*Blind party:\*\*' docs/trackers/observer-blindness.md` as a count of entries. The template at the bottom of the file carries the same labels inside a fenced block. The librarian skips the fence; `grep` does not. "A naive `grep -c` therefore returns *entries + 1*."

**Right:** count the definers, which the template cannot inflate:

```
grep -c '^## OB-[0-9]* —' docs/trackers/observer-blindness.md   # real entry count
```

Or cut the template first: `sed '/^## Template for new entries/,$d'` before the `grep`. The source verified this on 2026-08-31 at 3 entries: definers 3, `**Blind party:**` 4.

The general form: any `grep -c` over a file that holds a template, an example or a quoted block counts those too.

Not re-run on 2026-11-23: the text was read at its source, the behaviour was not tested.
