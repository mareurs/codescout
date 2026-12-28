---
kind: entry
status: fixed-verified
title: box edit refuses a title, status or field next to a body change in one call, though scratch edit takes both since 2026-12-26
closed: 2026-12-28
created: 2026-12-27
entry_kind: friction
friction_kind: other
log:
- '2026-12-27 inbox created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-28 inbox -> fixing codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-28 fixing -> fixed-verified codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
session: 24a8005d-a346-457a-8ebf-225b8e3f05c0
severity: low
status_since: 2026-12-28
tool: box
---

**What happens:** `codescout box <key> edit <entry> --status fixing --text body -`, `--title T --old A --new B` and `{"fields": {…}} --old A --new B` answer "give one kind of change per call" (exit 2). The meaning is clear, so the agent pays a second call.

**Seen:** 21 refusals in 30 days over 4 repositories, scratch boxes included. [[2026-12-25-codescout-box-scratch-edit-refuses-title-anchor-and-text]] fixed the scratch box only; 4 refusals on ordinary boxes came after 2026-12-26 03:00, the last on 2026-12-27 13:50.

**Decision that covers it:** [[2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it]]: a verb that can tell what was meant does it. This refusal is not in its "Still refused" list.

**Wanted:** one atomic write of both parts, as in `scratch edit` (`src/cli/boxes/write/rewrite.rs`).

**Fix:** `873542ebf`, tests `80d4ad44c`, merged into `experiments` as `fa45711ef` on 2026-12-28. Not installed. Left as it was: `relations` next to a body change, and `memory(action="edit")`. To close: a replay on an installed build that holds the fix.

## Closed

Replayed on 2026-12-29 with the installed build `68421008c`, in a scratch repository. A success answer is outside the scope of `friction-probe.py`.

- `codescout box bugs edit <entry> --title "Mix oneT" --status investigating --text body -`: exit 0, "2026-12-28-mix-one; status investigating"; the file holds the new title, the status and the whole new body.
- `codescout box bugs edit <entry> --title "Mix twoT" --old "alpha body" --new "beta body"`: exit 0; the file holds the new title and `beta body`.
