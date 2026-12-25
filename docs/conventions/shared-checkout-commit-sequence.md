---
id: fa4a13f40ea82465
kind: convention
status: active
title: A committed sequence for shared-checkout git operations
owners:
- marius
tags:
- shared-checkout
- hooks
- conventions
topic: multi-session commit coordination
---

# A committed sequence for shared-checkout git operations

The rules for committing on a checkout several agent sessions share are all written down
already — in `CLAUDE.md`, in four pre-commit hooks, in a dozen bug files. **The sequence
is not.** That is the whole of this page.

**Measured cost of not having it, 2026-09-01:** one two-author commit took **nine
cross-session messages, two windows where the shared working tree was red, one refused
commit, and roughly two hours of two sessions' wall time.** Both sessions knew the rules.
Neither could predict the order, because each hook fires at its own collision and teaches
only its own rule — so the sequence gets learned one collision at a time, and every
collision costs a round-trip to another session.

## Where this text lives, and why in two places

| copy | what it is | who reads it |
|---|---|---|
| `scripts/commit-sequence-tail.txt` | the six steps, terse | anyone who just tripped a hook |
| this page | the same six, each with the measurement it was paid for | anyone deciding whether to change one |

**That is a summary and its source, not two copies** — the same split as `CLAUDE.md`'s
gate sentence against [`gate-ordering.md`](gate-ordering.md). The terse copy is emitted by
**every** refusing hook from one file, so those cannot drift apart; this page is
the only place a rationale lives, so there is nowhere for a rationale to drift *to*.
The emitting set is enumerated in `tests/hook_config.rs`'s
`every_refusing_hook_emits_the_shared_tail` and deliberately not counted here — it has
already grown once, when the cargo-fmt hook replaced a framework entry that could not emit
the tail at all.

**A summary can still drift from its source in ONE direction, and did.** Until 2026-09-14
the terse copy's step 4 read `git add <paths> && git diff --cached && git commit`, while
§ *4* below had the separate-line block throughout — so the copy actually PRINTED at the
moment of need carried the chained form that this page's own step 4 cites `1b40dabd` for.
The drift ran source-correct / summary-wrong, which is the dangerous direction: the
summary is what a session reads mid-refusal, and the source is what someone reads when
deciding whether to change a step. Now gated by
`the_tail_teaches_separate_calls_never_a_chained_commit`
(`docs/issues/archive/2026-09-13-the-commit-sequence-tail-teaches-a-read-step-that-cannot-fail.md`).

Deliberately **not** a `get_guide` topic. That route was designed, then refuted — see
§ *Why not guide injection* below. The short version: it cannot be built, and it fails
silently.

## The sequence

### 1. Enumerate before assuming you are alone

`scripts/peer-sessions.sh`, never `ListAgents`.

**Measured 2026-09-01:** `ListAgents` reported **2** peers. The real figure was **16 live
sessions across 3 profiles, 6 of them in this checkout.** `ListAgents` reads
`$CLAUDE_CONFIG_DIR/sessions/*.json` — per-profile — while `SendMessage` delivers over
`/run/user/<uid>/cc-socks/<pid>.sock`, which is per-user. Discovery is narrower than
delivery, and nothing marks the count as a subset.

### 2. Identify your own work positively

By the `Session-Id` trailer, or `bundled/file-provenance.py` — **never by a commit range**.

A range is a proxy for authorship and stops being one the moment anyone else commits. A
review package scoped by a correctly-recorded `BASE` collected **14 commits, 1 of them
mine**. And when `file-provenance.py` answers, report **the window it searched**: it is
scoped to writes after a timestamp, so an older edit is invisible to it and its silence is
not evidence of absence.

**Never close an authorship question by elimination.** Ask the session; the harness makes
its id a path component of its own scratchpad, so the id is *given* rather than inferred.

### 3. Decide the coupling before you stage

A count and its member. A citation and its target. These commit together or not at all,
because **every partial state is a red tree for every other session**.

The cost of getting this wrong is not yours to pay: a ledger bumped without its member reds
the gate for all six sessions until you finish. If you cannot commit both yet, commit
*neither* — an untracked file is invisible to `git ls-files` and therefore to the count
gates, which is why leaving work uncommitted is safe and leaving it half-committed is not.

