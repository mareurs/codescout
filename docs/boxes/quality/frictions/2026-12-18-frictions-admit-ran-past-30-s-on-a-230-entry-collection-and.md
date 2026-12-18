---
kind: entry
status: inbox
title: frictions admit ran past 30 s on a collection of 226 entry files and its commit line was lost with the timeout, though the write was done
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-18 edited:title codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: ed4fc7b4-ee55-4681-b51b-c8fc01684e32
severity: low
status_since: 2026-12-18
tool: box
---

**What happened (2026-12-18):** `codescout box --project <codescout> flush && codescout box --project <codescout> frictions admit <key>` from an agent shell with a 30 s limit timed out with no output. The entry was already `status: open`, `fr: FR-19`, uncommitted; the two git lines `admit` prints were lost with the timeout. Recovery: read the entry's frontmatter, check that no other entry holds FR-19 (`grep -l "^fr: FR-19$"`), commit the path by hand. Cost: two extra calls and a guess at which state the verb had reached.

**Why it matters:** a verb that writes and then prints the commit line leaves no trace of its success when the caller's timeout cuts it after the write.

**Suggested fix:** print the path and the commit line on stderr right after the `doc(update)`, before the re-read that checks for a duplicate FR-N; or make the re-read cheaper so the verb ends well under 30 s.

## Now

Fixed in 56acc0d49: admit prints the path and the commit line on stderr right after its write, before the re-read, so a timeout no longer loses it. The re-read is not faster. fixed-verified waits on scripts/friction-probe.py.
