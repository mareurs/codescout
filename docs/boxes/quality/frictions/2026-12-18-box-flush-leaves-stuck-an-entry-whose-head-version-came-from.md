---
kind: entry
status: inbox
title: box flush leaves 'stuck' an entry whose HEAD version came from a commit outside the box chain; the diff holds only the caller's write
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: ed4fc7b4-ee55-4681-b51b-c8fc01684e32
severity: low
status_since: 2026-12-18
tool: box
---

**What happened (2026-12-18):** one session closed 9 entries of a `commit: batched` collection and edited 3, then ran `codescout box flush` twice. 6 of the 12 writes came back `stuck`: five with "HEAD holds a version of <path> this chain did not start from; commit the path by hand to settle it", one with "a record's pre does not match the previous post, so a write to <path> is missing from the records". In each case the last commit of the file was a hand commit or a repository-wide scrub commit (days before), and `git diff -- <path>` held only this session's change (status, log line, closing section). Each was committed by hand after reading the diff.

**Cost:** one diff read and one hand commit per stuck path, plus the doubt whether a peer's write is mixed in.

**Suggested fix:** when the working-tree diff of a stuck path against HEAD equals the session's own recorded write, commit it as a normal flush does; keep `stuck` for a diff that holds more than the records explain. Print the path's last commit in the stuck line so the caller sees why.

## Now

Partly fixed in 56acc0d49: both stuck reasons print `git diff -- <path>` to read and the one commit line. Still open: auto-commit when the diff equals the records, and the path's last commit in the line (judge() is pure, no git access).

**Partly fixed (2026-12-19, the merge of stuck-auto):** a flush commits a chain whose HEAD is the first `pre` or any `pre` or `post` of its records, with no gap, no hold and the working file equal to the last `post` (a hand commit of a state the session had written). Checked with the real binary in a scratch repo: write, hand commit, write, flush: committed. HEAD on a commit that is on no point of the chain (a peer line): still stuck. Not fixed: a stuck chain whose HEAD is on no point of the chain, which the friction describes (a hand or scrub commit days before); I could not show that this is the case of the 6 stuck paths. Open: the path's last commit in the stuck line.

**Fixed in part (2026-12-19, 6a3826217):** a stuck reason that sends the caller to `git diff` now names the path's last commit in front of it: `...; the last commit of <path> is <short id> <date> <subject>; read git diff -- <path>, then commit ...`. `verdict_of` asks git (`git log -1 -- <path>` from the base commit); `judge` stays pure. A hold's reason is left alone. Checked with the released binary in a scratch repo: a peer commit between two writes gave `the last commit of ... is 07745a4 2026-12-19 peer: unrelated edit`. Still open: auto-commit of a stuck chain whose HEAD is on no point of the chain when the diff equals the records (the case of the 6 stuck paths in the report, not shown).
