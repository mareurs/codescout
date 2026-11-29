---
id: b7e110160d04e606
kind: spec
status: draft
title: 'Batched box commits: a box commits its writes once per turn, and blob hashes prove whose they are: design'
anchors:
- src/cli/boxes/commit.rs#commit_with sha256:14082c4d0e8990b7b323c04ff25b662fd139c20522409ecf87dacd028424c42d
- src/librarian/lifecycle/schema.rs#parse_commit sha256:3235523cf8ed06a35cd1f9ddf82c106c006792d51ad47d7b1063fc29dd77b7e9
- src/cli/boxes/run_verb.rs#run_and_commit sha256:bed42d3ce91f51716bfbfd8265cbf24602113ccd783440122fb151bc9faaa15f
- src/cli/boxes/run_verb.rs#make_state_dir sha256:81e38762c9bc3b11387b3f25db4c6c7f9d4c636407b5602be9f505e7a087ea78
- src/librarian/session_registry.rs#SessionRegistry/resolve sha256:499104dad97391134cfd14fd95cdb086e5a684df941a3271a72ab975efbc6365
---

# Batched box commits

## Intent

The operator wants the entries of `residuals` and `frictions` to stay in git, but with fewer commits. Today each entry costs one commit, and each edit costs one more commit by hand. The commits come in bursts: one agent files ten entries in two minutes and makes ten commits. Each commit can lose the race with a peer's `HEAD`, and each adds a line to a history that 20 sessions share.

The middle way: a box writes at once and commits later, once per turn of the session. A record of hashes proves that the session owns what it commits.

## Operator decisions (2026-11-22)

1. `residuals` and `frictions` stay in git. A scratch box outside git is not the answer for them.
2. The commit happens at the end of a turn.
3. `now` and `close` (the edits of an existing entry) join the batch, not only new entries.
4. After the builder check: a script verb that creates entries (`frictions note`, `residuals measure-usage`) joins the batch through `run_and_commit`. The script verbs are not moved to `codescout.box.add` first (option a).

## Evidence (measured 2026-11-22 at `experiments` `236df6972`)

Instrument: `git log --since=2026-11-15` on `experiments`, the subject `<box>: <verb> filed 1 entry` and the trailer `Session-Id`. The grouping is an awk script over that output; it is not committed.

- 1070 commits in 7 days; 567 (53%) are `docs`. File touches: `docs/trackers` 637, `docs/issues` 295, `.codescout/memories` 184.
- 100 commits were made by the box commit step: `residuals` 48, `frictions` 34, `horizon` 16, `albert-feedback` 1, plus 1 `residuals: measure-usage`.
- 170 more commits touch `residuals` or `frictions` with another subject. How many of them are `now` or `close` edits was not counted.
- Grouped by session and box with a gap of at most 10 minutes, the 100 commits are 29 groups. By session alone (any box), 24 groups. With a gap of at most 60 minutes, 21 groups.
- Bursts seen: session `764cde1f` filed 15 frictions in about 40 seconds; session `305b2f32` filed 15 residuals in about 10 minutes.

**Limit:** a 10-minute gap stands in for a turn. Turn boundaries were not measured. The real reduction at one commit per turn is not known; the table suggests about four times fewer box commits.

## What exists (read 2026-11-22)

