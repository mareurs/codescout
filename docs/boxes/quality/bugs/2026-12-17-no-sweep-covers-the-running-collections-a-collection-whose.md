---
kind: entry
status: fixed
title: 'No sweep covers the running collections: a collection whose work ended, or whose entries went stale, stays live and reaches the session-start block'
closed: 2026-12-17
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 edited:unverified codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 open -> fixed codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 edited:unverified codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
severity: med
status_since: 2026-12-17
unverified: 'CLEARED 2026-12-17: d16_collections.py ran on this repository on 1.27.6 and listed 9 collections with 84 stale entries. A verification pass read 65 of them at the bytes, and 37 were closed (18 done, 11 promoted, 8 dropped). box check reported no new findings.'
---

**What happens:** no sweep looks at the collections that run. A collection whose work ended, or whose entries went stale, stays live and nothing tells the operator. On 2026-12-17 the session-start block showed such collections first, at every session start, until the hook was told to skip them by name.

**Why nothing sees it** (read in `codescout-companion/skills/tracker-hygiene/SKILL.md`, 2026-12-17):
- The file detectors cover `docs/trackers/` and `docs/issues/` and their archive dirs, "never `docs/boxes/`".
- For each collection the sweep relays `codescout box <address> check`. That check reports no findings for the collections below.
- D6, the entry-level "verify open" detector, is "v2: do not improvise".
- `box-layout` has the finding "unused box", but it needs a collection whose lifecycle is not `ledger`, with no live entry and no commit for 60 days.

**Evidence, 2026-12-17:**
- `runtime/work-streams`: 10 live entries, STALE for 18 to 27 days. `exit_when` is prose that a person judges. `box check`: no findings.
- `runtime/context-migration`: 57 live of 72 entries, 43 of them flagged. It is the working record of a migration. `box check`: no findings.
- `runtime/open-issue-work-queue`: 6 live of 77 entries (71 already terminal), last commit 2026-11-30, and `exit_when` is empty. It sequences the bugs of the box `bugs`.
- `runtime/system-retrospective-improvements`: 7 live of 17 entries, last commit 2026-11-28, tasks of the retrospective of 2026-09-01.
- `quality/copilot` and `quality/opencode`: 0 live entries. They are ledgers, so "unused box" does not apply.
- `knowledge/provenance-subsystem` (68 live), `quality/review-catches` (56) and `quality/windows` (37): no commit under their folder for 17 to 19 days.

**Not verified:** that any of these collections is finished. An idle folder is a signal, not proof; the operator judges each one. The commit date is the only activity measure used.

**What is missing:** a sweep over the collections that run. For each one it should report the last activity, the live count, the STALE count and the state of `exit_when`, and propose to end it, keep it or split it. The operator decides each. `tracker-hygiene` should do it, since it already visits every collection, and D6 is the named place. Related: [[2026-11-18-an-auto-created-box-is-a-stream-with-a-mechanical-end]] (`exit_when` as a check a machine can run).

**Asked by the operator, 2026-12-17:** "ar trebui sa facem un sweep pe colectiile care ruleaza", and tracker-hygiene should also look at old collections that should be closed or done.

## Fix

Detector D16 of the `tracker-hygiene` skill (repository claude-plugins): `d16_collections.py` lists the collections with a live entry older than the `stale_after` of their readme, with a stream's `exit_when`. `references/d16-collections.md` says how to verify an entry, the gate per collection and the apply verbs. On this repository it lists 9 of 38 collections (2026-12-17); 7 are `knowledge-log` session logs with entries 93 to 121 days old. Released in `codescout-companion` 1.27.6 (`e4f610d6`, local). The collection-level sweep that closed 52 entries on 2026-12-17 was done by hand with the same method.

## Fix provenance

The fix commit is in the repository claude-plugins, so `box bugs provenance` cannot read it; the pair below was written by hand (`git show 664fa59d | git patch-id --stable` in that repository).

- **SHA:** 664fa59d657aa1bf0137068ba96defdf2417a7c7 (main)
- **patch-id:** 317eadb606d408f18417d944c93ff51cdfcad310

## Closed

D16 landed and released in codescout-companion 1.27.6. See the Fix section; the live sweep is the open check, kept in unverified.
