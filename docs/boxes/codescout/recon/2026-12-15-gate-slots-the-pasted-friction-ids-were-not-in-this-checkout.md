---
kind: entry
status: done
title: 'gate-slots: the pasted friction ids were not in this checkout, and one claim did not reproduce'
closed: 2026-12-24
created: 2026-12-15
entry_kind: friction
log:
- '2026-12-15 open created codescout:0156d842-1900-4c26-aa21-990727c3e47e'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The request quoted two friction entries as "filed", one with the id `0d34e59ad626` "committed automatically by codescout box". In this checkout `codescout box frictions find` (174 entries, live, terminal and archived), `show 0d34e59ad626` and a grep of every `.worktrees/*/docs/boxes/quality/frictions` found neither entry. Its claim "the slot of the deleted worktree still takes space" did not reproduce: the three `.codescout-lessee` stamps named worktrees that exist (`box-template-validation`, `scratch-kinds`, `create-file-ack-destination`).

**What I did:** I worked from the described symptoms, said at once that the entries were not here, and measured instead of assuming: `~/.local/state/codescout/gate-pool.log` (leases since 2026-12-14) and the slot sizes and stamps. I dropped the "reclaim the slot of a deleted worktree" fix and said so, because a slot is reused by the next lessee and a removal costs a cold build.

**Slip of mine:** I committed twice before I ran `codescout box recon lessons`, which [[2026-12-13-session-start-run-codescout-box-recon-lessons-before-the]] says to run first. Nothing in the lessons changed the commits, but the order was wrong.

**Worth keeping:** a quoted entry id is a claim about this box; check it with `show` before you build on it ([[2026-12-14-handover-check-each-date-version-and-id-of-a-draft-against]]).

## Closed

A general habit that names nothing of this repository. Check a quoted entry id with show before building on it.
