---
kind: entry
status: done
title: I led a surface report with a session anecdote the artifact under review had already measured and labelled unrepresentative
closed: 2026-08-27
created: 2026-08-27
entry_kind: friction
status_since: 2026-08-27
archived: 2026-12-01
---

## F-30 — I led a surface report with a session anecdote the artifact under review had already measured and labelled unrepresentative

**Observed:** 2026-08-27, breadth-first sweep of the `get_guide` prompt surface,
before any design work. Task was "understand the surface", prompted by the buddy
specialist-graph refactor shipping in `claude-plugins`.

**When:** Writing the summary report of the surface, after reading only
`## Root cause` and `## Proposal` of
`docs/boxes/quality/bugs/2026-11-22-guide-topics-are-atomic-nodes-in-a-graph-nobody-modelled-63.md`
([[2026-11-22-guide-topics-are-atomic-nodes-in-a-graph-nobody-modelled-63]]).

**Expected:** That my live measurement was fresh corroborating evidence worth
leading with — five guide topics auto-injected across five routine tool calls,
66,286 bytes, 63.2% of the 104,827-byte corpus.

**Got (scouted reality):** Two things, both already in the file I was reporting on.

1. Its `## Symptom` section carries the **identical** figure — same five topics
   (`project-activation-bootstrap`, `tracker-conventions`, `librarian`,
   `symbol-navigation`, `progressive-disclosure`), same 66,286 bytes, same 63% —
   measured on a `claude-plugins` session (`f6ae2d77`, 2026-08-26/27). Mine was a
   reproduction presented as a discovery.
2. Its `### Three findings the anecdotes could not reach` ¶3 names the defect
   outright: *"The 63% headline was itself unrepresentative."* A census of 91
   session ledgers under `~/.local/state/codescout/guide_hints/` puts the median
   at **2 topics per session** (38 of 91 received exactly two); five topics is the
   top 24%. My session is an unremarkable draw from a distribution the file had
   already published, not a smoking gun.

The file also states the generalised form: *"anyone quoting the 1/91 as proof of
that is doing what the 63% headline did."*

**Probable cause:** Section-targeted reads. I fetched the heading list **twice**,
and it literally contained *"The delivery census exists — 91 sessions, and it
corrects both anecdotes"* and *"Three findings the anecdotes could not reach"*. I
then read `## Root cause` and `## Proposal` because those are the sections a design
task wants, skipping the two whose headings advertised that they invalidate the
lead I was about to write. Cheap targeted reads made it cheaper to skip the
correction than to find it — which is the same all-or-nothing-addressing tension
this very bug is about.

**Workaround:** Re-anchored the report on the census: the target is the
`tracker-conventions` + `librarian` bundle (54,878 B, co-occurring in 38 of 91
sessions, 74.4% of all guide bytes ever auto-delivered), plus three topics that
have never delivered at all (26,329 B, 25% of the corpus).

**Severity:** med — no code written and nothing shipped, but the design was one
step from being motivated by a tail observation, and the correcting text was
already in context as a heading.

**Status:** fixed-verified — caught by the `/reconnaissance` pass before any design
work; the report was corrected in the same turn.

**Valid:** dated 2026-08-27

True of the bug file at `9eb0dd628b791e3cd07abf145f2d4f3b08055be9`; the census is a
floor, not a history — its own `### What this census is NOT` names five ledger
deletion paths, so 91 is "sessions whose ledger survived".

**Rests on:** the principle that a source artifact's stated limits bind anyone
quoting its subject matter, not only anyone quoting its numbers.

**Kin:** [[knowledge-log-prompt-surface-measurement-session-log:F-5]] (a stale recon finding relayed as current), [[knowledge-log-prompt-surface-measurement-session-log:F-23]] (a subagent's
unverified bug find relayed to the user), [[knowledge-log-prompt-surface-measurement-session-log:F-29]] (between-arm claims published at
n=2) — same family: a figure promoted to headline ahead of its power.

**Index row:** | F-30 | I led a surface report with a session anecdote the artifact under review had already measured and labelled unrepresentative | fixed-verified |