**A gate and the change that falsifies it are a third such pair — and a plan can split them before
anyone stages.** An SDD plan that deletes or rewrites a test in a *later* task than the change that
makes it fail has sanctioned a red spanning the task boundary. Operator ruling 2026-09-24: not on this
checkout — fold the gate's change into the falsifying commit. Measured 2026-09-10: one such sanctioned
red was investigated independently by two peer sessions inside ninety minutes, neither of whom had
touched what it covered and neither of whom made a mistake
(`docs/issues/archive/2026-09-10-a-deliberately-red-commit-exports-a-red-only-its-author-can-interpret.md`).
The explanatory assertion message tried there is kept as defence in depth, not as the remedy: it
reaches the reader who opens the failure, and none of the results a fail-fast lane never ran.
**Unlike the two pairs above, no hook can catch this one** — plan shape is invisible to every gate.

### 4. Stage, read the diff, then commit by pathspec

```
git add <paths>                   # by FILE name: a directory records no owner, and the guard then refuses
git diff --cached --name-only     # the index is SHARED — confirm these are all yours
git diff --cached                 # read the content; that is the whole point
git commit -m "..." -- <paths>
```

Three separate traps, each measured:

- **A bare `git commit` commits the whole index**, including whatever a peer staged in the
  interval. `1b40dabd` took a peer's entire `OB-6` entry that way — the session staged one
  file, printed `git diff --cached --name-only`, and chained `&& git commit`, so the check
  ran and changed nothing. **Again on 2026-09-17 at `7b5f3d5b`, which is why this bullet
  carries two dates: the trap is live, not historical.** Same shape — explicit paths on the
  `add`, a check, `&& git commit` — and it took a peer's 73-line bug-file close-out. The peer
  had staged it in the window and confirmed so from their own transcript. **The variation
  worth naming is the check: that session ran `git status --short` instead of `git diff
  --cached --name-only`.** It carries the same fact — staged paths are lettered in column 1 —
  but buries it among every peer's unstaged path, so it reads as a SURVEY of the tree rather
  than a question about the index, and the reader confirms "my paths are there" without
  noticing what else is. Run the `--cached` form: its output is the commit's contents and
  nothing else.
- **`-m` goes before `--`.** After `--` everything is a pathspec: `git commit -- <paths> -m
  "msg"` exits 1 with `pathspec '-m' did not match any file(s)`.
- **Staging is what satisfies the unreviewed-content check, not the pathspec.** A pathspec
  commit takes the *working tree* at those paths, so on a shared checkout it can carry a
  concurrent session's writes. **This also breaks the assumption this step rests on** — that
  the diff you read is the diff that lands. It is not, for any path a second session touches
  between your `git diff --cached` and your `git commit`. Re-check immediately before
  committing (`git diff --quiet -- <paths>`) rather than trusting the earlier read.
  **`docs/trackers/issue-clusters.md` is the known hot file for this** — 22 classes share it,
  every bug filing touches it, and it once took 16 sessions and 53 commits in a day. Measured
  2026-09-03: a pathspec commit over it (`964df77e`) carried six Index-row edits belonging to
  another session. They landed correctly but under the committer's `Session-Id`. Nothing was
  lost — the attribution was wrong — so step 6 applies rather than a repair.

### 5. Verify the index, not the exit code

`git add` can fail on a contended `.git/index.lock`, and a retry loop that exhausts looks
identical to one that succeeded. Check the post-condition — `git diff --name-only -- <paths>`
empty, `git show --stat HEAD` after — rather than the command's return.

**A rename hides a path.** When a file is copied verbatim and its source is deleted in one
commit, git pairs the two as a rename, and `git diff --cached --name-only` prints only the new
path. A pathspec list built from that output misses the deletion, and the source stays in `HEAD`
until a second commit (measured on a 905-line move: 6 names, not 7). Build the list with
`git diff --cached --name-only --no-renames`, and after the commit check that
`git ls-tree HEAD <old path>` is empty.

Check **after**, not only before: the index moves between your check and your commit.

**And when it has already moved, an empty `git diff --cached` pins the ORDERING after the
fact, without a clock.** Two sessions reconstructing a capture disagree about sequence, and
the instrument they reach for is timestamps — the one thing this checkout has already lost
time to, since a pair of stamps in mixed zones once read as a two-hour gap that was really
2 min 22 s. The git-native form needs no shared clock: a session that staged a path and then
finds `git diff --cached -- <path>` **empty** has learned that HEAD already matches, so
someone's commit landed between their `add` and that read. Combined with the committer's own
pre-commit index read, the window closes from both ends and every observation is a fact
rather than an inference.

