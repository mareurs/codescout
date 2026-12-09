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
    - med
    - low
    required: true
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

When the user asks, it blocks the current task, you will not fix it this session, or a fixed bug's investigation is worth keeping. Not here: a typo, a feature idea, a dislike.

## Statuses

- `open`: logged. `taken`: a live session holds it (set `claimed_by` to its id). `investigating`: no live owner.
- `landed`: fix commit in, not verified.
- `zombie`: not seen again, cause unconfirmed (set `last_observed`).
- Terminal: `fixed`: cause removed, regression test, verified. `mitigated`: workaround only. `wontfix`: the entry says why. `superseded`: another entry covers it.

## How to add

Search first with `codescout box quality/bugs find "<words>"`. Write the report using the sections below and file it in one call.

```sh
codescout box quality/bugs add --kind bug --title "Describe the bug" \
  --severity med --anchor src/parser.rs --text body bug-report.md
```

Use `--text body -` to read the report from stdin. Choose `high`, `med`, or `low` for `--severity`. Point `--anchor` at the committed file or `path#symbol` the report concerns. Repeat the flag for additional targets. A call that names an anchored file shows the bug's title once per agent.

## Before you work a bug

Reproduce it on `HEAD` before you read its **Fix**: the cause, scope and counts of a filing are hypotheses. A regression test that cites a bug id in its name or doc comment pins the current behavior as intended: close the entry `wontfix` and name that test.

## Before you send a bug to an agent in a worktree

A worktree's status edits reach others only at the merge. Before you dispatch an agent into one:

1. In main: `codescout box bugs edit <entry> --status taken`, `claimed_by` = the working session.
2. Commit that file at once.
3. Then create the worktree. Brief: "Already `taken`; set `landed` with the fix."

## How an entry ends

A `fixed` or `mitigated` entry needs `## Fix provenance` with `- **SHA:** <sha> (<branch>)` and `- **patch-id:** <id>`; `codescout box bugs provenance <entry> <sha>` writes both. With no commit, set `no_fix_commit` to the reason. Set `unverified` to what is not established; discharge it with CLEARED, REFUTED, RESOLVED or WITHDRAWN as its first word.

## Entry template

Sections: **Summary** (what is broken, who is affected), **Symptom** (verbatim), **Reproduction** (steps and `git rev-parse HEAD`), **Root cause** (`path:line`, and what measured it), **Evidence** (quoted, with its source), **Fix**, **Tests added** (`path:line`, or why none), **Resume** (the next action).