- **The commit step.** `commit_with` in `src/cli/boxes/commit.rs` commits only when every file was created by the run (`refusal` checks `before.contains(path)`), no file is in `HEAD`, and the commit is built in a private index from a resolved base. It finds its own commit by a nonce trailer, undoes a commit built on a moved `HEAD`, and brings the shared index in line (`sync_shared_index`). This proof of ownership is per run, so a batch over several runs cannot use it as it is.
- **The switch.** `commit: new-entries` in a readme (`parse_commit`, `src/librarian/lifecycle/schema.rs`, accepts only that value). `git config codescout.boxCommit false` vetoes it in a checkout. Five boxes say `commit: new-entries`: `albert-feedback`, `frictions`, `horizon`, `residuals`, `work-streams`.
- **The script verbs write through the door, not through the core.** `.codescout/scripts/frictions/note.py:350` and `.codescout/scripts/residuals/measure-usage.py:436` call `codescout.doc.create`. Box core part 2 keeps them so ("Out of scope: moving `frictions`, `residuals/measure-usage` or `albert-feedback` verbs to Rust"). They made 82 of the 100 box commits. Script verbs have no linked-worktree refusal on `experiments`.
- **An older binary refuses an unknown `commit` value.** `parse_commit` (`schema.rs:404`) pushes a schema error for any value but `new-entries`, and the tree then marks the whole collection failed (`tree.rs`, `TreeProblem::Schema`).
- **`/clear` changes the session id, not the server.** It mints a new conversation id without restarting the MCP server (memory `claude-code-mcp-env`, lifecycle matrix). A `codescout box` call run through codescout's `run_command` can therefore carry the id from before the `/clear`.
- **The write verbs.** On `experiments` only script verbs commit (`run_verb::run_and_commit`). Box core part 2 (plan `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`, branch `feat/box-core-part-2-20261121`, session `913e8652`) adds core `add` (Task 2, done on the branch), `now` and `edit` (Task 3), `close` (Task 4) and `codescout.box.add|now|edit|close` for Python verbs (Task 6). In that plan `now`, `edit` and `close` print one `git commit … -- <path>` line and do not commit. Each write verb is refused in a linked worktree.
- **A place for state git ignores.** `make_state_dir` (`src/cli/boxes/run_verb.rs`) makes `.codescout/state/<key>/` with a `.gitignore` of `*`.
- **The end of a turn.** The companion plugin runs `Stop` hooks (`hooks/hooks.json`: `wake-vs-agent-stop.mjs`, `goal-stop-hook.mjs`). `wake-vs-agent-stop.mjs` is for Copilot only (it returns when `CLAUDE_PROJECT_DIR` is set), and `goal-stop-hook.mjs` reads only `input.cwd`, so no companion hook shows that a Claude Code `Stop` input carries `session_id` (see Not verified). `goal-stop-hook.mjs` blanks `CLAUDE_CODE_SESSION_ID` for its own `codescout` calls. A subagent shares its parent's session id.
- **Session liveness.** `SessionRegistry::resolve(session_id, probe) -> ClaimLiveness` (`src/librarian/session_registry.rs`).
- **Holds.** A session that must not publish sets `scripts/hold-publish.sh set`; the pre-commit dispatcher refuses its commits, and the pre-push guard refuses a push that carries a commit whose `Session-Id` or `Co-Authored-Session-Id` has a hold (`docs/conventions/shared-checkout-commit-sequence.md` § A session that cannot publish must not commit).

## Goals, non-goals, anti-goals

**Goals**

- A box can say that its writes are committed in batches.
- A batch is committed at the end of the session's turn, in one commit for every batched box the turn wrote.
- New entries and edits of existing entries (`now`, `edit`, `close`) join the batch.
- The commit holds only bytes whose writer is known, by a record of blob hashes.
- A write by a session that dies before its turn ends is committed later, not lost.

**Non-goals**

- Boxes outside git (the scratch box of `2026-11-21-box-lifetimes-templates-promotion-design.md`).
- Batching of other files: bug files in `docs/issues/`, memories, code.
- Changing the boxes that keep `commit: new-entries`.
- A push. Flush commits; it never pushes.

**Anti-goals** (the design has failed if one of these happens, even if every command works)

- An entry or an edit is lost before it is committed.
- A commit carries a byte that no record names, for example a peer's hunk in the same file.
- A held session's work is committed.
- Records pile up and nobody sees them.
- The end of a turn becomes noticeably slower (more than about 2 s).

## Approaches

**A. Deferred commit, ownership by blob hash, flush at the end of the turn.** (chosen) The write verbs write and record `(path, pre-image blob, post-image blob, session)`. A `Stop` hook runs `codescout box flush --session <id>`, which commits every eligible path in one commit with the private-index technique of today. Cost: a new record file, a generalised commit step, a hook in the companion plugin.

**B. A timer ("commit every N minutes").** Rejected: no process runs the timer, and it has no proof of ownership.

**C. The entries ride with the session's next own commit.** Rejected: it needs a pre-commit hook that changes the commits other tools make, and a session that never commits again keeps its entries uncommitted.

**D. A scratch box outside git, then promotion.** Rejected for these two boxes by decision 1. It stays the answer for notes of one session.

## Decisions

### D1: `commit: batched` is a second value of the readme key

**Decision:** `parse_commit` accepts `new-entries` and `batched`. `new-entries` behaves as today. Under `batched`:

