# The sprint box: a log for one plan's implementation

A heavy plan, run with subagents over many tasks, produces details that are true for a short time: a choice made in task 3, a deviation from the plan, a rule the change must keep, a thing the code taught. The `sprint` box holds them side by side while the plan runs. Agents read it most; a person may read it later. When the plan ends, what must last moves to a box that lasts, and `end` ends the sprint. Design: [spec](../superpowers/specs/2026-11-24-sprint-box-design.md).

## The method

1. **Start.** The controller makes the box when the plan starts:
   `codescout box new sprint <plan-slug> --title "<plan title>"`, then runs the two git lines it prints.
2. **During.** Each subagent brief names the box address `<box>/<collection>` and says when to write. One call each: `codescout box <box>/<collection> add --kind <kind> --title "<title>" --text body -`.
   - `decision`: you chose between ways. Give the reason, a `**Scope:**` line and an `**Unanchored:** <why>` line.
   - `note`: a deviation from the plan, or a detail true only while the plan runs.
   - `invariant`: a rule the change must keep.
   - `lesson`: the code or a tool taught you something.
   - `residual`: work this plan leaves undone.
   - `bug`: a defect found on the way.
   Write more than you think you need. The sweep decides what lasts.
3. **End.** The last task of every plan reads: run `codescout box <box>/<collection> sweep`, run each command it prints, then run `codescout box <box>/<collection> end` and its git line. `end` also removes the state folder `.codescout/box/state/<box>/<collection>`; the verb stays in the collection's `scripts/`. `end` refuses while an entry is open, so nothing is dropped by forgetting.

## What stays as it was

`recon` is unchanged. Frictions and wins about a tool or a plan drift still go to `recon`; the sprint holds plan-local detail. If you want them in the sprint too, the change belongs in the `reconnaissance` skill of the `claude-plugins` repository.

## Where each kind ends

| kind | ends as | command `sweep` prints |
|---|---|---|
| `decision` | `promoted` to `adr` | `promote <entry> --to adr --kind decision` |
| `invariant` | `promoted` to `laws` | `promote <entry> --to laws --kind law` |
| `lesson` | `promoted` to `laws` (kind `gotcha`) | `promote <entry> --to laws --kind gotcha` |
| `residual` | `promoted` to `residuals` | `promote <entry> --to residuals --kind residual` |
| `bug` | `promoted` to `bugs` | `promote <entry> --to bugs --kind bug` |
| `note` | `done` | `close <entry> done` |

The table lives in `.codescout/box/templates/sprint/scripts/sweep.py` (`COMMANDS`); a new destination is one line there.

`sweep` also prints what `end` will refuse, after the open entries. `stuck` is an entry whose status the readme does not declare (a hand edit such as `blocked`): close it with the `close` line it prints. `unjudged` is a file the core cannot read as an entry: fix or remove the file. With no open entry and one of these, the first line is `nothing open in <box>, but end will refuse:`. `sweep` takes no argument and refuses one.

## What the destinations accept

Checked on 2026-11-24: each command that `sweep` prints was run against a clone of this repository, one entry of each kind. All six were accepted, and each printed the `git add` and `git commit` lines to run. Notes:

- A `promote` to `adr`, `residuals` or `bugs` files the entry with the title of the source, so its key gets the suffix `-from-plan-y` (the box key) and the verb says so; `edit` changes the title.
- `promote --to-file` writes no target: it checks that the file exists and records its path, and no text moves (`src/cli/boxes/promote.rs`). A lesson therefore goes to `laws` as a `gotcha`, a box entry that holds the text.
- `promote` passes no fields, and `residuals` and `bugs` accepted that, and `box residuals check` and `box bugs check` reported nothing about the promoted entries (both report findings of the base that this work did not touch).
- `box adr check` flagged the promoted `decision`: F5 (no `**Scope:**` line) and F2 (no anchors and no `**Unanchored:**` line). A sprint `decision` therefore carries both lines in its body from the start; the readme of the template says so.

## In a linked worktree

Give every box command `--project <main>` (the first line of `git worktree list`), as for `recon`: `codescout box --project <main> <box>/<collection> sweep`. The verb reads that project, not the folder it was started in.

## After `end`

`end` writes `ended:` into the readme and removes the state folder `.codescout/box/state/<box>/<collection>`, so the root view has no `box missing` line for the sprint. The verb and its test stay in the collection's `scripts/`. The answer names the state folder on a `released:` line; the folder is self-ignoring and holds no tracked file, so the git line stages nothing for it.

A copy that git does not hold, or that has changes git does not hold, stays: `end` cannot restore it. The answer names it on a `left:` line. Commit or remove it by hand.

## Revisit when

If, over several plans, sprints are made and not ended, add a hook on `finishing-a-development-branch`. The count is the sprints made against the sprints ended (readmes with an `ended:` line).
