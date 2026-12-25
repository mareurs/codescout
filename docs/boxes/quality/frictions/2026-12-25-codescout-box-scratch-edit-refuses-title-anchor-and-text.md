---
kind: entry
status: inbox
title: codescout box scratch edit refuses --title, --anchor and --text body in one call, though its help line lists them together
created: 2026-12-25
entry_kind: friction
log:
- '2026-12-25 inbox created codescout:d7bb952c-854e-4a61-8f9d-89bcca1a06b1'
severity: med
status_since: 2026-12-25
---

**Tool:** `codescout box scratch edit`.
**What happened (2026-12-26):** `scratch edit <entry> --title T --anchor A --text body -` answered `NOT DONE — --title changes the frontmatter and --old/--new/--text body change the body; give one kind of change per call`. The usage line of `scratch help` lists the flags side by side with no such limit. The next command of the same script, `scratch promote`, then published the entry with its old text.
**Cost:** two more calls to correct the promoted entry.
**Fix idea:** apply both changes in one write, or state the limit in the usage line of `scratch help`.

**Promoted from:** scratch box of session d7bb952c-854e-4a61-8f9d-89bcca1a06b1, entry 2026-12-25-codescout-box-scratch-edit-refuses-title-anchor-and-text