**Its limit, which is the reason to state it rather than just use it:** it orders events
against *your own* commit and says nothing about WHO acted. Identity still comes from the
actor's own transcript, or from the socket route in `CLAUDE.md` § *Reaching a Peer Session* —
never from the commit's contents, which is exactly the inference that produced a wrong
mechanism claim in the record this technique then corrected.

(Technique from sessionId `9403d62d-116b-46ea-ac9b-004acff2b1cb`, 2026-09-17, resolving the
`7b5f3d5b` capture above.)


**Never unstage a path you did not stage.** The index is shared in the other direction too: `git restore --staged <path>` or `git reset` on a path a peer staged removes it from the peer's commit silently, and the peer's commit then lands without it. If `git diff --cached --name-only` lists paths that are not yours, leave them where they are and commit by pathspec. A pathspec commit already ignores every path it does not name, so unstaging them buys nothing.

*Measured 2026-09-02:* `codescout-26`'s implementer subagent ran `git add` for its own file and found four paths staged instead of one. It ran `git restore --staged` on the three that were not its own, and then committed by pathspec. It read the hazard correctly and then repaired it, where reporting was the whole job. Staged paths of another session vanished within about 60 seconds, and that left a ledger edit on disk that contradicted the corpus and red-gated seven sessions (`8941001da3c21636`).

**No hook guards `git restore --staged`.** `scripts/git-safe-reset.sh` (`40273a16`) covers `git reset` only, for sessions that choose to use it. So this rule is carried by the text alone, and the terse copy prints it at the moment of need: step 5 of `scripts/commit-sequence-tail.txt`, which every refusing hook emits. A detector for a peer's unstage has no design yet; see `8941001da3c21636` § *Resume*.

### 6. If a commit captures another session's file, stop

Do not `reset`, do not `amend`, do not `stash`. On a shared tree **the repair destroys work
that the defect only mislabels** — the capture is an attribution error, and a reset is data
loss. Report it, and let the other session decide.

`--no-verify` is never the answer either. The entangled case is exactly when these guards
are load-bearing.

## The entangled single file, where steps 4 and 6 both fail

Every step above takes the **file** as the unit of ownership. When two sessions' changes sit
inside one file, none of them reaches:

- **Pathspec commit** takes the working tree at that path, so it carries their hunks under your
  `Session-Id` — step 4's own measured trap, and here it is unavoidable rather than accidental.
- **Bare `git commit`** takes the index, which has the same problem the moment you `git add` the
  whole file.
- **Step 6** says stop and report, which is right *after* a capture. Here nothing has been
  captured yet and both sessions are blocked on the same file.

The construction that works is to **stage a version of the file that never has to exist on disk
afterwards.** `git add` snapshots *content*, not a path, so the index and the working tree can
deliberately disagree — and that disagreement **is** the split.

```
# 1. build a version carrying only YOUR changes
#    (their region reverted to HEAD, or to whatever base they wrote against)
# 2. git add <file>              -> the index now holds yours alone
# 3. restore THEIR region in the working tree
# 4. git diff --cached           -> yours. read it.
#    git diff                    -> theirs. read it too, as a separate call.
# 5. git commit                  -> commits the INDEX, not the tree
```

**Step 5 is a bare `git commit`, which step 4 above calls a trap, and here it is the precise
form.** The trap is that a bare commit takes the *whole index*; that is exactly what you want
once you have verified the index holds only your content. `git diff --cached --name-only`, run
as its own call per step 5, is what converts the trap into the tool. The two forms have not
swapped places — what changed is that the index is now a snapshot you constructed rather than
one that accumulated.

Measured 2026-09-15 on `docs/trackers/archive/bug-fix-session-log.md`, the second known hot file after
`issue-clusters.md`. Two sessions held one file: an 11-row index backfill plus four rewritten
prescriptive blocks, and a `## W-140` `REFUSED` block plus its reconciled index row. Split this
way they landed as `84efa618` (68 insertions / 13 deletions) and `9b251426` (38 / 3). Neither
commit carried a byte of the other's work, and the second session re-verified the first at the
bytes before committing.

