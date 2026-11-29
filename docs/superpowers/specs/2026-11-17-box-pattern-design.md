---
id: c0073a29db1053a4
kind: spec
status: active
title: 'Boxes: a folder that teaches its own use, with verbs run by `codescout py` (design)'
tags:
- ledgers
- lifecycle
- scripting
- cli
- harness
topic: box pattern for trackers
anchors:
- src/cli/boxes/commit.rs#commit_with sha256:14082c4d0e8990b7b323c04ff25b662fd139c20522409ecf87dacd028424c42d
- src/cli/boxes/commit.rs#refusal sha256:b6d2b4d9045eb087baff9fd4bf6cffd6a0b020fb5fcdfe2de9b33d363ea2d678
- src/cli/boxes/run_verb.rs#run_in_box sha256:39fe5cd1f78de062fc6a800b1df58d831466c2fc59beb0c4d1dc2584891ad3ec
- src/cli/boxes/run_verb.rs#make_state_dir sha256:81e38762c9bc3b11387b3f25db4c6c7f9d4c636407b5602be9f505e7a087ea78
- src/librarian/lifecycle/log.rs#LogItem sha256:2117113097013ae58e07dbb19a01f0f940025678a3f11c29673a5f63a6fe8884
---

# Boxes: a folder that teaches its own use, with verbs run by `codescout py` (design)

**Status:** approved by the operator on 2026-11-17, after one builder check. Nothing is built.
**Date:** 2026-11-17.
**Written by:** session `9ba5c9a4-0aa8-42a4-9b85-cb26912f6230` (`codescout-e9`, account `.claude`).

## Intent

Tracker and document management costs agents attention today. An agent must hold about 34 prose rules to write one entry, and most of them rest on attention alone (§ Evidence). The rules live in central files (`CLAUDE.md`, `docs/TAXONOMY.md`, guides), far from the data they govern, and those files lag the data.

The operator wants the care moved into the harness, through mechanisms:

- `CLAUDE.md` describes the system only: what a box is and how to open one.
- Each box teaches its own use. An agent that wants to give Albert feedback opens that box, reads how it works, which scripts it has and how information is saved, and is then "efficient, complete and as slim as possible" (operator).
- The harness gives the agent the state of the repository (hot views, operating-system facts) without being asked.
- The part that is specific to the harness is committed, so another user gets it with `git clone`. Regenerable parts (a venv, a cache) are not committed.

Two published patterns shape it. Both were read on 2026-11-17 through a summarising fetch, so re-read a page before quoting it.

- Anthropic, "Scaling Managed Agents" (`https://www.anthropic.com/research/managed-agents`): few stable interfaces, replaceable implementations behind them, and a durable log outside the components that get replaced. The article does not say how an agent discovers what an environment offers.
- Claude Code "code mode" (`https://code.claude.com/docs/en/code-mode`): one piece of code makes several tool calls and returns only the part the model must read. The page does not cover keeping or reusing a script. This design is not code mode. It is the same idea, generic, through the CLI, in any harness with a shell.

## A program, and this project

Rethinking every tracker is several projects. This document designs project 1 only.

| # | Project | Owner or status |
|---|---|---|
| 0 | The script runner `codescout py`, Tasks 5 to 7 and the merge into `experiments` | session `305b2f32` (Task 5 done, Task 6 in flight, 2026-11-17) |
| 1 | **This design:** the box contract, the entry log, the root box, the first verb in `albert-feedback` | not started |
| 2 | Session-start adapter in `../claude-plugins/codescout-companion`: print the root box's state | not designed |
| 3 | Maintenance that acts (archive terminal entries and similar), per box | not designed |
| 4+ | One family at a time becomes a box: bugs (`docs/issues/`), frictions, session logs, memories. `docs/TAXONOMY.md` shrinks as each moves | not designed |

The staged path follows the accepted decision in `docs/trackers/archive/tracker-management-redesign-2026-11-24.md` ([[tracker-management-redesign-2026-11-24:TMR-1]] to [[tracker-management-redesign-2026-11-24:TMR-7]] rejected a big-bang rewrite; line 108: triggers "matter more than new mechanism").

## Evidence

"Verified" means I read the line on 2026-11-17. "Sweep" means a read-only subagent reported it and I did not re-read it.

