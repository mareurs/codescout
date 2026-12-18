---
kind: entry
status: fixed
title: 'promote of a same-day source with a long title is refused: the ''(from <box>)'' suffix goes into the title, and the 60-byte slug cut drops it from the key'
closed: 2026-12-18
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 open -> fixed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
related:
- '2026-12-15-box-promote-drops-the-source-s-own-field-values-when-the'
severity: low
status_since: 2026-12-18
---

**Symptom:** promoting an entry filed today retitles the new entry `<title> (from <box>)` so that its key differs. With a short title it works (`short one` → `2026-12-18-short-one-from-s1-one`). With a title whose slug reaches `SLUG_MAX` (60 bytes), the suffix is cut off the key, the key equals the source's, and promote refuses: "keys are repository-wide; give a title that makes another key". `box help promote` still says "a source filed today gives the new entry its own key, so pass --title then".

**Cause:** `src/cli/boxes/promote.rs:959` builds `format!("{} (from {key})", source.title)`; `SLUG_MAX = 60` in `src/librarian/lifecycle/naming.rs:13` cuts the slug before the suffix.

**Fix shape:** put the suffix on the slug (keep the slug under the cap with the suffix), and correct the help line.

**Friction:** [[2026-12-15-box-promote-drops-the-source-s-own-field-values-when-the]] (its field half is fixed; this is the same-day half). Found by the triage of 2026-12-18 (reproduced by a triage agent in a scratch repo; the cause read in code by this session).

## Closed

Fixed in e7f21475e: promote cuts the title at a word, marked with an ellipsis, so the slug keeps the -from-<box> suffix and its own key.
