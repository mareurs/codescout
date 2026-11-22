---
kind: entry
status: open
title: The bugs readme tells a session to run codescout box bugs add, a verb that does not exist on experiments
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
severity: low
status_since: 2026-11-22
---

**Summary:** the "How to add" section of `docs/trackers/ledgers/bugs/readme.md` says: Run `codescout box <key> add --title "..."` and leave the body empty. On `experiments` the bugs box has no `add` verb, so a session that follows the readme gets a refusal and must find the door call by itself. Every session that files a bug is affected.

**Symptom:** `codescout box bugs` prints `core: check find help list show (codescout box help)` and `own verbs:` with only `import`. There is no `add`.

**Reproduction:** on `experiments` at `66f18e752`: `codescout box bugs`, then read the core line, the own-verbs line and the section "How to add".

**Root cause:** the readme anticipates the core write verbs of box core part 2 (`add`, `now`, `edit`, `close`; plan `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`, branch `feat/box-core-part-2-20261121`), which have not landed. Measured by the two outputs above, 2026-11-22.

**Evidence:** `codescout box bugs` output, 2026-11-22: `core: check find help list show` and `own verbs: - import: Move one legacy bug file of docs/issues/ into the bugs box, as a new entry.` The readme section "How to add" names `codescout box <key> add`.

**Fix:** either land box core part 2, or until then make "How to add" give the working call: `codescout call doc '{"action":"create","collection":"bugs","kind":"bug","title":"..."}' --text body - <<'EOF'` ... `EOF`, then a commit by pathspec. This entry was filed with that call.

**Tests added:** none yet. A test could compare the verbs a readme names with the verbs `codescout box <key>` lists.

**Resume:** decide with the box-core-part-2 owner (session `913e8652`) whether the readme waits for the landing or changes now.
