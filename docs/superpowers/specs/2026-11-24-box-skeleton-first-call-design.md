---
anchors:
- src/cli/boxes/skeleton.rs#is_bare_view sha256:9bc1f194c8c8dbd44f3622fac66ad6610143ba5e13274c048dcea2c0bb706742
- src/cli/boxes/skeleton.rs#make_index sha256:a97244a1cddf8e678ebc752d94d0eb21fa1b8f99e0214c9c85d54be82ad2ed53
- src/cli/boxes/skeleton.rs#ensure_with sha256:5954681486b78b602d0d3485c12729b2fdaadb41fe571561b2caa511dcd64db3
- src/cli/boxes/skeleton.rs#before_first_add sha256:b2d1e82b855bd37103d192ad8e258b2c5324402884e9adc805f040c12232f20a
- src/cli/boxes/skeleton.rs#after_a_write sha256:f0efa243421077c3ff9bcab98680b82f07c0b5d8fdfafc52f46b38c51414bf4b
---

# The box skeleton is made by the first box write

Date: 2026-11-24. Status: built, and amended on 2026-12-30: the trigger is the first write, not the first bare call. The section "Amendment 2026-12-30" is what holds; where the text below it differs, that text is history.
Bug: `docs/boxes/quality/bugs/2026-11-24-release-gap-a-repository-that-adopts-boxes-cannot-get.md`.

## Amendment 2026-12-30: the first write makes the skeleton

Decided by the operator on 2026-12-30 (Option B). Reason: `docs/boxes/quality/frictions/2026-12-29-a-bare-codescout-box-call-writes-files-into-a-repository.md`. Agents that were told to change nothing ran a bare `codescout box` to look for notes, and the call wrote files into the repository.

**A read makes nothing.** A bare `codescout box`, as text or with `--json`, writes no `.codescout/harness.md`, no `docs/boxes/` and no line of `.gitignore`. The text view names what is missing and the command that makes it. In a repository with neither `docs/boxes/` nor `.codescout/`, `--json` keeps its `not_shown` object and exit 2, a contract of its readers (`tests/oss_boundary_contracts.rs`), and its reason names the same commands. The `changes` baseline is taken only where `docs/boxes/` exists, so a bare call in a fresh repository leaves no file at all.

**The first write makes what is missing, in the same call.** Two calls count: a key-less `codescout box add`, and `codescout box new`.

- `add` files in the root ledger, so the skeleton is made before the entry is filed (`before_first_add`).
- `box new`, and an `add` that lacks only the index, make the skeleton after they succeed (`after_a_write`). So `codescout box new runtime` makes its own ledger, and the step then adds the index only.

**A refused call leaves nothing.** The core card says of exit 2: "refused, 0 written". So the checks of a first `add` come before the make, in this order:

1. A linked worktree is refused, with the same `add` for the main checkout (`--project <main>`).
2. A repository whose opt-in git cannot read is refused with git's class and code. One that has not opted in to the derived index is not refused: see "`.gitignore`" below.
3. The entry is read and rendered against the schema that the ledger will have (`first_add_refusal`). The root ledger has no default kind, so an `add` with no `--kind` is refused here.

The check is never stricter than the ledger. What needs the files of the repository or of the box is refused after the make: a `--rel` target, a key that another document holds, a file contract or a missing entry template of a repository template. That call exits 1 ("failed after write"), and its answer holds the refusal and the `skeleton:` lines with their commit commands.

The ledger is made before the index, and the index only beside a ledger that is there. A make that fails gives `NOT DONE — the root ledger was not made: <reason>` and leaves no index. When it wrote the box readme first, the exit code is 1 and the lines name that file.

**A linked worktree.** `box new` works there, for a box of the branch. It makes no skeleton. One line names `codescout box --project <main> new runtime --title Runtime` when neither checkout has the ledger; there is no line for a missing index, which the next write in the main checkout makes. The root view there names only commands that work there. A worktree of a bare repository has no main checkout, so it is told to make its own ledger with `codescout box new runtime --title Runtime`.

**`.gitignore`.** `make_box` adds at most two lines, and the answer and its commit lines name them. It never adds a line that un-ignores a made path; it prints that line, or `git add -f`.

- `/.codescout/derived.db*`, the opt-in to the derived index, before its first write, when the repository has not opted in (operator, 2026-12-30). The line counts from the root `.gitignore` of the checkout, before its commit, so one call is enough. The line, the readmes and the undo are one step under the project write lock: a make that the door refuses takes the line out again, and a second make at the same time waits and then finds the line. When the box readme was written before the refusal, the line stays, and the reason says so. A line that stands in the checkout and has no commit yet goes into the commit lines too. A `.gitignore` that is a link gets no line, because git does not read it, and the door refuses the write with the line to add.
- `.hidden/`, after the write, when git does not ignore that folder.

A write to a box that exists (`add`, `edit`, `close`, `now`) adds no opt-in line: in a repository without it the write is refused, with the line to add.

**The lock files.** They are local to a machine, so a box call adds no line of `.gitignore` for them. The write lock of the CLI adds them to `<git-common-dir>/info/exclude`, with the derived index and the other lines that a server start writes there (`crate::memory::ignore_local_files`).

**Where the lines go.** They are the last lines of the answer of the write, on stdout. With `--json` they are the array `skeleton` of its object. The array `skeleton_files` beside it names the files the step made, for a script that commits them or removes them.

## Intent

A repository that starts to use boxes has no root index (`.codescout/harness.md`) and no root ledger (`runtime`).
`codescout box` then prints `The root index .codescout/harness.md is missing.` and `runtime: none`, and `codescout box check` answers NOT DONE.
Nothing in codescout creates either part. It was seen in claude-plugins and in edproj/edproj-backend.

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
