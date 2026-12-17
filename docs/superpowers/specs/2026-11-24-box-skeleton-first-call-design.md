---
anchors:
- src/cli/boxes/skeleton.rs#is_bare_view sha256:9bc1f194c8c8dbd44f3622fac66ad6610143ba5e13274c048dcea2c0bb706742
- src/cli/boxes/skeleton.rs#make_index sha256:a97244a1cddf8e678ebc752d94d0eb21fa1b8f99e0214c9c85d54be82ad2ed53
- src/cli/boxes/skeleton.rs#ensure_with sha256:ebe9bf0517e95f7f285bef64143eb5ca351fa6bedde2967c3910c8960e010fd5
---

# The box skeleton is made by the first `codescout box` call

Date: 2026-11-24. Status: proposed, waits for the operator's approval.
Bug: `docs/boxes/quality/bugs/2026-11-24-release-gap-a-repository-that-adopts-boxes-cannot-get.md`.

## Intent

A repository that starts to use boxes has no root index (`.codescout/harness.md`) and no root ledger (`runtime`).
`codescout box` then prints `The root index .codescout/harness.md is missing.` and `runtime: none`, and `codescout box check` answers NOT DONE.
Nothing in codescout creates either part. It was seen in claude-plugins and in mirela/backend-kotlin.

The first `codescout box` call of a repository checks the skeleton and makes what is missing. A new repository is complete after one call.

## Goals, non-goals, anti-goals

Goals:
- After the first bare `codescout box` call, a second one reports neither the index nor the root ledger as missing.
- The call says in one line what it made, and prints the commit line.

Non-goals:
- Migration of an old layout or an old index. The report of `box check` stays as it is (the operator: too early).
- A new verb, mode, flag, template or guide.
- A key-less core verb (`codescout box add ...`) that makes the skeleton: it keeps its refusal, which names the command that makes the ledger.

Anti-goals:
- The call never overwrites a file, never commits, never edits `.gitignore`, and never fails a view because the skeleton could not be made.

## Approaches

1. **A step before the call, in `run` (`src/cli/boxes/mod.rs`), beside `pending::sweep`. Chosen.** One place, one trigger, nothing for the agent to learn.
2. A verb `codescout box init`. Rejected: a second step to know and to run. Law 1 and law 2.
3. The skeleton in onboarding. Rejected by the operator: a repository that adopted boxes before this change is never onboarded again.

## Design

Trigger: a call with no key and no verb (the root view), in the repository of the call (`--project` included). No other call runs the step.

The step looks at two things and makes what is missing:
- **The index.** If `.codescout/harness.md` does not exist, write a built-in text (`include_str!`, one file beside the built-in templates) with `create_new`. An existing file, old or not, is never touched.
- **The root ledger.** If no root ledger exists, run the same `make` as `codescout box new runtime runtime --title Runtime`. The `doc` door, the key gate and the rules of a linked worktree apply as for any make.

Answer: the lines follow the view as the sweep lines do (`pending::attach`): `skeleton: made <paths>`, then the commit lines. The step runs before the view is built, so the view shows the made skeleton. The JSON view carries the lines in a `skeleton` array.

In a linked worktree the step makes nothing, and one line names the main checkout (a box write is refused there, and the main checkout holds the skeleton of the repository).

When a part cannot be made for another reason (a read-only checkout, a refusal of the door), the view still prints. A line names the part and the reason, and the old line (`... is missing`, `runtime: none; make it with: ...`) stays.

Ignored paths: when `git check-ignore` says a made path is ignored, a line names it and the line to add to `.gitignore`, `!/<path>`. When the folder of the path is ignored itself, git cannot re-include the path, so the line says so and gives `git add -f -- <path>` instead. The step does not edit `.gitignore`: it is the user's file.

The built-in index is short, about 2 KB: what the harness is, what is committed and what is regenerable, how to make a box (`codescout box new`), where a verb and its test go, and a pointer to `codescout box help` for the verbs. The long reference stays in the card.

Two calls at once: the second finds the file or the ledger already made (`create_new` and `check_box_is_free` refuse) and says nothing. When the write lock of the first call refuses the second one's make of the ledger, the second waits up to `LEDGER_WAIT` (10 s) for the ledger to appear and then says nothing; if none appears it prints the refusal line.

## Costs against the IRON LAW

- Law 3 (known patterns). A view that writes is not what git or the shell teach. The nearest pattern is a tool that makes its own cache folder on first run. The cost is accepted by the operator (2026-11-24). It stays small because the step writes only when a part is missing, only on the bare call, and commits nothing.
- Law 4 (tokens). One line on the first call, none after.
- Laws 1, 2, 5 and 6 gain: no step for the agent, no second call, and the call does what the agent meant.

## Tests

In `tests/cli_box.rs`, with a mutation probe for each guard:
- An empty git repository: the bare call makes both parts, prints the one line and the commit line; a second call prints neither.
- An existing index (any text) is untouched.
- A repository with one box and no root ledger gets the ledger only.
- A linked worktree: exit 0, the view, one line that names the main checkout, no file made.
- `.gitignore` with `/.codescout/*`: the line with `!/.codescout/harness.md` prints, `.gitignore` is unchanged.
- `help`, `new`, `add` and `check` make nothing.
- `--json` carries the facts.
- Existing tests that expect `is missing` or `runtime: none` move to the refusal case.

## Left to the builder

The file name of the built-in index, the exact wording of the lines, and whether the step shares code with `make` or calls `make_run` with synthesized `BoxArgs`.

## Calls I made (the operator may change them)

- The built-in index is short and generic, not a copy of the codescout one.
- The step prints the `.gitignore` lines and does not edit the file.
- A key-less core verb keeps its refusal.