**The precondition, and it is not always met:** you must be able to reconstruct *their* version
of the region. HEAD serves when their change is uncommitted on top of it. **If their edits
overlap yours in the same lines, this is a merge and not a split** — wait, or ask them, and do
not reach for this.

**Tell the other session.** Their work is still uncommitted in a tree you have been writing to,
and they may not know you touched the file.

**The case itself is not in the served tail; a pointer to it is.** § *Where this text lives*
splits the tail (the six steps, terse, for anyone who just tripped a hook) from this page (the
rationale, for anyone deciding whether to change one). This section is not a seventh step — it
is the case where two of the six stop applying — so the construction stays here. It is reached
by tripping `refuse a pathspec commit carrying unstaged content` on a file a peer is also
editing, which puts its reader squarely in the tail's audience and not in this page's. Decided
on the second instance (`53ed87262cfbdcbf`, 2026-10-29, where `git update-index` cost two
refusals and a wrong repair before this page was reached): step 4 of the tail now carries a
short note pointing here, and the bare-commit refusal's `(unrecorded)` block names
§ *A hunk the recorder can attribute*.

**If you get the reconstruction wrong, their content may still be recoverable.** `git add`
leaves a complete tree in the object store and `git restore --staged` only un-references it, so
`git fsck --unreachable` recovers it byte-exact — which is how 35 lines deleted during exactly
this procedure were restored. `bug-fix-session-log:W-142`.

### A hunk the recorder can attribute

The construction above rewrites the working file for the seconds between its steps, which is
the peer's file. There is a form that never touches it, and it exists because of how the stage
log decides whose a staged blob is: it claims a `(blob, path)` pair for the running session only
while `git add`, `git rm --cached` or `git commit` is the command, and stamps every other first
sighting `-`. `git add -p` applies its hunks through a helper and `git update-index
--cacheinfo` is not on that list, so **both stage your hunk and leave it unattributed** —
`scripts/commit-mine.sh` then reports it as `UNATTRIBUTED` and commits without it
(`43a50b8d8af976be`, measured 2026-09-30: four insert tests committed, the guard they exercise
left behind, red until the follow-up). Restaging byte-identical content does not repair it: that
is not an index write, so the recorder does not run again and the `-` row stays.

What does get claimed is a real `git add` of *different* content. Build the snapshot of the file
(HEAD plus only your hunks) in a scratch work tree, so nothing on disk changes, and add it
against the real repository:

```
S=$(mktemp -d)
ln -s "$(git rev-parse --show-toplevel)/scripts" "$S/scripts"   # the hook finds scripts/ from the work tree
git show HEAD:<path> > "$S/<path>"                               # then apply only your hunks to it
GIT_DIR="$(git rev-parse --git-dir)" GIT_WORK_TREE="$S" git add <path>
git diff --cached -- <path>                                      # yours alone; read it
scripts/commit-mine.sh -F <message file>
```

Verified 2026-09-30 in a throwaway repository: the recorder logs the row `named`, `commit-mine`
takes the path, the committed file holds only your hunk, and the peer's bytes in the working file
are untouched. Two limits. Without the `scripts` link the hook is skipped silently and you are
back to an unattributed row, so check the log row rather than trusting that the add ran. And the
precondition of the section above still holds: you must be able to reconstruct the file with only
your hunks, which is impossible where your lines and theirs overlap. That is a merge, not a split.

## A batched box commits itself

A box whose readme says `commit: batched` is the exception to "commit at once". Its writes are recorded, and `codescout box flush` commits them at the end of the turn (run it yourself where no `Stop` hook of the companion plugin does). Do not commit the files of such a box by hand, or the flush finds nothing left to commit; commit a path by hand only when the root view reports it as `stuck:`, as the reason says (`docs/conventions/box-harness-reference.md`, "Commit, check").

## A session that cannot publish must not commit

The rule: a session that cannot publish leaves the change in the working tree and does not commit it.

**Why.** `git push` sends every commit on the branch, not only the pusher's own. A commit that its author is
withholding pending an operator's say-so is byte-identical to a commit that is merely not pushed yet. Nothing
in git records the difference, so any peer's push publishes it. A held commit also blocks every authorised
commit stacked above it, because a push is all-or-nothing over the branch. Nothing announces the block until
somebody tries to push. An uncommitted change cannot be carried out by anybody.

