---
kind: collection
title: Bugs
lifetime: ledger
commit: new-entries
entry_kinds:
- bug
fields:
  severity:
    type: enum
    values:
    - high
    - medium
    - low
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
hints:
  landed: verify
  zombie: reproduce first
hot_cap: 12
initial_status: open
key_style: dated
rank:
- severity
sink:
- zombie
stale_after: 30d
statuses:
  open: open
  taken: open
  investigating: open
  landed: open
  zombie: open
  fixed: terminal
  mitigated: terminal
  wontfix: terminal
  superseded: terminal
template: issues
anchored_kinds: ["bug"]
shared_anchor_kinds: ["bug"]
---

# Bugs

One entry per bug.

## When to open a bug

When the user asks, it blocks the current task, you will not fix it this session, or a fixed bug's investigation is worth keeping. Not here: a typo (the commit message is enough), a feature idea, a dislike.

## Statuses

- `open`: logged. `taken`: a live session holds it (set `claimed_by` to its id). `investigating`: no live owner.
- `landed`: fix commit in, not verified.
- `zombie`: not seen again, cause unconfirmed (set `last_observed`).
- Terminal: `fixed`: cause removed, regression test, verified. `mitigated`: workaround only. `wontfix`: the entry says why. `superseded`: another entry covers it.

## How to add

Search first: `codescout box bugs find "<words>"`. Then `codescout box bugs add --title "..." --anchor <path>` and fill the template below. Anchor at the file the bug is about, not a tool it ran through (`--anchor <path>` or `<path>#<symbol>`, repeatable): a call that names that file shows the bug's title once per agent. Several bugs may anchor one file: the add prints the others as `related:`.

## Before you work a bug

Reproduce it on `HEAD` before you read its **Fix**: the cause, scope and counts of a filing are hypotheses. A regression test that cites a bug id in its name or doc comment pins the current behavior as intended: close the entry `wontfix` and name that test.

## How an entry ends

A `fixed` or `mitigated` entry needs `## Fix provenance` with `- **SHA:** <sha> (<branch>)` and `- **patch-id:** <id>`; `codescout box bugs provenance <entry> <sha>` writes both. With no commit, set `no_fix_commit` to the reason. Set `unverified` to what is not established; discharge it with CLEARED, REFUTED, RESOLVED or WITHDRAWN as its first word.

## Entry template

Sections: **Summary** (what is broken, who is affected), **Symptom** (verbatim), **Reproduction** (steps and `git rev-parse HEAD`), **Root cause** (`path:line`, and what measured it), **Evidence** (quoted, with its source), **Fix** (a workaround stays `mitigated`), **Tests added** (`path:line`, or why none), **Resume** (the next action).
