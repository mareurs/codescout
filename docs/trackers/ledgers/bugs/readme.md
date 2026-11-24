---
kind: collection
title: Bugs
commit: new-entries
entry_kinds:
- bug
fields:
  severity:
    type: enum
    values:
    - low
    - medium
    - high
  claimed_by:
    type: scalar
  unverified:
    type: scalar
  no_fix_commit:
    type: scalar
  last_observed:
    type: scalar
  related:
    type: list
hot_cap: 12
initial_status: open
key_style: dated
stale_after: 30d
statuses:
  open: open
  taken: open
  investigating: open
  zombie: open
  fixed: terminal
  mitigated: terminal
  wontfix: terminal
  superseded: terminal
template: issues
anchored_kinds: ["bug"]
---

# Bugs

The bugs of this repository. One entry per bug. An entry ends as `fixed`, `mitigated`, `wontfix` or `superseded`.

## When to open a bug

- The user asks to log it, or it blocks the current task.
- You notice a bug that you will not fix in this session.
- A fixed bug whose investigation is worth keeping.
- Not here: a typo (the commit message is enough), a feature idea, a dislike.

## Statuses

- `open`: logged, not started. `taken`: a live session holds it; set `claimed_by` to its session id.
- `investigating`: worked, no live owner. `zombie`: not seen again, cause unconfirmed; set `last_observed`.
- `fixed`: cause removed, regression test, verified. `mitigated`: workaround only.
- `wontfix`: the entry says why. `superseded`: another entry covers it.

## How to add

Search first: `codescout box bugs find "<words>"`. Then `codescout box bugs add --title "..." --anchor <path>`, and fill the sections of the template below. Anchor the bug at the file it is about (`--anchor <path>` or `--anchor <path>#<symbol>`, repeatable): a call that names that file shows the bug's title once per agent. Name the file the bug lives in, not a tool it ran through. Bugs filed before 2026-11-22 are files in `docs/issues/`; `codescout doc find --kind bug` lists them, not the entries of this box.

## Before you work a bug

Reproduce the bug on `HEAD` before you read its **Fix** as guidance: the cause, scope and counts of a filing are hypotheses to re-derive. A regression test that cites a bug id in its name or doc comment pins the current behavior as intended; close the entry `wontfix` and name that test.

## How an entry ends

A `fixed` or `mitigated` entry needs a `## Fix provenance` section with two bullets: `- **SHA:** <sha> (<branch>)` and `- **patch-id:** <id>` (`codescout box bugs provenance <entry> <sha>` writes both). With no commit at all, set `no_fix_commit` to the reason. Set `unverified` to what is not established; discharge it with CLEARED, REFUTED, RESOLVED or WITHDRAWN as its first word.

## Entry template

**Summary:** what is broken, and who is affected.

**Symptom:** the exact observed behavior, verbatim.

**Reproduction:** copy-pasteable steps, with the output of `git rev-parse HEAD`.

**Root cause:** the mechanism, with `path:line`. Add one line for what measured it.

**Evidence:** quoted output, with its source.

**Fix:** where the change lives. A workaround stays `mitigated`.

**Tests added:** the regression test and its `path:line`, or why there is none.

**Resume:** the next concrete action.
