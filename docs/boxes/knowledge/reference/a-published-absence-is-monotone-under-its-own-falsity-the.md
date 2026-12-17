---
kind: entry
status: in-force
title: A published absence is monotone under its own falsity — the first testing law, pointed at claims
created: 2026-12-17
entry_kind: reference
log:
- '2026-12-17 new created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 new -> in-force codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
revisit_by: 2027-03-17
status_since: 2026-12-17
---

**Lesson (condensed from F-9 of embedder-stack-ops-session-log, 2026-09-16).** Five wrong claims across two sessions in one day all asserted an absence: "there is no tracker entry for it", "the false record was never public", "`src/agent/build_check.rs` does not exist", "we have not corresponded today". None got a positive badly wrong in the same way.

**Why.** An absence assertion is monotone under its own falsity, the first law of `CLAUDE.md` § *Testing Discipline*, pointed at claims instead of tests. The world where the thing exists and the world where it does not give the asserter the same experience: silence. A wrong positive fails loudly because something downstream uses the thing. A wrong negative has nothing downstream, so it sits there being wrong.

**Rule.** Before you publish an absence, run the instrument that would return the thing if it existed: `ls` the module, `grep` the transcript, `git show` the other ref. Pick a query that can come back non-empty; "check harder" is not an instrument.

**The trigger is not "I got zero".** A peer ran `git grep` for a repo-rooted path, got 1 hit (a fenced quote in their own file), and read it as "the peer is wrong". Every real citation in `docs/` was relative, so the pattern could not return the object it sought. A small positive reads as "I looked" and invites no second look. The trigger is "I am about to assert an absence", whatever count came back.

**Blast radius differs.** One of the five left the machine: a public answer on GitHub #16 that "nobody has considered this", which makes a reporter stop looking.

**Where it does not reach.** A count taken from a real command and published under a label that names a different scope (`bug-fix-session-log:F-172`) is a wrong positive. No absence exists to probe. The remedy there is to name the window.

**Qualify a bare entry token.** `F-9` is defined in 14 ledgers, `F-8` in 16 and `F-7` in 18. Cite `<ledger>:F-9` or give the SHA.

**Promoted from:** [[2026-09-16-a-published-absence-is-monotone-under-its-own-falsity-the]]
