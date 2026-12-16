---
kind: entry
status: fixed-verified
title: 'codescout box: the index view drops whole boxes at its 4000-byte cap, so quality and runtime are not listed'
closed: 2026-12-16
created: 2026-12-16
entry_kind: friction
friction_kind: other
log:
- '2026-12-16 inbox created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-16 inbox -> fixed-verified codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
session: 28c74d07-82b2-4a16-82e4-2beddb82a7ad
severity: med
status_since: 2026-12-16
tool: box
---

Seen 2026-12-16 on experiments at 9f3ffd0d3.

`codescout box` lists 4 of 8 boxes (codescout, context-engineering, knowledge, knowledge-log) and ends with
`… 4 more boxes (codescout box --json)`. The hidden boxes are measures, quality, runtime and system.
Cause: `ROOT_VIEW_CAP` = 4000 bytes in `src/cli/boxes/open.rs`; box lines are dropped from the end (alphabetical order).

Effect: `quality` (bugs, frictions) is the box that interactive sessions touch most (56 of 81 in 14 days, from transcripts),
and the index does not show it. The named way to see it, `codescout box --json`, answered 45526 bytes.

**Fix on `experiments`, 2026-12-16:** `ae73cdd29`, patch-id `73625d9324a86095ff128efaef09a98bd2f246dc`. Collections give way before boxes; a debug build of the branch listed 8 of 8 boxes on this repository. Read from the installed binary after `./scripts/rb.sh` on 2026-12-16: 8 of 8 boxes listed, no `more boxes` line. In the main checkout the longest box lines name 6 collections and `and N more`, because scratch and pending lines share the cap.
Not closed as `fixed-verified`: that status needs `scripts/friction-probe.py`, which counts failed calls, and this defect made no failed call.

## Closed

Closed on the operator's word, 2026-12-16. Fix: `ae73cdd29`, patch-id `73625d9324a86095ff128efaef09a98bd2f246dc`.

Verified by reading `codescout box` from the installed binary on this repository: 8 of 8 boxes listed, no `more boxes` line. Not verified with `scripts/friction-probe.py`: it counts failed calls, and this defect made none.