**This rule needs no coordination.** It holds for a peer that never read it. That is its advantage over every
freeze protocol.

**What you do instead of committing:**

- Leave the change dirty in the working tree.
- Or save it to a patch file or a stash.

**What you must not reach for.** A scratch branch is not available on a shared checkout. `git checkout -b` moves
the working tree for every session in it.

**Scope.** This rule covers the author side. The pusher side is separate: re-derive the range and send the
decided set by SHA. That rule is in `docs/RELEASE.md` § *Concurrent-Work Rules*.

**Status.** The policy has checks at commit and push time. A session that must withhold its work runs
`scripts/hold-publish.sh set <reason>`. The shared context resolver accepts native `CLAUDE_CODE_SESSION_ID`, native `CODEX_SESSION_ID`, or `CODESCOUT_CONTEXT_FILE`; simultaneous native roots or an explicit/native mismatch refuse hold mutation, commit and push. Codex child thread IDs keep their root principal; `CODEX_THREAD_ID` alone is not a root identity. Claude keeps `refs/holds/<sid>` and bare `Session-Id: <sid>`. Codex uses `refs/holds/_codex/<sid>` and canonical `Session-Id: codex:<sid>`; `_codex` cannot collide with a valid legacy ID. No existing refs or history are migrated. Bare explicit release tokens always mean Claude; `codex:<sid>` selects Codex and `claude-code:<sid>` explicitly aliases a legacy Claude hold. Implicit release selects the caller's own harness. Codex liveness stays `?` and never borrows a same-UUID Claude registry row.
`scripts/hold-publish.sh release [sid]` drops it. `scripts/hold-publish.sh list` shows every hold. The pre-existing
pre-push guard, `scripts/pre-push-foreign-session-guard.sh`, refuses a push that carries any commit whose
`Session-Id` or `Co-Authored-Session-Id` trailer has a hold. It refuses before it reads `CODESCOUT_PUSH_ACK`, so `CODESCOUT_PUSH_ACK=all` does
not clear a hold. It checks every pushed ref except a deletion, so a tag or a `refs/wip/*` push is covered too, and it
refuses when it cannot list a push range while any hold exists. It names the reason, the age (in seconds, minutes, hours or days; from 24 hours up it counts days, so 49 hours prints
`2d`) and the release
command. For each pushed branch ref that carries a held commit, and labelled with that branch, it also says what
can still be pushed: the prefix push when something unpublished sits below that ref's oldest held commit, "There is
no prefix to push" when nothing there is unpublished, and, when the remote tip is not in the local object store
(so the prefix cannot be counted), that no prefix can be computed and that `git fetch` comes first. A refusal
triggered only by a tag or a `refs/wip/*` push has no branch to name, so it prints none of these lines.

The native pre-commit dispatcher, `scripts/pre-commit-run.sh`, also refuses commits from a session with an active hold. It checks only the committing session, including in linked worktrees, and leaves HEAD, the index and the hold unchanged. The refusal names the reason and the release command; release requires the author or operator's decision. Other sessions can still commit. A malformed session id or a hold lookup error refuses the commit rather than treating the hold as absent. The lookup uses `git show-ref --exists`; Git versions without that operation report a lookup error and refuse session commits.

**Limits of the mechanism.**

- A commit with neither `Session-Id` nor `Co-Authored-Session-Id` is not matched. The guard cannot tell whose it is.
- A hold covers the whole session, not one commit.
- Nothing forces a session to set a hold. The hold is only as good as that habit.
- `release` is a convention. Nothing proves that the caller is the operator when it drops another session's hold.
- The commit check enforces an already-recorded hold. It cannot infer withholding that was never recorded. Like the push check, it uses the resolved root identity; a manual commit without one is allowed. Skipping hooks also skips the check.
- A push from a terminal with no resolved root identity publishes held commits silently. That is by design: the
  guard has no pusher to compare against.
- A squash merge of a held branch by another session launders the trailer: only the pusher's sid survives, in the
  body. A cherry-pick keeps the trailer and is refused.