- the core verbs `add`, `now`, `edit` and `close`, and the script verbs that run them through `codescout.box.*`, write the file and record the write;
- the decision verbs `supersede` and `reaffirm` record each file they write, one record per file with the blob read before the door writes it (`Absent` for the new decision of `supersede`). A file in a box that is not batched stays on the printed commit line, and the answer is `PENDING` only when no file is left for that line;
- `run_and_commit` records each file in `VerbRun.created` of a script verb, in place of `commit_new_entries` (operator decision 4). It records only what the per-run check of `refusal` accepts today, so a script verb's new entries join the batch, and an edit made by a script verb (for example `frictions promote`) does not: that verb keeps printing its commit line;
- a script verb run in a linked worktree runs where the write gate is open and records in that worktree's own state folder, as the core write verbs do, and is refused where the gate is closed (amended 2026-11-24, D6);
- none of them commits, and none prints a commit line. They print one line: `pending: committed at the end of the turn (codescout box flush)`.
**Context:** the operator wants these two boxes committed, with fewer commits.
**Alternatives considered:** a separate key such as `commit_batch: turn` (rejected: two keys that can disagree); one global switch per checkout (rejected: the other boxes keep their behaviour).
**Consequences:** now easier: a box opts in with one line. Now harder: the schema parser and its tests take a second value, and the box core card says what `batched` means.
**Change scenarios absorbed:** a third box opts in with no code change.
**Revisit-when:** a box needs a window other than the turn.
**Confidence:** high.

**`codescout.boxCommit false`** vetoes both values: under the veto a batched box records nothing and prints the commit line, as an uncommitted box does today.

### D2: one record file per session; each record names the bytes before and after

**Decision:** a write of a batched box appends one JSON line to `.codescout/state/batched/<session id>.jsonl`, after the file is written and under the CLI write lock. The line holds:

- `box`: the box key;
- `path`: the repo-relative path written (for a move, `from` and `to`);
- `pre`: the blob id of the file just before this write (`absent` when it did not exist);
- `post`: the blob id just after this write (`absent` when the write removed it);
- `session`: the session id; `pid`: the process id of the Claude Code process that owns the session, when the registry knows it; `at`: the time.

Blob ids come from `git hash-object -w` of the bytes on disk, so the `post` blob is in the object store and flush can stage it by id (D3). The folder gets a `.gitignore` of `*`, as `make_state_dir` does.
**Context:** the per-run proof of `commit_with` cannot cover writes of several runs. A chain of hashes can: when the working file still has the last recorded `post` and `HEAD` still has the first recorded `pre`, no unrecorded writer touched it.
**Alternatives considered:** one record file per box (rejected: one turn writes several boxes and should make one commit); a record inside the box folder (rejected: it would be a file in the box that the commit must leave out); timestamps instead of hashes (rejected: they prove nothing about content).
**Consequences:** now easier: flush is a pure function of the records, `HEAD` and the working tree. Now harder: every write verb of a batched box must record, and a write that skips the record is a byte no chain covers (flush then refuses that path, which is safe).
**Change scenarios absorbed:** the window changes from a turn to an hour, and only the trigger changes; a new write verb records through the same function.
**Revisit-when:** record files grow past a few hundred lines (flush did not run).
**Confidence:** high for the proof; the file layout is my call.

### D3: `codescout box flush` commits every eligible path in one commit

