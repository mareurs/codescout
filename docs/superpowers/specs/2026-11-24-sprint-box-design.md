---
anchors:
- '.codescout/box/templates/sprint/scripts/sweep.py#sweep_lines sha256:29be4493e7b686352814e53dae3bb000f162e7336a7b3ee86770d5509ee1e533'
---

# The `sprint` box: a log for one plan's implementation

Status: draft, awaiting approval. Size: a small change (one template, one verb, one convention).

## Intent

A heavy plan, run with subagents over many tasks, produces details that are true for a short time: a choice made in task 3, a deviation from the plan, a thing found in the code, an open end. Today these live in subagent reports and in the controller's context, and are lost when the session ends. The `sprint` box holds them side by side while the plan runs. Agents read it most; a person may read it later to see what was done. When the plan ends, what must last is moved to the boxes that last, and the sprint is archived whole.

## Goals

- One box per plan, made when the plan starts, archived when it ends.
- Writing is cheap and encouraged: a subagent files a note in one call.
- The end of the plan forces the cleanup: `end` refuses while an entry is open, so nothing is dropped by forgetting.
- One call at the end answers "what is left to place, and where": the `sweep` verb.

## Non-goals

- No hook on the `Skill` tool, and no change to `superpowers` skills. They belong to other plugins, and the name of a skill and the harness (Claude Code or Codex) are not ours to rely on.
- No automatic promotion. `sweep` suggests; the agent runs `promote`.
- No change to the `recon` box or the `reconnaissance` skill (see "Open for you").

## Anti-goals

- A sprint that keeps notes alive after it is archived: it would become a second ledger.
- A `sweep` that writes. It reads and prints; every write goes through the existing core verbs.

## Constraints

- A template is a folder: `readme.md`, verbs, and a test for each verb. A built-in template has no verb today, and its destinations here (`adr`, `laws`, `residuals`, `bugs`) are boxes of this repository, so `sprint` is a repository template at `.codescout/box/templates/sprint/`. `key-space.toml` already excludes `.codescout/box/templates`.
- A verb writes only through the door `codescout.doc.*` and has a test that loads it by path with a fake `codescout` module (`.codescout/harness.md`, "Add a verb").
- `promote` needs the readme of the destination to declare `promoted: terminal`.

## Approaches considered

- **A. Template and convention only.** No code. Nothing reminds the agent to clean up. Rejected: it is the failure we want to remove.
- **B. A plus a `sweep` verb in the template. Picked.** One call lists what is open and what to run for each entry. The trigger is a final task in the plan, so it needs no hook.
- **C. B plus a hook on `finishing-a-development-branch`.** Depends on another plugin's skill name and on the harness. Kept as a later step; see "Revisit when".

## Design

Template `sprint`: a stream (`lifetime: stream`, `singleton: false`, `exit_when: every entry is terminal`), made by `codescout box new sprint <plan-slug> --title "<plan title>"`.

Entry kinds and where each ends:

| kind | holds | ends as |
|---|---|---|
| `note` | a detail true only during the sprint | `done` |
| `decision` | a choice with its reason | `promoted` to `adr` |
| `invariant` | a rule the change must keep | `promoted` to `laws` (kind `law`) |
| `lesson` | something learned about the code or the tools | `promoted` to `laws` (kind `gotcha`); `--to-file` writes no target, so no text would move |
| `residual` | work this plan leaves undone | `promoted` to `residuals` |
| `bug` | a defect found on the way | `promoted` to `bugs` |

Statuses: `open`, and the terminal `done`, `promoted`, `dropped`, as in `worklog`.

Verb `sweep` (`codescout box <key> sweep`): prints the open entries grouped by kind, one line each with its title and the command to run (`promote <entry> --to <box>`, or `close <entry> done` for a `note`). When nothing is open it prints the `end` line; `end` itself prints the git lines. It writes nothing. The kind-to-destination table sits at the top of the verb, so a new destination is one line.

Convention (a short page under `docs/conventions/`, one line pointing to it from the place that tells a controller how to run a plan): the controller makes the sprint at the start; each subagent brief names the key and says when to write (a decision, a deviation, a finding); the last task of the plan is "run `sweep`, run what it prints, then `end`".

## Change scenarios this absorbs

- A plan ends: its sprint is archived whole and no other plan's notes move.
- A new durable box appears: one line in the table of `sweep`.

## Tests

- The verb test: kinds map to the right destination; a `note` gets `close ... done`; with nothing open the `end` line is printed; an unknown kind is listed with no suggestion, not dropped.
- A test that `box new sprint <key>` from the template folder makes a box whose readme parses.
- Mutation: change one destination in the table; a test must fail.

## Revisit when

If, over several plans, sprints are made and not ended, add C (the hook). The count is: sprints made against sprints ended, from the archive.

## Open for you

During a sprint, the `reconnaissance` skill still files frictions and wins in `recon`. Two options: leave it (one place for cross-plan lessons, a second for plan-local detail), or route them into the sprint, which needs a change in the `claude-plugins` repository. My call for now: leave it. Say if you want the other.

## Left to the builder

The exact wording of the readme and the output format of `sweep`, and the name of the convention page.