- The hold is enforced only by a checkout whose `scripts/pre-push-foreign-session-guard.sh` has the hold check (the
  shim runs the toplevel's script). A worktree or branch that predates the merge does not enforce it.
- A trailer outside the message's final paragraph is invisible to the guard. This was already true.
- A commit already on any remote-tracking ref counts as published: a new branch is scanned with `--not --remotes`.
- The legacy Claude push lookup retains its error policy: the warning covers hard Git failures only (an exit other than 0 or 1), while a corrupt loose ref reported as missing can fail open. Codex push and release lookups use `git show-ref --exists`, distinguish missing from failed lookup, and refuse on failure; release preserves unreadable ref bytes.
- The hold lookup and the trailer value are matched case-sensitively. A hand-written trailer whose session id is in a
  different case from the hold's is not matched. (The ack comparison is the exception: it ignores case.)

The record is in
`docs/issues/archive/2026-09-06-a-push-publishes-commits-their-author-was-withholding.md`.

## The empty intersection, which no sequence fixes

`foreign-index` accepts **only** a pathspec commit when the index holds a peer's paths.
`ledger-counts` accepts only a commit carrying every count *with* its member — which, on an
entangled index, is only the **bare** one. **The intersection is empty**, and no ordering of
correct steps escapes it.

That is a defect, filed separately at
`docs/issues/archive/2026-09-01-two-correct-pre-commit-guards-have-an-empty-intersection.md`, with
the mechanism re-derived from the hooks' source. This page cannot solve it; a sequence
teaches the choreography and does not remove the need for one.

**Since 2026-09-24 a tool does: `scripts/commit-mine.sh -m "..."`.** It asks the foreign-index guard
which staged paths are yours (`--classify`, the guard's own loop rather than a copy of it), builds a
private index from HEAD plus only those entries, and commits from it — so every hook judges exactly
your set, and a coupled pair you staged lands together even while a peer's unstaged hunk sits in the
same working-tree file. The bare-commit refusal names it at the moment of need. **What it cannot
split:** one index entry holding two authors' hunks, i.e. a peer re-staged the file over yours.
Ownership is recorded per `(blob, path)`, so that entry is theirs and is left out, and the refusal
that follows is correct. The reproduction and the contract are `tests/commit-mine.sh` (R1–R3, F1–F12).

## Why not guide injection

The first draft of this proposed a `shared-checkout-commits` guide topic injected on the
first git write. It is **unbuildable**, for three independent reasons, each read in the
bytes at `30b6fc41`:

1. **`relevant_guide_topic` never sees the input.** Its signature is
   `fn relevant_guide_topic(&self, _result: &Value) -> Option<&str>`
   (`src/tools/core/types.rs`). It is handed the *result*; no command string is in scope.
2. **The selector path cannot introduce a topic on its own.** `topic_declaring` sits
   *inside* `} else if let Some(content_topic) = self.relevant_guide_topic(&val) {` and only
   appends a candidate to a list that call must first open. It also selects only topics
   declaring `serves:` sections.
3. **`run_command`'s selector carries no command string.** It is
   `action_selector_key("run_command", input)`, and `run_command` has no `action` param —
   so the selector is the constant `"run_command"`, identical for `git commit` and `ls`.
   Since `30b6fc41` the default sits on the hot path for all 21 registered tools, so adding
   a command-string scan would be paid by every `symbols` call.

**The failure mode is silence** — the topic simply never arrives, and nothing reports that
it did not. Refutation credited to `compact-root-claude-md`.

Hook refusal texts have none of these problems: the trigger already exists, it costs
nothing when it does not fire, and it reaches every session on the checkout rather than
one MCP session.

**The honest bound:** a refusal still fires *after* the work it invalidates. This shortens
recovery from N collisions to one. It does not move the teaching before the work — only a
per-session worktree does that, which is what
`scripts/pre-commit-unreviewed-content.sh`'s own header already says.

## References

- `scripts/commit-sequence-tail.txt` — the emitted copy
- `scripts/pre-commit-foreign-index.sh`, `scripts/pre-commit-unreviewed-content.sh`,
  `scripts/pre-commit-ledger-counts.py` — the three that print it
- `docs/issues/archive/2026-09-01-two-correct-pre-commit-guards-have-an-empty-intersection.md`
- `docs/boxes/quality/bugs/2026-12-01-a-peer-session-s-commit-captured-this-session-s-in-flight.md`
- `docs/trackers/archive/response-envelope-session-log.md` — `F-2`, `F-3`, `F-4`, `F-5`
- `CLAUDE.md` § *Reaching a Peer Session*

## Relations

**Supersedes:** [[2026-09-01-shared-checkout-commit-sequence-guide]]
