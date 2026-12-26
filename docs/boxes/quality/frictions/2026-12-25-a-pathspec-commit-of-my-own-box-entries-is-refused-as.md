---
kind: entry
status: fixed-verified
title: a pathspec commit of my own box entries is refused as another session's content (owner '-') after git add of their directory; git add by file name fixes it
closed: 2026-12-25
created: 2026-12-25
entry_kind: friction
friction_kind: other
log:
- '2026-12-25 inbox created codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
- '2026-12-25 inbox -> fixed-verified codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
session: f42df70a-0593-4712-9136-c96c5b3e4928
severity: low
status_since: 2026-12-25
tool: pre-commit-foreign-index
---

**What happened:** four entries written by `codescout box ... now` and `edit` in one session, then `git add -- docs/boxes/quality`. The commit of the four paths was refused twice: "it captures content another session wrote", with all four under "theirs" and the session id `-`. No other session had touched them.

**What fixed it:** `git restore --staged` of the four, `git add --` with each file name, and the same commit passed.

**Cause, reproduced in a throwaway repository:** `scripts/post-index-change-stage-log.sh` records owner `-` for a path that the add did not name. That is a decision, not a defect: a directory add can also stage a peer's file. The defect was the text of `scripts/pre-commit-foreign-index.sh`: it named another session where none is recorded, and prefilled `CODESCOUT_INDEX_ACK="-"`, which the guard rejects.

**Correction:** this entry first said that the refusal offers only the ack. False: the working repair stood at line 66 of 128, and my own `head -40` cut it.

**How often:** 97 of 187 refusals in the transcripts of 2026-10-31 to 2026-12-25 had owner `-`; 78 of them show the blanket add as the logged cause, 15 were cut before the cause.

**Fixed by** 20b524ccc, merged in ca267f413. Only text changes; the guard refuses and accepts the same commits. The hooks run from the checkout, so no build is needed.

**Not changed:** a directory add still records `-`, and the first commit after it is still refused.

## Closed

Fixed by 20b524ccc (merge ca267f413). Replayed on the live checkout: a directory add is refused with "no session is recorded", the printed repair makes the same commit pass. Guard suite 545 of 545, commit-mine 111 of 111, and 972 old/new comparisons of the merged script gave the same exit status and stdout (630 refusals among them).