| Fact | Value | Source |
|---|---|---|
| Prose rules for writing a tracker entry or a bug file | about 34; 6 fully enforced by a mechanism, about 18 on attention alone | sweep, over `get_guide("tracker-conventions")`, `docs/TAXONOMY.md`, `docs/issues/_TEMPLATE.md` |
| Trackers missing from `docs/TAXONOMY.md` | 53 of 90 | sweep, [[tracker-hygiene-log:HY-32]] |
| Manual upkeep that decayed | `refresh_count=0` on 21 of 23 augmented trackers; 106 closed bugs not archived | verified, `docs/trackers/archive/tracker-management-redesign-2026-11-24.md:40` |
| Seeing the rule at the right moment | unanchored closings: 17% when the session saw the closing section, 42% when it did not | sweep, bug `2026-11-22-tracker-conventions-sections-that-a-write-needs-are-declared` |
| Wrong-route access to guarded files | 200 refusal rows; 25 followed by a shell read that bypasses the guard | sweep, [[2026-11-10-managed-artifact-refusals-lead-with-what-is-allowed-and-end:FR-8]] |
| `CLAUDE.md` size | 5,895 bytes of a 5,900-byte budget | verified, `wc -c`; `CLAUDE_MD_BYTE_BUDGET` in `src/prompts/mod.rs` |
| `doc` tool surface | 57,599 of 57,664 characters used | sweep, tools part 1 spec |
| Collection schema keys | a fixed array of 11 (`SCHEMA_KEYS`) | verified, `src/librarian/lifecycle/schema.rs:167` |
| Git-history cache | landed on `experiments` (plan E2): `src/librarian/derived/history.rs`, table `doc_history` | reply of session `71d13fb6`, 2026-11-17 |
| `cutover export` and status history | drops `status_change` events (`no_text_home`, `src/librarian/cutover/plan.rs:1229`); never reads `catalog_audit` | reply of session `e4a747a2`, 2026-11-17 |
| Old catalog on this machine | `status_change` events 3; `catalog_audit` rows 317,483 | same reply |
| `codescout py` and the environment | clears no variable (`src/cli/py/run.rs:161`); a `run_command` child has `CLAUDE_CODE_SESSION_ID` | reply of session `305b2f32`, 2026-11-17 |

## Goals

- **G1.** An agent learns how to use one box from that box alone: one command prints its index and its verbs.
- **G2.** A mechanical rule of a box is code in that box, not prose an agent must remember.
- **G3.** A rule changes with a commit, not with a release of the binary.
- **G4.** A squash merge or a PR loses no fact the system needs later.
- **G5.** The committed part of a box works for another user after `git clone`, with no rule added to that user's `.gitignore`.
- **G6.** No new MCP tool and no growth of the tool surface.
- **G7.** `CLAUDE.md` gains one short section about boxes and stays within its byte budget.

## Non-goals