**Decision:** `codescout box flush --session <id>` (and `codescout box flush` with the caller's own session id) does this:

1. Under the write lock, it reads every record file and builds one chain per path, ordered by `at`, across all sessions.
2. It takes the chains that hold at least one record of the flushing session, plus the chains of dead sessions (D5).
3. A chain is **eligible** when all of these hold:
   - the blob of `HEAD` at the path equals the chain's first `pre` (`absent` when `HEAD` lacks it);
   - the blob in the working tree equals the chain's last `post` (`absent` when the file is gone);
   - every consecutive pair links: each record's `pre` equals the previous record's `post`;
   - no session in the chain has a hold.
4. It commits the eligible paths in one commit, with the private-index technique of `commit_with` (base resolved once, nonce trailer, undo on a moved `HEAD`). It stages the recorded `post` blob by id (`update-index --cacheinfo`), never the file on disk, so a writer that skips the lock cannot slip bytes in between the check and the commit; a `post` of `absent` is `update-index --remove`. The trailers are `Session-Id` of the flushing session and one `Co-Authored-Session-Id` for each other session of an included chain.
5. It brings the shared index in line for every committed path: the new blob for a written path, a removal (`update-index --force-remove`) for a removed one, so a peer's plain `git commit` cannot put a removed entry back.
6. It removes the committed records from every record file, and deletes a file that becomes empty.
7. A chain whose working blob already equals the `HEAD` blob is done: someone committed it by hand. Flush drops its records and commits nothing for it.
8. Every other chain that is not eligible is **stuck**: an unrecorded write broke it (MCP `doc update`, `edit_file`, a native edit), or a peer committed a different blob. Flush keeps its records and prints the path, the failed condition and the one `git commit … -- <path>` line. The next `codescout box` call lists stuck paths in its view (D5), because the `Stop` hook shows nothing to the agent. After the session commits the path by hand, rule 7 drops the records.

The commit subject is `docs(trackers): box flush: <n> entries in <boxes>`; the body lists each path with its box and verb.
**Context:** this generalises `commit_with` from "created by this run" to "covered by a chain".
**Alternatives considered:** commit only chains whose every record is the flusher's (rejected: when two live sessions both edit one entry before either flushes, each would wait for the other and neither would commit); one commit per box (rejected: 24 against 29 groups in the evidence, and more commits for the same turn).
**Consequences:** now easier: one commit per turn. Now harder: a session may commit a live peer's recorded edit of the same entry. The trailer names the peer, so the push guard still sees a hold that the peer sets later.
**Change scenarios absorbed:** the commit message format changes in one function; renames of entries (an archive move) are a chain with `from` and `to`.
**Revisit-when:** a peer reports that its edit was committed under another session against its wish.
**Confidence:** medium. The co-owned chain is the part least tested by use.

### D4: the end of a turn runs flush through a companion `Stop` hook

**Decision:** the companion plugin adds `hooks/box-flush-stop.mjs` to `Stop`. It reads `session_id` and `cwd` from the hook input, and looks at every checkout of the git repository at `cwd` (`git worktree list`, the main checkout first: `cwd` is where the session started, not where it wrote). For each checkout whose `.codescout/state/batched/` holds a record file of that session, or of a session with the same `pid` (D5), it runs `codescout box flush --project <checkout> --session <id>`, one after another under one timeout (a checkout not started before the timeout waits for the next turn); when no checkout holds one it exits at once without running `codescout`. (Amended 2026-11-24, D6.) It never blocks the stop: any failure is logged to `codescout-companion.log` and the hook returns `continue: true`.

- The hook keeps `CLAUDE_CODE_SESSION_ID` set to the session's id in the child's environment (unlike `goal-stop-hook.mjs`), so the pre-commit hold check and the `Session-Id` stamp see the session.
- `flush` is not a session's first box call: it prints no card and writes no first-call row.
**Context:** the operator chose the end of a turn.
**Alternatives considered:** `SessionEnd` only (rejected: a killed session never fires it, and a long session would hold entries for hours); flush at every write verb after a debounce (rejected: no process runs after the last write).
**Consequences:** now easier: nothing for the agent to remember. Now harder: the companion needs a release (`scripts/release.sh codescout-companion`) before the switch of D7, and a session without the companion never flushes on its own.
**Change scenarios absorbed:** another harness gets a turn-end hook and calls the same command.
**Revisit-when:** the hook adds more than about 2 s to a stop.
**Confidence:** medium; the cost of one flush on this repository was not measured.

### D5: a write with no turn-end hook is not batched; a dead session's records are flushed by the next caller

**Decision:**

- A write verb batches only when `CLAUDE_CODE_SESSION_ID` is set. In a plain shell, a Codex thread or a script with no session id, `batched` behaves as `new-entries`: `add` commits at once and `now`, `edit` and `close` print the commit line. Nothing then waits for a hook that will not run.
- Every `codescout box` call (the root view or a box) in the main checkout checks the record files of other sessions. For a session that `SessionRegistry` reports not live, and whose record file has not changed in the last hour, it runs flush for those chains (step 2 of D3). `UnresolvableHere` counts as not live under the same one-hour rule. In a linked worktree the call sweeps that worktree's own record folder, and never the main checkout's (amended 2026-11-24, D6).
- **After `/clear`.** A record can carry the id from before the `/clear` while the `Stop` hook names the new one. Flush for a session also takes the record files whose `pid` equals that session's `pid`, so the same process flushes both ids.
- The view prints the count of pending records per session and every stuck path (D3, rule 8), so records never pile up unseen.

**Context:** a killed session must not lose its entries (anti-goal 1), and the registry can report a live session dead when its row lacks a socket path or `procStart` (the same caution as D4 of the box lifetimes design).
**Alternatives considered:** a separate `sweep` command (rejected: nobody would run it); flush of dead sessions with no quiet hour (rejected: the false-dead case would commit a live session's chain early).
**Consequences:** now easier: no orphan records. Now harder: a read verb (`codescout box <key> list`) may make a commit. It is the commit the dead session would have made, and it obeys every condition of D3.
**Change scenarios absorbed:** Codex gets a turn-end hook, and the first rule widens to `CODEX_SESSION_ID`.
**Revisit-when:** a read verb's commit surprises an operator.
**Confidence:** medium.

### D6: records live in the checkout that wrote them; holds need no new rule

**Decision (amended 2026-11-24):** a record file lives in the state folder of the checkout that wrote it, the main checkout or a linked worktree, and a flush commits on the branch of the checkout it runs in. A box write in a linked worktree runs where the write gate is open (the checkout opted in to the derived index and the rollback switch is not set), batched or not; with the gate closed it is refused, naming the main checkout. A session with a hold keeps its records, because its chains are not eligible (D3); the hold is a ref of the shared git directory, so every checkout sees it; after `hold-publish.sh release` its next flush commits them. A batched entry belongs to the branch it was written on: it reaches another branch when its branch merges. Plan: `docs/superpowers/plans/2026-11-24-batched-boxes-in-a-linked-worktree.md`; horizon entry `2026-11-23-batched-boxes-write-and-flush-in-a-linked-worktree-records`. The first decision of D6 (core and script verbs refused in a linked worktree, so records existed only in the main checkout) is replaced by this one.
**Confidence:** high.

### D7: `residuals` and `frictions` switch to `batched`; the others stay

**Decision:** after D4 is released, and after every running session has a server that parses `batched` (an older binary reads `batched` as a schema error and fails the whole box, § What exists), the readmes of `residuals` and `frictions` change `commit: new-entries` to `commit: batched`. `horizon`, `work-streams` and `albert-feedback` keep `new-entries` until the two boxes have run for a week (my call).
**Confidence:** high.

## Constraints

- `commit_with`'s guarantees stay: a private index from a base read once, the nonce lookup, the undo on a moved `HEAD`, the shared-index sync, no `git add` in the shared index. Flush adds two steps it lacks: staging by blob id and the removal sync (D3, steps 4 and 5).
- The write lock covers the record append and the whole flush, so two flushes cannot commit one chain twice.
- `docs/conventions/shared-checkout-commit-sequence.md` and `.codescout/harness.md` § Commit, check say that a batched box is the one exception to "commit your own work at once". `CLAUDE.md` stays within its byte budget; it gains no line unless that budget allows it.
- Tests run with `scripts/with-slot.sh` in a linked worktree; the gate once at integration.

## Tests that decide it

- A batched `add` writes the file, records one line, and makes no commit.
- `add`, `now` and `close` of one entry in one turn give one commit that holds the final bytes, and no record stays.
- Two entries in two batched boxes in one turn give one commit.
- A peer edits a recorded file without a record: flush refuses that path, prints the condition and the commit line, commits the other paths, and keeps the record.
- A peer commits a change to a recorded path: the `HEAD` blob no longer equals the first `pre`; flush refuses it.
- Two live sessions each `now` the same entry: the first flush commits the whole chain with a `Co-Authored-Session-Id` trailer for the other; the second flush finds nothing left.
- A session with a hold: its chains are kept; after release they commit.
- A record file of a dead session older than one hour is flushed by any `codescout box` call; one younger than one hour is not.
- No session id: a batched box commits at once, as `new-entries`.
- `HEAD` moves during flush: the commit is undone and every record stays.
- A file is written without the lock between flush's check and its commit: the commit holds the recorded `post` blob, not the new bytes.
- A batched entry moved by `close` into `archive/`: after flush the shared index holds neither the old path nor a staged deletion.
- A recorded entry committed by hand: the next flush drops its records and makes no commit.
- An entry edited by `edit_file` after its record: flush lists it as stuck, and the next `codescout box` call shows it.
- `frictions note` in a batched box records its new entry and makes no commit; run in a linked worktree with the write gate open it records in that worktree's own state folder, and where the gate is closed it is refused.
- Records written under one id, a `Stop` hook with another id and the same `pid`: one flush commits both.
- The `Stop` hook with no record file exits without running `codescout`.

## Build order (proposal)

1. **After box core part 2 Tasks 3, 4 and 6 land.** `now`, `edit`, `close` and the Python bridge must exist first. The owner of part 2 is session `913e8652`; this design does not change part 2's tasks.
2. **Records and `codescout box flush`** in the binary, with `batched` in the schema, the generalised commit step and the recording in `run_and_commit`. `flush` becomes a reserved key.
3. **The dead-session flush and the pending count** in the root view.
4. **The companion `Stop` hook**, then `scripts/release.sh codescout-companion` at the operator's word.
5. **A release with the parser, then `/mcp` in every running session.** Until then no readme says `batched`.
6. **The switch of `residuals` and `frictions`** (D7), then a week of use, then a recount with the instrument of § Evidence.

## Left to the builder

- Whether flush reuses `commit_with` with a new input type or a sibling function shares its steps.
- The exact text of refusals and of the `pending` line.
- How a move by `close` into `archive/` is written as a record (one record with `from` and `to`, or two).
- The timeout of the hook, under the 2 s anti-goal.
- Retries when the shared-index lock or `HEAD` races (today `commit_with` does not retry the commit).

## Not verified

- The time one flush takes on this repository.
- How many of the 170 other commits on `residuals` and `frictions` are `now` or `close` edits.
- How often a session here runs `git add -A`, `git stash -u` or `git clean`, which could take or remove a pending untracked entry before flush.
- Whether every Claude Code profile on this machine loads the companion plugin; a profile without it never flushes on its own (D5 still recovers its records after an hour once the session is dead).
- Whether the `Stop` hook fires when a turn ends by an interrupt.
- That a Claude Code `Stop` hook input carries `session_id` and `cwd`. No companion hook reads `session_id` on a Claude Code `Stop` today. Step 4 starts with a probe hook that logs its input.
- Whether `SessionRegistry` gives the `pid` of the owning process for every live session id.

## Builder check (2026-11-22)

A fresh reader (Opus) read this design as a builder who must plan without asking, and read the code it cites. Its seven questions and two contradictions are settled in the text above. I checked four of its claims myself: `note.py:350` and `measure-usage.py:436` call `codescout.doc.create`; the part 2 plan puts those verbs out of scope; `wake-vs-agent-stop.mjs` returns at line 58 under `CLAUDE_PROJECT_DIR`; `parse_commit` refuses any value but `new-entries`. The `/clear` fact rests on memory `claude-code-mcp-env`. The others rest on its report.

| Finding | Where it is settled |
|---|---|
| script verbs make 82 of 100 commits and bypass the core | operator decision 4, D1 |
| a chain already committed by hand, or broken by an unrecorded edit, never ends | D3, rules 7 and 8; D5 |
| `/clear` gives records one id and the hook another | D2 `pid`, D5 |
| an older binary fails the box on `commit: batched` | D7, build step 5 |
| the commit stages the file on disk, and removals are not synced | D3, steps 4 and 5; Constraints |
| which project root the hook uses; flush in a linked worktree | D4, D5 |
| the hook blanks the session id as `goal-stop-hook.mjs` does | D4 |
| the cited `Stop` hook is Copilot-only | What exists; Not verified |
| script verbs have no linked-worktree refusal | D1, D6 |

## Writer's calls (to check while reading)

- A chain already committed by hand loses its records with no commit (D3, rule 7).
- A broken chain stays and is shown by the next `codescout box` call; nothing drops it silently (D3, rule 8).
- Flush stages recorded blobs by id, so the record step writes objects (`hash-object -w`).
- `UnresolvableHere` counts as dead after one quiet hour.
- The record carries the owning process `pid`, and a flush takes every record of its process.
- The hook keeps the session id in the child's environment; `flush` is exempt from the first-call card and row.
- The readme switch waits for a release and `/mcp` in every running session.
- One record file per session, under `.codescout/state/batched/`.
- `horizon`, `work-streams` and `albert-feedback` keep `new-entries` for now.
- The first flush of a chain edited by two live sessions commits the whole chain with a `Co-Authored-Session-Id`.