- Migrating an existing family (bugs, frictions, session logs, memories). Projects 4+.
- Maintenance that acts on existing files (archive moves, status repairs). Project 3.
- The session-start hook change. Project 2, another repository.
- Removing any `doc` action from the MCP surface (the runner's own "project 2").
- A sandbox. A verb has the user's full rights, as the runner spec says.
- A box that is neither the root box nor a lifecycle collection. There are two concrete kinds; no general "kind: box" is designed.
- Backfilling the entry log from old catalog rows (operator decision 9).

## Anti-goals

The design fails, even if it runs, if:

- A verb writes a catalogued file itself. Every write goes through `codescout call doc` (the runner spec's anti-goal: no second write path).
- A hand-kept list can disagree with what it lists: a verb table in an index that names a script that is gone, or an entry list in an index (lifecycle spec, anti-goal 1).
- A fact the system needs later exists only in git history.
- A verb commits a file it did not create in that run, commits past a failed hook, or pushes.
- A guide or `CLAUDE.md` holds a rule that belongs to one box.
- Opening a box starts Python, touches the network or builds the venv.
- A regenerable file shows as untracked in `git status`.

## Constraints

- Committed files are the only store (identity spec, intent).
- `get_guide` text is repo-neutral: a test refuses a path only this checkout has.
- The eight lifecycle check names and `TABLE_COLUMNS` are pinned contracts (memory `tracker-lifecycle-parked-items`).
- This repository is a shared checkout with several live sessions. Same-file capture is still open (`issue-clusters:IC-10`; bug `e421be689a23ae2a`, status `mitigated`).
- A session that cannot publish must not commit (`docs/conventions/shared-checkout-commit-sequence.md`).
- The migration spec has "The migration writes a commit, or pushes" as an anti-goal. § Autonomy says why a narrow commit by a verb does not repeat that case.

## Approaches

1. **Rules in the binary, declared in the index.** The readme gets keys such as `dedupe_against` and `scrub`, and Rust implements each one. One validated implementation, no Python. Rejected: every rule needs a release, the keys grow into a configuration language, and a box's logic cannot live in the box (against G2 and G3).
2. **Scripts in the box, a thin dispatcher in the binary (chosen by the operator).** The binary keeps stable primitives. A verb is a committed Python script that belongs to the box.
3. **A skill per box in the companion plugin.** Rejected: the skill lives in another repository, does not come with `git clone`, serves one harness, and describes the box in a second place.

Dropped earlier: an MCP tool `box` (no room on the tool surface, G6).

## The design

### 1. What a box is

A box is a collection folder plus the code and the state that belong to it, joined by the box key. It has five parts.

| Part | Where | Committed? |
|---|---|---|
| Index | `readme.md` in the folder | yes |
| Entries (the durable log) | one file per entry, as the lifecycle layer writes them | yes |
| Verbs | `.codescout/scripts/<box-key>/<verb>.py` | yes |
| Tests of the verbs | beside the repository's other Python tests | yes |
| State that can be rebuilt (a cursor, a last-run stamp) | `.codescout/state/<box-key>/`, below a folder that ignores itself | no |

Two kinds of box exist:

- **A lifecycle collection.** `docs/trackers/ledgers/albert-feedback/` is the first. Its `readme.md` already holds the schema, the rules and the entry template.
- **The root box, `.codescout/`.** It has no entries. It has an index (`.codescout/harness.md`, see § 10 for the name), the root verbs (the `.py` files directly in `.codescout/scripts/`, the runner's kept-script folder; a subfolder there belongs to the box of that name), the committed memories (`.codescout/memories/`, unchanged) and the regenerable parts that exist today (the databases; the runner's Python environment is not among them, it lives outside every checkout under `<state dir>/codescout/venvs/<hash>/`).

Verbs and state do not live in the collection folder (operator decision 7). The lifecycle layer reports every non-markdown file there as `collection_invalid` (`place`, `src/librarian/lifecycle/layout.rs:108`), and reads a `.md` file in a subfolder as an entry. Keeping code and state under `.codescout/` leaves that layer unchanged, puts all executable code of the repository in one tree, and lets an archive move of a collection move data only.

`.codescout/state/` uses the pattern of `write_self_ignore` (`src/sqlite_vec_ext.rs:83`): a `.gitignore` that holds `*`, written when the folder is created. No box needs state in this project; the rule is stated so that the first one does it this way.

### 2. The index

The index holds what needs judgement and what cannot be computed:

- what the box is for and who reads it;
- the schema (the frontmatter the lifecycle layer already reads);
- the rules that need judgement (in `albert-feedback`: severity, one finding per entry);
- for the root box: what the harness is, what is committed and what is regenerable, how to add a verb.

The index does **not** list entries and does **not** list verbs. Both are rendered when the box is opened. A verb's name is its file stem, and its one-line description is the first line of the script's module docstring. The binary reads that line as text; it does not start Python.

One new schema key, `commit` (§ 6). `SCHEMA_KEYS` becomes 12 keys.

A rule moves out of the index only when a verb enforces it. The index then says what the verb does in one line, not how.

### 3. The contract: one command, three operations

Working name `codescout box`. The exact `clap` shape is the builder's choice. It is a CLI subcommand, like `codescout hot-view`.

| Call | Effect |
|---|---|
| `codescout box` | Open the root box: print its index, its state (§ 5) and its verbs. |
| `codescout box <key>` | Open a box: print the body of its index, its hot view, and its verbs with their one-line descriptions. |
| `codescout box <key> <verb> [args…]` | Run `.codescout/scripts/<key>/<verb>.py` through `codescout py`, with the arguments and stdin passed on. |
| `codescout box <key> check` | Report: the lifecycle findings for that collection, then the result of the box's `check.py` when it has one. |

Rules:

- `--project <dir>` and `--json` as on `codescout hot-view`.
- Opening is bounded. The index body is printed whole; the hot view obeys `hot_cap`; the verb list is one line per verb.
- Exit codes follow `codescout hot-view` (`src/cli/hot_view.rs`): 0 means shown, 2 with a `NOT SHOWN — <reason>` line means not shown. A verb's own exit code passes through. A verb that refuses prints `NOT DONE — <reason>` and exits 2. Exit 70 stays the runner's failure code.
- `check` covers one collection folder. Its output names that scope, because a check over one folder cannot see a cited target in another folder (the trap recorded for the hot view). `check` is a reserved verb name.
- A box is two folders joined by its key, so opening the root reports a folder under `.codescout/scripts/` or `.codescout/state/` whose box does not exist.
- The verb gets its box through the environment (the box key and the box folder). The helper module exposes them, so a script never computes its own location.

### 4. Verbs

A verb is a Python script that the runner executes. Its contract:

- Input: arguments and, for structured input, one JSON object on stdin.
- Output: a short result for the agent. Intermediate data stays in the script.
- Writes: only through the helper module (`codescout call doc`). A verb never opens a catalogued file for writing.
- Refusal: `NOT DONE — <reason>` and exit 2, before any write.
- A verb has a test. A verb with no test does not ship (§ Testing).

The verb tells the dispatcher which files it created through a channel that is not its stdout (the builder picks it; the helper module hides it).

### 5. State

`codescout box` (the root) prints computed lines only. No line comes from a hand-kept file. First set (the builder may add or drop a line, and keeps it bounded):

- repository name, branch, head commit, count of dirty paths;
- the binary's version, and whether the Python environment matches its manifest (what `codescout py status` reports);
- the operating system;
- each box found, with its kind and its count of hot entries;
- the root verbs;
- the count of memory topics, with the call that lists them.

The command answers a query. Deciding to put that text into a session's context is the adapter's job (project 2), in line with the managed-agents split recorded in memory `research/managed-agents-interfaces-20261115`.

### 6. Autonomy and commits

Operator decision: a mechanism acts on what is deterministic and reversible in the working tree, and never pushes. What needs judgement is reported.

A verb may also commit, under a narrow rule. After a verb exits 0, the dispatcher commits **only if all of these hold**:

1. The box's index has `commit: new-entries`. Absent means never. A machine-local setting can forbid it for a whole checkout.
2. Every file in the commit was created by that run: it was not in the box folder before the verb started, and it is not in `HEAD`.
3. The commit is built from a private index that holds `HEAD` plus those files only, so no other session's staged or unstaged path can ride along (the private-index technique of `scripts/commit-mine.sh`). That script commits paths that are already staged in the shared index, so it needs no index repair. A new file is not staged, so the dispatcher also writes the committed entry into the shared index for each of those paths that `HEAD` holds. Without that step git reports a staged deletion plus an untracked file.
4. The repository's hooks run. A hook failure leaves the files in the working tree, reports the hook's output and exits non-zero. There is no `--no-verify`.
5. Nothing is pushed.

After the commit, `git status` shows those paths clean and no other index entry has changed.

When a condition fails, the dispatcher does not commit. It prints the files written, so the session commits them itself.

Why this differs from the migration, which must not commit: the migration needs a human review before the commit, restores hundreds of files on a red check, and rewrites existing files. A new entry is one small validated file that no other session can have a hunk in. Same-file capture cannot occur on a file that did not exist. The risk that stays is publication: any peer's push carries the commit. The hold check covers it when the verb's shell has the session identity; a `codescout py` child inherits it (§ Evidence).

A status change, an archive move and any other edit of an existing file are **not** committed by a verb in this project.

### 7. The entry log: the file is the record

Operator decision: **the file is the record, a commit is transport.**

The lifecycle write path keeps a `log` list in an entry's frontmatter (operator decision 8):

```yaml
status: known
status_since: 2026-11-19
log:
- 2026-11-17 open created codescout:9ba5c9a4-…
- 2026-11-19 open -> known codescout:71d13fb6-…
- 2026-12-02 known confirmed codescout:…
```

- One item when the entry is created (`new_entry`), and one item each time `status_since` is set (`apply_status` in `src/librarian/lifecycle/write.rs`), which includes a re-confirmation of the same status.
- An item holds the date, the status or the transition, and the actor. The actor is the string the audit trail uses today: `resolve_actor` (`src/librarian/catalog/audit/mod.rs:346`) returns `codescout:<session-id>`, or `codescout:anonymous` when no harness id is set. It never returns `unknown`. `apply_status`, `update_entry` and `new_entry` are pure and take no actor today, so each gains one argument.
- `log` is a reserved frontmatter name. `RESERVED` (`src/librarian/lifecycle/entry.rs:20`) gains a seventh name and `parse_entry` reads it. Without that, `validate_entry` reports the key as `FieldUndeclared`. A collection cannot declare a field named `log`.
- The Rust write path writes the item in the same frontmatter edit as the status. So the MCP `doc` tool and `codescout call doc` both produce it, and no verb formats it.
- `log` is not a table column. `TABLE_COLUMNS` is a pinned contract and does not change.
- An item carries no `[[key]]` citation, because `link_scan` reads bodies and never frontmatter. A relation stays a labelled line in the body.
- The tracker migration calls `render_entry` with historical dates (`src/librarian/tracker_migration/plan.rs:667`). A migrated entry gets no item: `new_entry` adds the creation item, `render_entry` does not. *(My call, in line with "no backfill".)*
- An entry written before this change has no `log`. Its first later status change adds the list with that one item.
- A hand edit can still make the last item disagree with the status, so `codescout box <key> check` reports that entry. That report is not one of the eight pinned checks.

Why the frontmatter and not a `## Log` section in the body: only the lifecycle write path edits an entry's frontmatter. A body section can be removed on three paths: `patch.body` replaces the whole body, a status change with a body in one call writes the line and then overwrites it, and `body_edits` can edit the section. `entry_update` returns `Ok(None)` for a patch that changes no frontmatter (`src/librarian/tools/lifecycle_update.rs:107`), so those calls run the generic path unguarded. A removed log would look the same as an entry from before the change, so no check could report it.

Body edits are not logged. A squash loses their diffs, and that loss is accepted.

### 8. Amendment to the identity spec

`docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` § The store boundary gives three facts to git history. Two rows change:

| State | Committed home today | Committed home after this design |
|---|---|---|
| `status_change` events | "the frontmatter field, with git history as its log" | the frontmatter field, with the entry's `log` list as its log |
| Catalog audit trail | "git history with `Session-Id` trailers" | for a status change of an entry: the actor in the `log` item. For other writes: git history, as before |

Who does what: this project edits the two rows in the identity spec. Session `71d13fb6` applies the `created_at` ruling below to plan E4a rule R15 in its own branch. *(My call.)*

Consequences for work in flight:

- The derived index's `doc_history` stays a cache. Nothing may show `doc_history.status` or `doc_history.author` as the record.
- Plan E4a rule R15 takes `created_at` and `updated_at` from that cache. For a lifecycle entry, `created_at` should come from the frontmatter `created`. `updated_at` stays a labelled cache value, because body edits are not logged. *(My call; session `71d13fb6` asked for a ruling before its Tasks 5 and 6.)*
- `cutover export` keeps skipping `status_change` events, and old status history is not carried over (operator decision 9).

### 9. Teaching surface

- `CLAUDE.md` gets one section, "Boxes": a box is a folder that teaches its own use; run `codescout box` for the state and `codescout box <key>` before working in a box. The file has 5 bytes free, so the same commit trims at least as many bytes as it adds. The builder proposes the trim; the operator approves the text.
- The root index carries what a session must know about the harness of this repository.
- `codescout box --help` carries the reference.
- No new `get_guide` topic. The runner's `scripting` guide already teaches scripts.

### 10. The first two boxes

**Root, `.codescout/`.** The root index is a new file `.codescout/harness.md`, not `readme.md`. A `readme.md` takes its folder's name as its key (`key_of`, `src/librarian/identity/key.rs:127`), and `.codescout` is not a canonical key (`is_canonical_name`, `src/librarian/identity/repo_name.rs:26`, allows only `a-z`, `0-9` and `-`), so the key-space hook would refuse the commit. `.codescout/system-prompt.md` is the precedent for a named markdown file in that folder. The dispatcher knows the root index by this fixed name. *(My call.)* No root verb is required by this project.

**`docs/trackers/ledgers/albert-feedback/`.** One verb, `file`, at `.codescout/scripts/albert-feedback/file.py`:

- Input: one JSON object with the entry kind, the title, the declared fields and the body.
- It replaces the checkout root in the text with `<project>` and refuses when any other absolute path remains, naming the strings.
- It refuses when a live entry of the box has the same normalised title.
- It searches the open bugs and the frictions for near matches and returns at most three candidates in its result. It still files the entry. Deciding that a candidate is the same finding stays with the agent, which then sets the entry to `known`.
- It creates the entry through the door and prints the key.
- The index gets `commit: new-entries` *(my call, as the first trial of § 6)*.

The readme's rules for the duplicate search and the scrub shrink to one line each that names the verb.

Known gap: the MCP path `doc(create, collection=…)` stays open and does not run the verb's rules. The index tells the agent to use the verb. A rule that must hold on every path belongs in the Rust write path, not in a verb.

### 11. Safety and platforms

- A verb runs with the user's full rights. A user who clones a repository and runs `codescout box <key> <verb>` runs that repository's code. No extra prompt is added: the harness's permission prompt and code review are the gates. The root index and `--help` say so in one sentence.
- A permission rule that allows every `codescout box` call allows every script in the repository. The root index says so.
- Windows is not verified, as for the runner.

## Decision record

**Decision:** a box is a folder with an index, entries, verb scripts and regenerable state; one CLI command opens it, runs a verb through `codescout py`, and checks it; an entry carries its own log.
**Context:** about 34 prose rules per entry, central registries that lag, a tool surface with no room, a second user arriving through git, and squash merges that erase what git history was trusted to keep.
**Alternatives considered:** rules declared in the index and implemented in Rust (a release per rule); a skill per box (another repository, one harness); an MCP tool (no surface); git notes or separate refs for history (bound to commits a squash deletes, not cloned by default); a ban on squash (not enforceable for another user).
**Consequences:**
- now easier: changing a rule (one commit); teaching a box (it is in the box); surviving a squash; adding a harness (the CLI is neutral).
- now harder: verb scripts are code that needs tests and review; two languages touch the ledgers; an entry's status and its `log` can disagree after a hand edit; a box is two folders joined by its key; a cloned repository's scripts run with full rights.
**Change scenarios absorbed:** a box's rule changes (one script changes); a second harness is added (no change in the box); a user merges by squash (no fact is lost); a family migrates (it gains an index and verbs, the contract does not change); a verb is rewritten in another way (the index and `CLAUDE.md` do not change).
**Revisit when:** verbs repeat the same logic in three boxes (extract it into the helper module); a verb's rule is needed on the MCP path too (move it into the Rust write path); the runner is not adopted (the usage measurement of the runner's Task 7).
**Confidence:** medium. Not verified: the items in § To verify.

## Operator decisions (2026-11-17)

1. `CLAUDE.md` describes the system; each box's index teaches the box.
2. Think of the whole tracker system, deliver in stages.
3. Autonomy: act on deterministic, reversible things in the working tree; a verb may commit new entries under the narrow rule of § 6; no push.
4. The file is the record, a commit is transport; an entry carries its own log.
5. Approach 2: scripts that belong to the box, a thin dispatcher in the binary.
6. The audience is no longer "only us" (the positioning of 2026-11-15): another user must benefit after `git clone`. *(Stated by me as superseded; the operator did not object.)*
7. Verbs live at `.codescout/scripts/<box-key>/` and regenerable state at `.codescout/state/<box-key>/`, not in the collection folder. The lifecycle layer does not change. *(After the builder check.)*
8. The entry log is a `log` list in the frontmatter, not a body section. *(After the builder check.)*
9. Old status history is not carried over. `cutover export` keeps skipping `status_change` events and does not read `catalog_audit`. The committed shards under `.codescout/audit/` stay as the archive of the old trail. *(The operator answered "(b) for all three"; this item had one recommendation, and I read the answer as accepting it. Not verified: how much of `catalog_audit` the shards hold.)*

## The calls I made (the operator can reject any of them)

1. A box is the root box or a lifecycle collection. No general box kind.
2. Verbs are found by listing the box's script folder; the index never lists them.
3. The dispatcher commits, not the verb.
4. The commit switch is a readme key, `commit: new-entries`, with a machine-local veto.
5. The log item is written by the Rust write path, on every change of `status_since`, with the audit actor string.
6. No backfill of old entries' logs.
7. `created_at` of an entry comes from its frontmatter; `updated_at` stays a cache value.
8. `check` only reports in this project.
9. `albert-feedback` gets one verb, `file`, and is the first box with `commit: new-entries`.
10. No extra trust prompt for a cloned repository's verbs.
11. No new `get_guide` topic.
12. Project 1 waits for the runner's merge into `experiments`.
13. The root index is `.codescout/harness.md`.
14. A migrated entry gets no log line.
15. This project edits the identity spec's two rows; the E4a session changes R15.

## Open for the operator

1. **The trim in `CLAUDE.md`** that pays for the "Boxes" section. The plan proposes the text and the trim together, because the size of the trim depends on the final text.

## Testing requirements

At least one test per anti-goal:

- a verb that writes a catalogued file directly is caught (the builder picks how: a test over the verb sources, or a run in a read-only tree);
- opening a box whose script folder holds a verb lists it, and after the file is deleted lists nothing, with no edit of the index;
- an entry created and then changed twice carries three `log` items, and the same holds through `codescout call doc`;
- a body overwrite, a `body_edits` call and a status change with a body in one call each leave the `log` list intact;
- a collection that has verbs has no `collection_invalid` finding, and a script folder whose box is gone is reported;
- the dispatcher commits one new entry and nothing else when another session's path is staged and a third path is dirty; it does not commit when the file existed before, when the key is absent, or when a hook fails;
- no command of this design pushes;
- opening a box with no venv present works and creates none;
- `git status` is clean after a verb writes into `.codescout/state/<box-key>/`;
- `claude_md_stays_within_its_byte_budget` stays green;
- the `file` verb: the root replaced, another absolute path refused, an equal title refused, candidates capped at three.

The gate must stay offline.

## Left to the builder

- The command's name and `clap` shape; the `--json` shapes.
- The environment variable names and the helper-module names for the box key, the box folder and the created-files channel.
- The exact log-line grammar, provided it is one line per event and parsed by one function.
- The state lines beyond the first set.
- Where verb tests live among the Python tests (`tests/*.py` today).
- The name of the machine-local veto setting.

## To verify when the plan is written

- The key `harness` is free in the key space, and no existing collection declares a field named `log`.
- A real `git commit` from a `codescout py` child gets its `Session-Id` trailer and meets the hold check (session `305b2f32` added it to its Task 7 live check).
- The private-index commit leaves the real index as § 6 requires.
- How long this repository's pre-commit hooks take on a one-file commit.

Settled by the builder check on 2026-11-17 (a fresh reviewer read the code; I re-read the lines marked "verified"):

- **The lifecycle layer does not ignore non-markdown files.** `place` returns `NotMarkdown` for any file under a collection folder that is not `.md` (verified, `src/librarian/lifecycle/layout.rs:108`), which becomes a `collection_invalid` finding and a "problems found" line in the hot view. A `.md` file in a subfolder is read as an entry. Operator decision 7 keeps verbs and state out of the collection folder for this reason.
- **The generic body path can remove a body section.** `entry_update` returns `Ok(None)` for a patch that changes no frontmatter (verified, `src/librarian/tools/lifecycle_update.rs:107`), so `patch.body` and `body_edits` reach an entry's body unguarded. Operator decision 8 keeps the log in the frontmatter for this reason.
- **The `commit` key.** `parse_schema` ignores unknown keys; `collection_readme` refuses keys outside `SCHEMA_KEYS` (`src/librarian/lifecycle/collection.rs:262`), so adding the key to `SCHEMA_KEYS` is enough for `doc(create)`. The pinned contracts (the eight check names, `TABLE_COLUMNS`) forbid neither a twelfth key nor a new reserved name.
- **The actor on the CLI door.** `resolve_actor` is `pub(crate)` and reads only the environment (verified).
- **The foreign-index guard** counts a path with no stage-log row as the caller's (`scripts/pre-commit-foreign-index.sh:301`), so a private-index commit of a new file passes it.
- **`.codescout/` is not catalogued** (`doc(find)` under that prefix returns no row).
- **The runner** answers `codescout py status` without building the venv (`perform` in `src/cli/py/run.rs`: the `Status` arm calls `env::status` and never `ensure`; read on the merged tree `f5f6dc19b`).
- **The cutover and a `log` list** (reply of session `e4a747a2`, 2026-11-17, not re-read by me): `src/librarian/cutover/` reads an entry's frontmatter only to find the body offset, to refuse a block that does not parse, to read `expects_augmentation` and to write the high-water mark with `frontmatter::upsert_int_line`, which matches a top-level `<key>:` line only. It rewrites nothing inside the frontmatter (`zones_of`, `rewrite.rs`). So a `log` list needs no cutover change, provided it stays valid YAML. That session did not check readers outside `src/librarian/cutover/`.

## References

- `docs/superpowers/specs/2026-11-17-python-script-runner-design.md` (the runtime).
- `docs/superpowers/specs/2026-11-11-tracker-lifecycle-design.md`, `docs/superpowers/specs/2026-11-14-lifecycle-tools-part-1-design.md` (collections, entries, anti-goals).
- `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` (the store boundary this design amends).
- `docs/superpowers/specs/2026-11-15-tracker-migration-design.md` (why the migration does not commit).
- `docs/conventions/shared-checkout-commit-sequence.md`, `docs/issues/2026-08-31-peer-commit-captures-another-sessions-working-tree.md`.
- `docs/trackers/archive/tracker-management-redesign-2026-11-24.md` ([[tracker-management-redesign-2026-11-24:TMR-1]] to [[tracker-management-redesign-2026-11-24:TMR-7]]).
- Memories `research/managed-agents-interfaces-20261115`, `collection-hot-view-state`, `research/python-script-runner-state-20261117`.
- Operator's note outside the repository: `/home/marius/work/claude/plugins/notes/2026-11-15-memory-system-for-ledgers-design-note.md`.


## Amendments from plan reconnaissance (2026-11-17)

Read in code while the first plan was written. Where a line here differs from a section above, this line is the current design.

- **Two plans.** The entry log (§ 7 and § 8) touches only the lifecycle layer and needs no runner. It is planned first: `docs/superpowers/plans/2026-11-17-entry-log.md`. The box command, the root index, the `file` verb and the `CLAUDE.md` section are a second plan, written after the runner is merged into `experiments`.
- **An item equal to the last item is not appended.** `apply_status` sets `status_since` on every call. Without this rule a second re-confirmation on one day by one session adds a second equal item, and the file changes on a call that changes nothing. With it, the second call leaves the file byte-identical (the tool does not refuse it: a status that equals the current status is a valid update today).
- **Item grammar.** `<date> <status> created <actor>`, `<date> <from> -> <to> <actor>`, `<date> <status> confirmed <actor>`. The date is the first token and the actor is the last. The actor is stored as one token: whitespace in it becomes `_`. A status in an item has no `->` and no leading or trailing whitespace (the first plan review found that a transition to a status named `confirmed` or `created` read back as another event under the first rule; with `->` banned, only a Changed line contains ` -> `, so the grammar is unambiguous and `parse` tries the arrow first). A write to a status the grammar cannot carry is refused (`StatusNotLoggable`, or `StoredStatusNotLoggable` when the entry's own status is the cause).
- **`log` is reserved.** A collection readme that declares a field named `log` is refused (`FieldNameReserved`), and an entry with a free-form `log` key is unparsed. An existing `log` that is not a list of items is an entry error that only a hand edit repairs. A null `log:` reads as an empty list.
- **A malformed `log` makes the entry invalid.** A `log` that is not a list of text items, or an item that does not read as one, is an entry parse error. The entry then shows in the hot view's problems line, and an update refuses it until a person fixes the file.
- **`render_entry` writes the creation item only when its rules name the creator.** `new_entry` passes the actor; the tracker migration passes none.
- **The test "the same holds through `codescout call doc`"** moves to the second plan: the door is on the runner's branch. The door runs the same tool body, which the first plan tests.
- **`rewriting_the_same_status_advances_status_since`** (`src/librarian/lifecycle/write/tests.rs`) compares a whole `EntryMeta`. It changes in the commit that makes the write path append items.
- Recorded as `W-7` in `docs/trackers/tracker-organization-session-log.md`.
