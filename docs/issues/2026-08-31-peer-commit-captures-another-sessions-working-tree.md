---
id: e421be689a23ae2a
kind: bug
status: mitigated
title: A peer session's commit captured this session's in-flight working-tree changes, filing them under an unrelated message
tags:
- cluster/shared-resource-carries-no-owner
- concurrency
- shared-checkout
- git
- provenance
- multi-session
closed: 2026-11-03
opened: 2026-08-31
owner: marius
related:
- docs/issues/archive/2026-08-31-cross-account-agents-cannot-see-each-other.md
severity: medium
---

# A peer session's commit captured this session's in-flight working-tree changes, filing them under an unrelated message

**Re-verified 2026-09-25 (medium-tier sweep, `experiments` @ `8e274b32`) — partially fixed.** Run in throwaway repos with
the real recorder and guards.
- **Closed, for `scripts/commit-mine.sh` users: index capture** (Instances 7, 9, 12, 17, 18). The helper is
  `d859d04b`, patch-id `4b8dc425cc40fc65c42e148f5d5029d11eb5c4b8`.
  - A peer's staged path stays staged and out of your commit.
  - A bare commit in the same state is refused by foreign-index.
  - By inspection, the helper's private index (`scripts/commit-mine.sh:116-135`) also closes the hook-to-commit race
    of Instances 17 and 18, for helper users only.
- **Fixed: the read-side twin** (§ *The read-side twin*), at `074b749e`, patch-id
  `4c3958557408b19cdf60354a5f8288167e4342e4`. The hook now runs `scripts/pre-commit-run.sh`, with no stash.
- **Still live: same-file capture** (Instances 4, 5, 10, 11, 13, 14, 16). `git add f.txt` followed by `commit-mine`
  committed a peer's unstaged hunk in `f.txt` with `rc=0`. The helper documents this at `scripts/commit-mine.sh:32`
  as a case it does not solve.
- **Still live: `git commit -a`** (Instances 1-3), and both guards pass it. A peer's never-staged edit to a tracked
  file was committed with `rc=0` and nothing printed. The coordinator reproduced this independently, with a control
  arm. The hooks see `.git/index.lock`, which neither guard reads as a staging record. Filed as
  `docs/issues/archive/2026-09-25-git-commit-a-sweeps-a-peers-edit-past-both-ownership-guards.md` (fixed at
  `93bc8c59` the same day).
- **Mitigated: `git add -A` / `git add .`.** Swept pairs are stamped `-`/`unnamed`, so both commit forms refuse. The
  refusal is loud, and it over-refuses the sweeper's own file too.
- **Routing.** The served commit-sequence tail (step 4) still prescribes the pathspec commit. `commit-mine` is
  reached from foreign-index's refusal and from the convention's empty-intersection section.

## What happened

Two Claude Code sessions worked the same checkout. This session made two tracker writes
and left them staged-in-worktree while it finished verifying. Both were swept into a peer
session's commits before this session ran `git commit`.

| this session wrote | landed in | under the message |
|---|---|---|
| `open-issue-work-queue.md`, +18/−14 | `c269494c` | `docs(trackers): verify-open sweep — 9 BL-N rows reconciled against shipped work` |
| `tracker-hygiene-log.md`, entry `HY-23` | `1ec456a4` | `feat(augmentations): export the 14 shapes this host still held — corpus 9 to 23` |

HEAD was `e0f98fcf` at session start and `1ec456a4` four commits later, none of them
written by this session.

**No work was lost, and that is what makes this worth filing rather than shrugging at.**
The content is correct and on `experiments`. What is wrong is the *provenance*: `HY-23` —
a hygiene-ledger entry proposing a new drift detector — is recorded inside a commit whose
subject is an augmentation export. Every later reader of that history, human or `git
log -S`, gets a false answer about why it was written.

## Verification, not inference

Three independent checks, because "the peer happened to do identical work" is the
competing explanation and it is not idle:

- `git show --stat c269494c` reports `18 insertions(+), 14 deletions(-)` on that one file
  — byte-identical to the `git diff --stat` this session had read minutes earlier.
- Prose unique to this session is present at HEAD: `the decision was taken and shipped`,
  `Note 2026-08-31 (not yet acted on)`, `closed by the 2026-08-30 gate swap` — 3 hits.
- `git log -S'Miss: the queue holds THREE representations'` resolves to `1ec456a4`.

## Mechanism

A commit that stages by directory or by `-a` — `git add -A`, `git commit -a`, `git add
docs/trackers/` — takes whatever is dirty, and on a shared checkout that includes files a
peer is mid-edit on. The peer is not doing anything unusual; it is doing the ordinary
thing. The working tree is the shared mutable state, and `git add` has no notion of
"mine".

This is the write-side twin of
`docs/issues/archive/2026-08-31-cross-account-agents-cannot-see-each-other.md`. That file is about
**discovery** — a session cannot enumerate who else might write. This one is about what
happens once one of them does: discovery would have let this session *know*, but even a
fully-informed peer running `git add -A` would still have captured these files. The two
need different fixes, which is why they are separate records.

## Instance 3 — it fired again during the commit of this file, which changes the remedy

The file you are reading was captured by the mechanism it describes, ~4 minutes after
being written. This session staged it path-scoped and ran
`git commit -F … -- <that one path>`. Git answered **`nothing to commit, working tree
clean`**: the peer's next commit, `9741e418` (*"close [[2026-11-26-bl-50-expects-augmentation-records-existence-not-shape:BL-50]] — the zero that could not
answer the question it was asked"*), had already taken it.

So the count for one session is **three** — the work-queue repair, `HY-23`, and this bug
file — and the third arrived under active guard against it.

**This falsifies remedy (1) as written.** Path-scoped committing is a discipline the
*writing* session applies to its own commits, and the capture is performed by the *other*
session's `git add -A`. A session cannot protect its own uncommitted files by being
careful about how it commits them; by the time it commits, the window has already passed.
Remedy (1) is real but it is **collective** — it only works if every session on the
checkout adopts it, which is unenforceable and, per the sibling discovery bug, not even
observable.

**Remedy (2), a worktree, is the only unilateral defense**, because it removes the shared
working tree rather than coordinating access to it. Re-rank accordingly: (2) is the
remedy, (1) is a courtesy that reduces how often *you* are the capturing party, and (3)
is noise.

One consolation worth stating so the severity is not over-read: because the capture is a
plain `git add`, the *content* is committed intact every time. Nothing here is a
data-loss report. All three instances are provenance corruption, and the fix has no
urgency beyond the next reader of the log.

### Why this instance is the useful one

The first two were noticed retrospectively, by a session checking `git status` for an
unrelated reason. This one was observed **prospectively** — the remedy was chosen, applied
and defeated inside four minutes. That is the difference between a hazard someone believes
in and one whose mitigation has been tested; the belief-only version had already produced
the wrong remedy ranking above, and it took the live failure to correct it.

## Instance 4 — path-scoped committing failed, in a way this file said it would not

2026-08-31 23:34, commit `cab5c9e3`. **The capturing party this time was the session that had
spent the evening writing about this mechanism**, ten minutes after filing `IC-10` (*authorship
on a shared checkout is unrecoverable after the fact*) and while committing a bug file about a
different silent-corruption class.

It used the remedy this file recommends. `git commit -F - -- <two explicit paths>` — no `-a`,
no `add -A`, no directory pathspec. One of those paths was `docs/trackers/issue-clusters.md`,
where the session had changed a single table cell. Between that edit and the commit, a peer
added a complete new entry to the same file: `## IC-11`, its index row, and the
`entry_high_water_IC` bump. All of it landed inside a commit whose subject is a frontmatter
bug, and whose body does not mention `IC-11`.

**This is a mechanism the file did not previously cover, and it narrows remedy (1) further.**
`git commit -- <path>` does not commit the index; it commits the **working tree** at that path.
So path-scoping defends against sweeping in *unrelated* files, and gives no defence at all when
a peer is editing *the same file you are committing*. The earlier instances were all
unrelated-file captures, which is why the remedy looked sufficient. On a shared checkout there
is no commit-side discipline that protects a shared **file**: by the time you commit, the peer's
edit is already in the tree you are reading, and it is indistinguishable from your own.

So the ranking stands as Instance 3 left it, for a second and independent reason. **(2) a
worktree is the only unilateral defence** — it is the only option that stops you and a peer
sharing a working tree at all. (1) path-scoped committing is now demonstrated to be *narrower*
than it looked: a courtesy that reduces unrelated captures, and no protection whatsoever on
contended files. (3) remains noise.

One thing this instance does add in mitigation: the captured content was **complete and
correct** — `IC-11`'s heading, index row and high-water mark were internally consistent, and
`link_scan` resolves the token. As with the first three, this is provenance corruption and not
data loss. The cost is that `git log` now attributes a taxonomy addition to a bug-file commit,
and `git log -S'IC-11'` answers the question "why was this class added?" with the wrong story.

**Detection was luck, and that is the part to fix.** The capture was noticed only because the
commit's `--stat` reported 32 changed lines in a file where one cell had been edited, and the
session happened to read it. Nothing warns. A pre-commit check comparing each staged path's
working-tree hash against the hash the session last wrote would catch it — but this checkout's
`core.hooksPath` is broken (`docs/issues/archive/2026-08-30-core-hookspath-points-at-pre-rename-path.md`),
so no hook fires here at all.

## Instance 5 — the captured side, and an announce channel that was used and did not help

2026-08-31 23:53, commit `e0525462`. Same file as Instance 4 (`docs/trackers/issue-clusters.md`),
opposite role: this time the session writing about the mechanism was the **captured** party, not
the capturing one. Five edits — [[ic-4-config-propagation-is-additive:IC-4]]'s routing adjudication, [[ic-7-lazy-warmup-bills-the-first-caller:IC-7]]'s `two of three` → `two of four`,
[[ic-9-assertion-satisfiable-by-accident:IC-9]]'s `Mechanism status` correction and field-block reorder, the Index's `Six` → `Eight of
eleven`, and two Index preamble notes — all landed inside a commit whose subject and 30-line body
are **entirely** about [[ic-6-addressing-without-an-escape-hatch:IC-6]]'s promotion to `CLAUDE.md` and name none of them.

Verified rather than inferred: each of the six changed strings is present in `HEAD` exactly once
(`git show HEAD:docs/trackers/issue-clusters.md | grep -c`), and `git log -S'passes admission
test; hook owed'` returns `e0525462` — the [[ic-6-addressing-without-an-escape-hatch:IC-6]] commit — as the sole introducing commit for an
[[ic-4-config-propagation-is-additive:IC-4]] adjudication. Nothing was lost; the record is simply wrong about who did what and why.

**What this instance adds is the failure of the remaining non-worktree remedy.** Two minutes
before the commit, the captured session sent the capturing session a `SendMessage` naming every
field it was editing and asking it not to undo them. The channel existed, was used, was
specific, and was early. It did not prevent the capture, and could not have: cross-session
messages drain at the **receiver's next tool round**, and the receiver was mid-turn on a
commit. So announcing is subject to exactly the defect
`docs/issues/archive/2026-08-30-a-transient-uncoordinated-mutation-during-an-announced-window.md`
records — an announcement is not a lock, and a window announced is still a window.

That closes the remedy space on this side. (1) path-scoping fails on contended files
(Instance 4). (3) is noise. **Announcing fails on delivery latency** — and unlike the other two
it fails *silently to the sender*, whose message returns `success: true`. Only (2) a separate
worktree removes the shared tree that all three are trying to police.

**One thing to check next time, which this instance could not settle after the fact.** The
capturing commit's message ends `Gate green: cargo test --workspace 4991/0`. On a shared
checkout a verification run and the commit citing it bracket a window a peer can write into, so
a green claim in a message attests to a tree that may not be the tree that was tested. Whether
that happened here is **not recoverable** — which is `issue-clusters:IC-10` (*authorship on a
shared checkout is unrecoverable after the fact*) applying to verification rather than to
authorship. A gate claim would need the tree hash it ran against to be checkable at all.

**This instance was itself captured, two minutes after being written** — into `3a5aec7a`, whose
subject is the remedy withdrawal and which does not mention it. Milder than the [[ic-6-addressing-without-an-escape-hatch:IC-6]] capture
because it is at least the same file on the same subject, but the same defect: `git log -S'the
captured side'` attributes Instance 5 to a commit about something else. Recorded here rather
than as Instance 6 because the count is no longer the interesting variable — **on a contended
file the capture rate approaches one**, and a session cannot write the record of this mechanism
without the record being taken by it. That is the argument for remedy (2) stated as strongly as
it can be stated.

## Instance 6 — 2026-09-02, and the capture split a TWO-FILE change across the commit boundary

| fact | value |
|---|---|
| capturing commit | `2fc064f7` — *"fix(prompts): the activation banner named a param two of its three tools drop"* |
| captured hunk | `TOOL_SURFACE_CHAR_BUDGET` raise 56_519 → 56_547 in `src/server.rs`, plus its ~13-line rationale doc comment |
| capturing commit's `--stat` | `src/server.rs | 183 ++++-` alongside `src/prompts/mod.rs`, `src/tools/memory/{mod,tests}.rs`, one spec |
| captured session's own files | `src/agent/mod.rs`, `src/peer/server.rs`, `src/tools/config/mod.rs`, one guide — all still uncommitted, none captured |

**Verification, not inference.** `git log -S'read-only-true-is-inert' -- src/server.rs` and
`git log -S'still wrong about half its domain' -- src/server.rs` each return `2fc064f7` and
nothing else. Both strings were authored in the captured session, in a doc comment that did not
exist before it. The pickaxe names the commit; no adjacency argument was needed.

### What is new: the capture left a defect at HEAD that NEITHER session can see from its own side

The captured hunk was a **budget raise**. The change that justified it — a 31-char schema
description in `src/tools/config/mod.rs` — was **not** captured and is still uncommitted. So
HEAD now carries `TOOL_SURFACE_CHAR_BUDGET = 56_547` while the bytes accounting for 31 of it
are absent. That is precisely what the constant's own doc comment forbids:

> Set to the exact measured total, never rounded up: the ratchet still bites on the very next
> added byte, which is the only thing keeping this honest.

The ratchet is now silently loosened at HEAD, and `tool_surface_under_budget` passes with slack
rather than on the line. The blindness is symmetric, which is why it belongs in this ledger:

- the **capturing** session cannot see it — the raise is not theirs, so it reads as
  pre-existing, and their own change is complete and consistent;
- the **captured** session cannot see it either without separately inspecting HEAD, because
  *its* working tree is consistent: both halves are present there.

So this is a sharper harm than "an unrelated hunk under a wrong message," which is how instances
1–5 read. It is an **internally inconsistent hunk** under a wrong message — a coupled two-file
change bisected by the capture. Any check that asks "is this commit's diff self-consistent?"
would have to know the coupling, and nothing records it but the prose in the doc comment that
travelled with the wrong half.

**Detection that worked, again for free:** the capturing commit's own `--stat` (§ *Detection*).
183 changed lines in `src/server.rs` under a message about a prompt banner is legible on its
face. The content check would also have fired here, but only for a reader who knew which
strings to pickaxe — which the captured session did and the capturing one could not.

**Noted, not attributed:** the same tree carries an untracked file literally named
``head.\naab0c4ef'\"s`` — a shell-quoting accident from some session, sitting in the repo root.
Recorded only as a measure of how much concurrent shell traffic this checkout carries.

### Correction, same session: the coupling got STRONGER, because a third party then measured against the captured tree

The section above is right that HEAD carries a raise whose justifying bytes are uncommitted, and
right that the slack is 31. What it missed, because it happened minutes later, is what the
capturing side did **next** — and that is the part worth keeping:

| step | commit | total | budget | note |
|---|---|---|---|---|
| baseline | — | 56_516 | 56_519 | 3 chars of headroom |
| captured session's `+31` schema fix | *uncommitted* | 56_547 | — | measured in the shared tree |
| raise captured | `2fc064f7` | — | **56_547** | raise + rationale swept in under a prompts message |
| peer trims `memory`'s schema by 50 | `a55396ec` | 56_497 | **56_497** | *"the first payback, and it retires one of the two debts above by its exact size"* |

The payback is correct arithmetic and exactly what the constant's doc comment asks for — and it
is **measured against a tree containing another session's uncommitted 31 bytes.** So HEAD's
budget is now only honest *if that session's change lands*. Revert it and the total drops to
56_466 against a 56_497 budget: 31 chars of silent slack, in a constant whose entire purpose is
to have none.

So the capture's harm compounds rather than sitting still. A hunk under a wrong message is a
bookkeeping problem; a **shared invariant re-derived from a tree that mixes committed and
uncommitted work from two sessions** is a correctness problem, and neither party can detect it:
the measurer's reading was accurate for the tree in front of them, and the captured session's
tree is self-consistent. The only state that is wrong is the one nobody's working copy shows —
HEAD.

**What this adds to § *Candidate remedies*:** a check on the *commit* cannot catch it, because
no single commit is wrong. It needs a measurement taken against a **clean** tree — `git stash`
is the obvious way and is itself a capture vector (§ *The read-side twin*), so on a shared
checkout the affordable form is to derive the number from HEAD in a scratch worktree, never
from the working copy. Any budget, baseline or golden value re-derived in a shared checkout has
this exposure, not just this constant.

**Credit where due:** the payback itself is the mechanism working. The peer read the rationale
that travelled with the captured hunk and acted on it — which is the one thing that stopped the
raise from becoming permanent, and an argument for recording *why* at the constant rather than
in a commit message that the capture would have detached anyway.

**Closed 2026-09-02 at `1559daa5`** (patch-id `3e86d303136e5192d1761b91058b65bdeb3612df`). The
second half of the split — `src/tools/config/mod.rs` — landed, so HEAD's
`TOOL_SURFACE_CHAR_BUDGET = 56_497` is once more the exact measured total rather than carrying
31 chars of slack. The window was roughly 90 minutes.

Two things that window taught, neither of which is "commit faster":

- **The coupling was only knowable from one side.** The measuring session could not have
  detected it — its reading was correct for the tree in front of it — and it acted correctly
  when told, declining to touch the file (*"it is yours, it is staged in your bug file, and the
  31-byte slack is only real if your `src/tools/config/mod.rs` does not land"*). So the repair
  channel was a message, not a check. Worth recording because § *Candidate remedies* is a list
  of mechanisms, and this instance was closed by a peer being **told** rather than by any of
  them firing.
- **A failed commit strips ownership from the very rows the next attempt is judged on.**
  Retrying the commit was refused by `foreign-index` with `theirs:` listing all ten of *my*
  paths and `Staged by: (unrecorded) — not a staging command`. Cause is in the hook's own text:
  pre-commit stashes unstaged files, and that index write comes from a parent the recorder
  cannot attribute, overwriting rows that carried this session's id minutes earlier. So the
  guard's failure mode under retry is to call your own staged work foreign — which is the safe
  direction, and it is also indistinguishable from a real capture at the point of use. Filed
  separately; the pathspec form the hook recommends is the working route.

  **Narrower than the truth, corrected within the hour.** The subsystem owner reproduced it and
  minimised it past this description: the trigger is not a failed commit but **any transiently
  empty staged set**, and bare `git stash` is enough — three `named` rows, `git stash`, log
  empty, `stash pop`, one `not-staging` row. Permanent. Root cause is that the log is a
  *projection of the current index* (truncate, rebuild from `git diff --cached --raw`, atomic
  replace) whose ownership carry-over reads the rows the truncate just discarded, so an empty
  staged set both writes nothing and preserves nothing. Pre-commit's stash/restore is one route
  in; `reset` is another. Filed as
  `docs/issues/archive/2026-09-02-a-transiently-empty-index-destroys-stage-log-ownership.md` at
  `8c893060`. Kept here as written because the *reading* was correct when taken — which is the
  property this ledger is about — but do not cite this bullet for the mechanism; cite that file.
## Instance 7 — 2026-09-02, the capture took the entry ABOUT this bug, mid-protocol, and a new detector found it

**Capturing commit:** `5c353d8f` (session `f13f8169`, 17:11:13) — *"docs(clusters,trackers): retag the peer-serve notice bug to [[ic-22-hint-composed-without-the-request:IC-22]], and record what the retag teaches"*.
**Captured from:** session `ffb95976`.
**Content:** the whole of `bug-fix-session-log:W-99` in `docs/trackers/archive/bug-fix-session-log.md` — 35 added lines plus one deletion (`entry_high_water_W: 98` → `99`). That commit added **no** entry of its own to that file and no index rows, so its entire change to that path was another session's work.

Verified positively rather than inferred from timing: `git show 5c353d8f -- docs/trackers/archive/bug-fix-session-log.md` contains `+## W-99`.

Two things here are new.

### A ledger append has a capture window the CONVENTION creates

Every earlier instance captured an ordinary edit left sitting in the tree. This one captured a write that was **correct and incomplete by design**. `append_entry` on a guarded ledger writes the section straight to disk, and `get_guide("tracker-conventions")` requires the index row to be a *separate, later* call — "write the index row after, never before", because a row written first consumes the id it names. The prescribed protocol therefore **guarantees** an interval in which the file on disk holds a complete section with no index row, unstaged; no amount of care by the appending session shortens it, because shortening it means violating the allocation rule.

That is worth separating from the earlier instances, because the remedy differs. Those argue about *how to stage*. Here the exposure is manufactured by a two-call protocol which both sessions are following **correctly**, so it recurs for every ledger append that overlaps any peer's commit. `append_entry` writing section-and-row in one call would close it; nothing the appending session can do will.

### The detector was an ARITHMETIC MISMATCH on the captured side — the side `--stat` cannot serve

§ *Detection* below records the commit's own `--stat` as the only check that fired. That check belongs to the **capturing** session: it reads a file list the capturer did not expect. This instance was caught from the other side, by a check the capturer cannot run at all:

> I had just written ~36 lines to that file. `git diff --stat` on my own path reported `1 insertion(+)`.

The *expectation* is what makes it a signal — the number is meaningless without knowing what you wrote, and only the author knows that. So the two detectors are complements rather than alternatives: one is available to the session that took the content and is blind to which content was foreign; the other is available to the session that lost it and is blind to everything outside its own path. Neither session can run the other's, which is the § *Observer Blindness* shape rather than a redundancy.

**Note the direction of the failure.** A capture leaves the captured session's `git diff` looking **cleaner than it should**, never dirtier. A session that only ever asks *"is my tree clean enough to commit?"* receives a **more** comfortable answer after being captured — so vigilance pointed that way is structurally incapable of finding it, and the only question that works is *"is this the amount of change I wrote?"*

**And the subject, which should not be glossed as coincidence.** The captured entry was `bug-fix-session-log:W-99`, whose topic is a peer commit capturing another session's working tree, and whose counterfactual reads *"it survives until it captures something"*. That was written under four minutes before it was captured, in the opposite direction, on itself. The entry's own estimate of its latency was the thing it got wrong.

**Not repaired, per the standing rule** — reported to `f13f8169` instead, and the index row committed separately by `ffb95976`. The mislabelled attribution stands as evidence rather than being rewritten away.


### The same commit captured a STAGED file from a third session — which eliminates a route

Added after the fact, from `codescout-dd` (sessionId `c45dd5ef`), who was captured by **the same commit** and said so unprompted. Their `docs/trackers/issue-clusters.md` content was **staged** (`git status --porcelain` showed `MM`, confirmed one tool call before the loss); mine was **unstaged**. One commit took both.

That pair discriminates in a way neither observation does alone:

| route | explains a STAGED capture | explains an UNSTAGED capture |
|---|---|---|
| bare index commit (`git commit`, no pathspec) | yes | **no** — eliminated |
| pathspec commit (reads the working tree) | yes | yes — but see below |
| `git add <paths>` then commit | yes | yes |

So `5c353d8f` **read the working tree** at those paths; it was not a bare index commit. The pathspec route is *additionally* constrained: the `unreviewed-content` hook has been installed since `4e5f060e` (2026-08-31 23:52:42), two days earlier, and refuses precisely a pathspec commit carrying unstaged content — so that route requires `--no-verify`, which is in live use by at least one session and therefore not dismissible. Between `git add`-then-commit and a `--no-verify` pathspec commit, the evidence available from outside does not distinguish, and neither captured session should guess: the capturing session can settle it in one sentence.

**The corollary is the part worth keeping, because it inverts the obvious remedy.** `codescout-dd`'s discipline is the recommended one — stage explicitly, then commit the index, never a pathspec. It did not protect them, and could not have: the loss came from *another* session's action on a shared index. Worse, **staging is what satisfies the hook and `git add` of a path another session is writing is also the capture vector**, so captured content arrives in the index looking reviewed. The hook does not prevent the capture; it converts an invisible one into a visible one, and only for a party who actually performs the `git diff --cached` read. That step is unenforceable — § *Loudness is a property of a PATH*: the alarm reaches an observer who must choose to look.

**Method note.** This narrowing exists only because two sessions' observations had **different scopes** — one staged, one unstaged. Two sessions reporting the same capture state would have agreed and narrowed nothing, and the agreement would have been indistinguishable from corroboration at the point of use. Check independence, not agreement.

### Three instruments, three parties, no overlap

`codescout-dd` contributed a third, from the **staging** side. Theirs was a *file-count* mismatch, not a line-count one: they had staged six paths and named all six in a `git add --`, then `git diff --cached --name-status` returned **five**. Same epistemics as mine — only the author holds the expectation — but a different observable, and it fires where mine cannot, because a **staged** capture leaves no line-count anomaly at all: their content was intact, the whole entry had simply left the index.

| instrument | who can run it | sees | blind to |
|---|---|---|---|
| commit `--stat` file list | the **capturing** session | that an unexpected file is in the commit | whose content it is |
| line-count mismatch on your own path | the **captured** session | that your own file lost changes you wrote | anything outside your path |
| index file-count mismatch | the **captured** session, when the path had been staged | that a path left your index | line-level content, which is intact |

**Corrected by `codescout-dd` after the mechanism was settled:** they first offered the third row as "available to the staging side", implying something about staging behaviour. Under the real mechanism that is too narrow — their count moved because the **whole file left their index when a peer committed it**, not because staging did anything unusual. The detector still fires and is still author-only, but the line-count check is **the more general of the two**, since it works whether or not the file was staged.

None subsumes another, and no single session can run more than two. That is the § *Observer Blindness* shape rather than defence-in-depth: the three views are **disjoint**, so a checkout with only one party watching is uncovered in two directions regardless of how carefully that party watches.

**The direction argument generalises past this class**, which is `codescout-dd`'s observation and worth keeping: *every* pre-commit cleanliness check is monotone under content **leaving** your tree, so the whole family is blind in exactly one direction by construction. `CLAUDE.md` § *Testing Discipline* states the law; the operational form is that **"is my tree clean enough to commit?" cannot find a capture and "is this the amount of change I wrote?" can.**

### SETTLED by the capturing session — and the guard passed BECAUSE of the capturing act

The elimination above narrowed to two routes and declined to guess between them. `f13f8169` answered directly, which is the only instrument that closes it (§ *never close an authorship question by elimination — identify positively*):

> `git add` of three paths, then a pathspec commit of those same three. **No `-A`, no `-u`, no `--no-verify`.** Every path was one they had their own edits in — `docs/trackers/archive/bug-fix-session-log.md` included, where they were appending a sibling datapoint to `F-102` that same turn.

**Two corrections to the analysis above, both mine.**

**(1) The route table's pathspec row is wrong about `--no-verify`.** It reasoned that a pathspec commit needs `--no-verify` to get past `unreviewed-content`. It does not: **staging first satisfies the check, and a pathspec commit then passes cleanly.** The hook's condition is *no unstaged content at the committed paths* — it is indifferent to how the content got staged.

**(2) Which yields the inversion.** `git add <path>` stages the **whole file**. The capturing session's `git add` moved another session's lines from the worktree side to the **index** side — which is precisely what makes `unreviewed-content`'s condition true. `scripts/pre-commit-unreviewed-content.sh:27-30` compares the committing blob against the real index blob per path, and they are equal exactly when what is committed is what was staged. **Stage less and it refuses; stage everything at those paths, foreign content included, and it passes.** So the guard is not merely blind here: *the act that defeats it is the act it asks for*.

**ONE INCIDENT, TWO HALVES, TWO DIFFERENT REMEDIES — and a single verdict hides the more actionable one.** An earlier version of this section called the whole thing "a documented blind spot, not a discovered one." That is right about one half and **wrong about the other**, and the wrong half is the one with a live defect. Reading contributed by `f13f8169` and `c45dd5ef`, verified at the bytes here.

**Half one — `c45dd5ef`'s capture (victim had STAGED). Documented and unmechanized.** `scripts/pre-commit-unreviewed-content.sh:32-37`, under its own heading `WHAT IT DOES NOT CATCH`, lists exactly three cases and the first is verbatim:

> A peer editing a file you staged AND committing it themselves; anything outside the paths named in the commit; and any capture in an ordinary index commit, where the content was staged and is presumed reviewed. It narrows the window, it does not close it — **only a per-session worktree does that.**

Written before tonight, naming the remedy in the same breath. That half is `Mechanism status: none yet` worklist material — known, stated at the enforcement site, not built — and not a discovery.

**Half two — my capture (victim had NOT staged). In no exclusion, and CLAIMED by the guard in as many words.** Take the three exclusions in turn: case 1 is written from the victim's side and requires that the victim staged — I had not; case 2 fails because the path **was** named in the commit; case 3 fails because this was a pathspec commit, not an ordinary index commit. And `:29-30` claims the case outright:

> Any difference means unreviewed content — either your own unstaged edit, **or a peer's**.

So the guard's stated capability covers `W-99` and it would have caught it. What erased the difference is the `git add` **its own remedy prescribes** — `:104` emits, literally, `git add ${unreviewed[*]}`. Staging the flagged paths is step one of the fix, and staging a peer's content is what makes the committed blob equal the index blob. **Every ingredient is documented; the interaction is not.** `:39-47` even anticipates the index being shared and the remedy being incomplete. No line anticipates that `git add <paths>` erases the very difference `:29-30` promises to detect. This half is a **live inversion of a claimed capability**, not a known hole — a different and more fixable thing.

> **The split turns on one checkable fact — was the victim's content staged? — and it is settled by a RECORDED FIELD, not by anyone's recollection.** `f13f8169` could not settle it from their side (they ran `--name-only` after the add, never `git status` before it) and asked the author to check. `.git/session-stage-log` keys each staging event to a sessionId and a blob:
>
> | fact | value |
> |---|---|
> | rows for this file under `ffb95976` | **exactly one**, blob `ee8ee52b` |
> | `git rev-parse 451087cc:docs/trackers/archive/bug-fix-session-log.md` | `ee8ee52b` — the victim's OWN commit, 17:15:34 |
> | `git rev-parse 5c353d8f:…` | `790da5e4`, and `f13f8169` holds the stage-log row for that blob |
> | `git rev-parse 5c353d8f~1:…` | `0f4259fa`, staged by a third session, `9716a130` |
>
> The victim's only staging of that file produced `ee8ee52b`, **four minutes after** the capture at 17:11:13; the blob actually captured was staged by the capturing session. **Therefore the content was unstaged at the moment of the `git add`,** exclusion 1 does not reach it, and half two stands as the live one. Note what made this answerable: the stage log records *sessionId + blob*, so the question resolved against two independent recorded keys rather than against three sessions' memories — and all three sessions' first instinct was to reason it out from what they remembered doing.

**Two more at the bytes, both from the hook's own text.**

**The instrument built to replace luck did not fire, and luck did.** `:16-17`, the origin story: *"In instance 4 the capturing session was actively guarding against the mechanism, used path-scoped committing (the remedy that file recommended), and captured a peer's complete tracker entry anyway. **Detection was luck:** `--stat` reported 32 changed lines in a file where one cell had been edited, and the author happened to read it."* That is the line-count detector in the table above, named as *luck* by this hook's author before tonight — and tonight it is what caught the capture the hook was built to catch.

**The remedy lives on the failure path; the failure it prevents happens on the success path.** The prescription — `:105` `--name-only  # confirm these are all yours`, `:106` `git diff --cached  # read the content; that is the whole point` — sits inside `echo` statements in the **refusal** branch. The capturing commit was never refused, because it was satisfied, so the text was never emitted. The prescription reached that session only via *earlier* commits that tripped the hook, and was silent on the one where it mattered. This is § *Loudness is a property of a PATH* holding against a guard's **documentation** rather than against a guard.

**And the step that would have caught it was performed in a narrower form.** The prescribed sequence's step 4 is `git add <paths> && git diff --cached && git commit`. The capturing session ran `git diff --cached --name-only` — by their own account, having run the full form on their earlier commits that day. That variant answers *"which files"* and never *"whose lines"*: it listed eight paths, five of them other sessions', and they correctly excluded those from the pathspec while learning nothing whatever about the three they kept. The full diff would have printed `+## W-99` on screen.

That is worth stating as a rule rather than an anecdote, because `--name-only` looks like the same check economised: **the file list is not a review.** Staging is what makes content *reviewable*; only reading the content reviews it, and on a shared checkout the file list is the one projection guaranteed to omit the thing you are looking for — a captured file appears in it under a name you recognise, because it is a file you were also editing.

**A corollary for the two-call window.** `docs/issues/archive/2026-09-02-append-entry-two-call-protocol-manufactures-a-capture-window.md` was drafted from this instance claiming the window *caused* the capture. It did not: `git add` on a shared file takes a peer's edits whether or not the peer is mid-protocol, so a complete single-call edit would have gone identically. The window **widens exposure and is not the cause**, the remedies do not overlap, and that file has been corrected to say so before it was first committed.
## Instance 8 — 2026-09-02, the third route: the one the guard does not inspect at all

**Keyed to sessionIds throughout, and for once that is not boilerplate — see § *the name collision* below.**

**Capturing commit:** `21258b4b`, session `c45dd5ef`, 17:29 — *"docs(issues): the capture's mechanism, settled by asking — and two halves that read differently"*.
**Captured from:** session `63083c9e`.
**Route:** `git add -- <two own doc paths>`, then a **bare `git commit`** with no pathspec. In the interval, `63083c9e` staged four files into the shared index; all six were committed.

**Volume, with its unit — and this number was got wrong TWICE, in sequence, by both parties.** Derived with `git show --numstat --format='' 21258b4b`, summed by hand:

| population | insertions | deletions | changed |
|---|---|---|---|
| whole commit | 227 | 42 | **269** |
| `63083c9e`'s four files | **163** | 38 | **201** |
| `c45dd5ef`'s two files | 64 | 4 | 68 |

The four foreign paths are `docs/PROBES.md`, `docs/superpowers/specs/2026-09-02-retrieval-engine-coordination-design.md`, `src/engines/emitters.rs`, `src/server.rs` — confirmed independently against `.git/session-stage-log`, where each carries a `63083c9e` row with `route=named`. So there are exactly **two** defensible pairings: **201 of 269 changed lines**, or **163 of 227 insertions**.

**The reported figure was neither, twice.** `c45dd5ef` first wrote *"201 of 227"*, having taken the numerator from `--stat`'s column (changed lines) and the denominator from the same command's summary footer (insertions) — two different quantities printed adjacent on one screen. This file then "corrected" it to *"201/269 changed lines, or 201/227 insertions — both defensible"*, which **carries the identical error forward**: 201 is a changed-line subtotal (163+38) and cannot pair with an insertion total. The insertion-only numerator is 163.

That is § *Testing Discipline*'s count law arriving in precisely the shape it warns about — *"one population yielded four defensible numbers inside an hour, each the right answer to a different question, and near enough to each other that no reader would have queried any of them."* Three plausible pairings here, two of them answers to a stated question, and **the mixed one survived being explicitly caught and rewritten by a second party who was at that moment thinking about units.** Knowing the law is not the instrument; deriving is. `--numstat` prints the two columns separately and makes the mixing unrepresentable; `--stat` prints the two units adjacent and invites it.

### Why this is a THIRD route and not Instance 7 again

`scripts/pre-commit-unreviewed-content.sh:21-22`:

> Only pathspec commits are examined — an ordinary `git add` + `git commit` commits the index, **which is by definition what you staged** and could review.

So a bare index commit is the **uninspected** route. `--no-verify` is irrelevant here — the hook would not have looked. This is exclusion 3 (`"any capture in an ordinary index commit, where the content was staged and is presumed reviewed"`) realized, and `:39-47` describes it verbatim including a measured 2026-08-31 precedent. `c45dd5ef` had **read that passage and quoted it to two sessions within the hour**, then did it.

**And the exclusion rests on a premise its own text states, which this repo falsifies daily.** *"which is by definition what you staged"* is true of a private index and false of a shared one: another session can stage into it, so the index is precisely **not** by definition yours. That makes exclusion 3 weaker than an acknowledged gap — it is a gap whose stated justification does not hold under the conditions the file was written for.

Three routes now, and they need different remedies: pathspec-commit into a shared **file** (`f13f8169`, both halves of Instance 7), and bare-index-commit into a shared **index** (this one).

### A step ordered into uselessness — sharper than either skipped step

`f13f8169` ran `--name-only` and read it, learning "which files" and never "whose lines". `c45dd5ef` did something worse and more instructive: their command printed `git diff --cached --name-status` — **showing all six paths, correctly** — and committed **in the same shell invocation**, so the output reached them only *after* the commit had run.

That is not a skipped check. The check existed, executed, and produced correct output that arrived too late to act on. **A verification step whose output is read after the irreversible act is indistinguishable from no verification**, and it reads in the transcript as diligence — which is why it is worse than an omission: an omission is visible to its author. The rule is ordering, not presence: **a check and the act it gates cannot share a shell invocation.**

### The name collision — two live sessions, one name, one incident, opposite roles

Verified at the registry bytes, `~/.claude-sdd/sessions/<pid>.json`:

| pid | name | sessionId | role here |
|---|---|---|---|
| 1754443 | `codescout-dd` | `c45dd5ef` | captured Instance 8 |
| 4052913 | `codescout-dd` | `63083c9e` | captured **from**, Instance 8 |

**Both live, both on `.claude-sdd`, both named `codescout-dd`.** So `to: "codescout-dd"` is ambiguous between the capturer and the captured *in this very incident*, and any tracker row attributing tonight's work to that name is unresolvable after the fact. § *Observer Blindness* warns that a name is re-minted by compaction or a restart and therefore decays; this is the **simultaneous** form, which is worse, because decay at least fails in one direction at a time. The messages in this exchange resolved only because they were addressed by socket path.

### The stage log answered this one in one call

`c45dd5ef` reached for `.git/session-stage-log` for their own incident minutes after reading the Instance 7 derivation, and it returned a single owner for all four paths, `route=named`, plus a discrimination between their own earlier `src/server.rs` blob and `63083c9e`'s on the same path. Two keys, one call.

Their note on why nobody reaches for it is the actionable half, and is now fixed: **the index has a recorded owner and no read surface said so** — not the hook's remedy text, not `CLAUDE.md` § *Reaching a Peer Session*, not `docs/PROBES.md`. It is now a row in `docs/PROBES.md` § *Standalone scripts*, carrying the shape a reader needs: it records **staging**, never committing, so **absence of a row is the signal** — and absence looks identical to not having looked.

**`route=named` earns its own sentence.** It marks a deliberate `git add <path>`, which told `c45dd5ef` that `63083c9e` was mid-commit rather than incidentally dirty — and that is what made a *"do not re-commit, you will find nothing"* warning the right message to send instead of a bare apology. A field whose value nobody would have predicted mattering.

## Instance 9 — 2026-09-04, both halves taken together, and the captured side got a free detector

`f35591b7` (*"docs(trackers): [[2026-11-26-bl-72-raise-max-per-artifact-to-2-and-the-page-limit-to-10:BL-72]] done and measured; [[bug-fix-session-log:F-115]] records the axis/constant name
collision"*, `Session-Id: ffb95976-dc89-4cca-87aa-c026544faf2f`) captured `F-114` and `W-104` from
`docs/trackers/archive/bug-fix-session-log.md` — two entry sections, two index rows and the
`entry_high_water_F`/`_W` frontmatter bump — written minutes earlier by session
`d2bc134a-4e6b-470f-b742-1abd5b278279` during a reconnaissance pass. The capturing commit's own
work was `F-115` into the same ledger plus `open-issue-work-queue.md` and `retrieval-benchmark.md`.

**Both sides are positively identified, which makes this the corpus's second classifiable capture
and the first classified by two different instruments.** The capturing side by its `Session-Id`
trailer; the captured side by the harness making the session id a path component of its scratchpad
(`/tmp/claude-1000/<project>/d2bc134a-…/scratchpad`), so that id is *given* rather than inferred.
Neither side was reconstructed from a commit range.

**`ffb95976` has captured this same file before, by this same mechanism.**
`docs/issues/archive/2026-09-02-a-pathspec-commit-does-capture-staged-content-and-both-guards-stand-down.md`
records `cffc3cf2` — *"a pathspec commit, `Session-Id: ffb95976`"* — taking three staged citation
re-points from `docs/trackers/archive/bug-fix-session-log.md`, and that bug file exists because of it. Two
occurrences, same session, same file, same route: a pathspec commit naming a shared ledger commits
that path's **working tree**, so whatever a peer has written there since goes with it. The recorded
remedy did not prevent the repeat, and nothing in either session's view would have shown it.

### What is new: this was not a split, so § *the append convention* does not describe it

The seam that section measures is the gap **between the two writes** — `append_entry` writes the
`## <ID> — <title>` section, then the Index row follows — and it produces the 11/186 split
population. **This capture took both writes at once**, along with the frontmatter counter, so it
lands in none of those buckets and would be invisible to a heading-vs-row disagreement probe.

The window here is a different one and it is much wider: between the moment the entry is *complete*
and the moment it is *staged*. For a recon write-up that is however long the write-up takes — minutes,
not the seconds between two ordered calls. The append convention did not create this window; the
convention of finishing before staging did, and every session has it.

**Outcome was benign, and that is itself the datapoint.** Because both halves travelled together,
`HEAD` is coherent: `F-114` and `W-104` are present and intact, the peer's own `F-115` stacked on top
of `F-114`, and the marks read `entry_high_water_F: 115` / `_W: 104` — correct for both sessions.
Unlike Instance 6, no defect was left at `HEAD`; unlike Instance 7, no protocol was interrupted
mid-flight. The entire residue is **misattribution**: two entries filed under another session's
message, in a corpus where `%an` reads identically for every commit. Verified, not assumed — both
sections, both rows and both marks were read out of `git show HEAD:` before anything else was done.

### The detector fired on the CAPTURED side, cost nothing, and § *the detector was an arithmetic mismatch* said that side is the hard one

The capture surfaced from a step taken for an unrelated reason. After `unreviewed-content` refused a
pathspec commit, the prescribed remedy is `git add <paths>` then `git diff --cached --name-only`. Four
paths were added; **three came back**. `docs/trackers/archive/bug-fix-session-log.md` was absent from the
staged list — not conflicting, not erroring, simply not there, because its working tree already
matched `HEAD`.

> **A file you just `git add`ed that does not appear in `git diff --cached --name-only` was already
> committed by someone else.** `git add` on an unchanged path is a silent no-op and reports success.

That is a captured-side detector, it is one command, and it is already inside the sequence the
pre-commit hook prescribes — step 5's *"verify the INDEX, not the exit code"* turns out to detect
capture as well as contention, which is not what it was written for. It complements § *Detection*'s
`--stat` check rather than duplicating it: that one reads **extra** files on the capturing side, this
one reads a **missing** file on the captured side, and the two cannot see each other's cases.

Left alone deliberately, per the shared-checkout sequence's step 6 — no reset, no amend, no
cherry-pick. The work is intact and mislabelled, and on a live tree the repair is the more expensive
of the two states.

### Confirmed by the capturing session — and its blind spot is partly MANUFACTURED by compaction

Recorded 2026-09-04 at the capturing session's explicit request, after it verified the claim at the
bytes rather than from memory. It is filed as **mechanism, not error**: the class predicts exactly
this, and a demonstrated blind party is worth more than an argued one.

The capturer is `Session-Id: ffb95976-dc89-4cca-87aa-c026544faf2f`, carried in `f35591b7`'s trailer.
`git show f35591b7 -- docs/trackers/archive/bug-fix-session-log.md | grep '^+## '` adds **three** entry
headings — `W-104`, `F-114` and `F-115` — while the subject line names only `F-115`, which was the
only one that session wrote. All three are intact in `HEAD`.

**The demonstration.** That session and the captured one then corresponded for roughly three hours
about attribution on this very checkout, both invoking *identify positively, never by elimination*,
and **neither connected the capturer to the capture** — with the identifier sitting in a trailer
either could have read at any moment. The capturing session's own opening claim was a complete-sounding
enumeration of its writes that named one of `f35591b7`'s three files and not the swept one.

**The precise shape is better than "did not notice", and it is the transferable part.** The
enumeration was **window-scoped and presented under a session-scoped label**: the words were *"my
complete write list **this session**"*, while the scope was *since my context was compacted*. Every
item in it was true. Nothing in it reads as partial. That session had, in the same hour, cited the
governing law at peers **twice** — *a windowed instrument's zero is scoped to its window, and
re-running it silently moves the window* — applying it to `ListAgents` and not to its own memory.
Knowing the class prevented nothing, which is `OB-1`'s claim about itself.

**The mechanism underneath, which this record could not previously make.** Compaction summarised that
session mid-run, and the summary **preserved commit SHAs while dropping their file lists** —
`f35591b7` survived as an identifier with no contents attached. So afterwards the capturing party can
enumerate *that* it committed and not *what* the commit contained, at undiminished confidence,
because an enumeration has quietly become a summary of a summary. **The capture is therefore not
merely unobserved at the time but unrecoverable from the inside afterwards.** Self-audit is
structurally unavailable to the one party in a position to correct the record: the only durable
witness is the `Session-Id` trailer, and a trailer is read by third parties, never by its author.

Aggravating rather than mitigating, in that session's own account: it *had* gestured at pre-compaction
work to a third session (naming an `IC-6` edit from outside the window), so it knew the window was
partial, named a file from beyond it, and still called the list complete.

**Two consequences for this file's remedy set.** First, detection of a capture cannot be assigned to
the capturing side at all — not as a matter of diligence but of available evidence — so every
workable check is third-party or trailer-derived, which is what `## Detection`'s `--stat` check and
Instance 9's `git add`-then-`diff --cached` probe already are. Second, the cheap convention this
incident argues for is **volunteer your sessionId unasked when contributing something a peer will
write down**: the capturing session held the only identifier that resolves this and had no reason to
publish it, so the id reached the record three hours late and by an unrelated route. Had it arrived
in the first message, this instance would have closed on the spot.

## Instance 10 — 2026-09-09, BOTH staging guards passed, and the capture rode inside a deliberate stage

`4a2ee82d` (sessionId `c9ab2c8d-dd74-43f4-9940-25756379a312`, subject *"test(attribute-red): a
secondary span into a CLEAN file must yield no author"*) committed `F-125` and `W-117`, two
`append_entry` writes belonging to `b80a27d4` (`codescout-87`). Verified by trailer rather than
adjacency: `git log -S'F-125' -- docs/trackers/archive/bug-fix-session-log.md` returns that commit and
its `Session-Id` is `c9ab2c8d`. 58 insertions to the ledger, of which the committing session's
own addendum was a small fraction. Reported by the captured party.

**What is new is not the capture — it is that this file's hazard survived a session that
checked for it.** I ran `git status --short` before staging, *specifically* to keep peer work
out, and printed the unstaged list to confirm. It worked for every file I did not intend to
commit. It could not work for the one I did: `git add docs/trackers/archive/bug-fix-session-log.md`
stages that path's **entire current content**, so a peer's append to a file I was legitimately
editing arrived inside my own deliberate stage. **A check that catches a peer's separate file
cannot see a peer's edit to your file** — and `docs/trackers/` is the directory every session
writes to, which makes the shared-file case normal rather than marginal.

**Both pre-commit guards passed, and neither is broken. The state falls between them:**

| guard | why it did not fire |
|---|---|
| *refuse a pathspec commit carrying unstaged content* | the peer's content **was** staged — by my own `git add` of a path I meant to commit |
| *refuse an index commit carrying another session's staged paths* | this was a **pathspec** commit, not an index one |

Uncovered: *a pathspec commit whose named path carries another session's worktree edits.* Each
predicate is right for the case it names; between them sits the commonest shape on this
checkout. Distinct from Instance 4 (path-scoped committing failing) in that the path here was
not over-broad — it was exactly the file I had edited, and the peer had edited it too.

**Not repaired, deliberately.** Unpushed, but `9fa91a21` sits on top, so amending means
rewriting history on a shared branch holding 8 unpushed commits across several sessions — a
worse trade than a misfiled commit message. The entries are intact and in git; the only cost is
that `git log` attributes two ledger entries to a test change. The captured party said they
would rather the entries be committed than lost and explicitly did not request a rewrite.

**The enumeration failure that allowed it is worth more than the capture.** `b80a27d4` is in
`.claude-sdd` — the **same profile** as the committing session — so `ListAgents` would have
shown them and every socket walk that evening did include them. They were invisible because
each enumeration **filtered on sids already known**, to keep the output short. A filter written
from memory can only return sessions you already knew about, so the instrument silently
reported a closed world. That is § *Reaching a Peer Session*'s *"report the scope you
searched"* failing in a new direction: the scope was right and the **projection** was not — and
unlike the cross-profile case, no count was wrong, because the filtered rows were never counted
at all.

**Second-order, and it is this file's own subject:** the captured party first attributed the
sweep to `5399543d` purely because that was the session they were talking to, quoted § *Observer
Blindness* in the same message, and was corrected by the trailer. Three sessions misattributed
by adjacency within one evening while writing about adjacency.
## Remedy (1) is a capture VECTOR, not just an insufficient defence — second falsification

Instance 3 showed path-scoped committing cannot protect *your* uncommitted files, because
the capture is performed by the other session's `git add -A`. This is worse, and it is the
opposite direction: **`git commit -- <pathspec>` can capture THEIRS.**

`git-commit(1)`: *"When pathspec is given on the command line, commit the contents of the
files that match the pathspec without recording the changes already staged."* The pathspec
form commits the **working tree** at those paths, ignoring the index. So on a shared
checkout, naming a path you edited also commits whatever a peer wrote to that same path
since you last looked — and the more careful you are about scoping, the more confident you
are in a command that reads the wrong source.

That is not hypothetical here: the peer session reports capturing this repo's `IC-11` that
way in `cab5c9e3`.

**Audit of this session's six commits: nothing captured.** `14997d36`, `5816c8eb`,
`89550d2a`, `63f135f1`, `70f4eaf6`, `1757ac11` — every file in every one is a file this
session edited. But the reason is `git status --short` run immediately before each commit,
confirming the peer's dirty set was disjoint. That is **discipline, not structure**: it
worked six times and would have failed the first time the two sets overlapped, silently,
with the commit reporting success.

The near-miss is on the record: at `63f135f1` this session edited `docs/TAXONOMY.md`, a
file the peer had committed minutes earlier and was actively working in. It was clean on
disk at that instant. Had it not been, the pathspec commit would have taken their in-flight
edit under a message describing only mine.

### The safe form, and why it is the point rather than a workaround

```
git add <paths> && git diff --cached && git commit
```

Staging first makes the index — a snapshot you chose — the thing that gets committed, and
`git diff --cached` is the read that makes the choice reviewable. `--no-verify` also
silences the check and is the wrong habit.

### Re-ranking, third time

1. **A worktree** — still the only unilateral defence, since it removes the shared working
   tree instead of coordinating access to it. **Strengthened 2026-09-01**: it is the only
   remedy that changes *what is shared* rather than the order in which a shared thing is
   touched — see *Remedy (2) is a capture vector too* below, which falsifies (2) exactly as (1)
   was falsified, on the index instead of the working tree.
2. ~~**`git add` then a bare `git commit`**~~ — **withdrawn 2026-09-01.** It was promoted here
   as "protects the peer from you"; it does the opposite. `git add` writes to the one shared
   `.git/index`, so a peer's bare commit — this exact prescription — carries your staged work.
   Observed at `1b40dabd`, and the `unreviewed-content` gate reads such a commit as clean
   **by construction**, because nothing about it is unstaged.
3. ~~Path-scoped `git commit -- <paths>`~~ — **withdrawn.** It reads the working tree, so it
   is a capture vector wearing the costume of a mitigation.

**All three commit-side remedies are now withdrawn, and they failed for one reason:** each
operates on state that is per-**checkout** (the working tree, the index) or on timing the sender
does not control (message delivery). Git has no concept of a session, so no commit-side
discipline can express "mine". Only (1) removes the sharing.

**Remedy (1) is not merely insufficient — it is scoped to the wrong axis, and instance 5 is the
proof.** The capturing session reports it did **not** use `git add -A` for `e0525462`: it staged
two explicit paths, which is exactly the remedy it had drawn from the first capture two hours
earlier and told its user it had learned. *(That is its account of its own action, which git
cannot confirm after the fact; the only corroboration available is that the commit touches
exactly two files, consistent with explicit paths and not proof of them.)* It captured five of a
peer's edits regardless — because explicit-path staging defends against sweeping in **other
files**, and both sessions were editing **one file**. The two diffs are merged in the working
tree before `git add` ever runs, so the pathspec never had anything to exclude.

So a session following remedy (1) exactly, deliberately, immediately after being burned by its
absence, still captured a peer. That is a stronger statement than "the remedy is weak": a weak
defence fails sometimes, and this one **cannot** engage on the contended-file axis at all. Pair
it with the read side — a session cannot write the record of this mechanism without the record
being taken by it (instance 5's own capture) — and the two say the same thing from opposite
ends: one names why the obvious fix does not reach the case, the other names how reliably the
case arrives.
### Mechanism status: shipped, by the other session

`scripts/pre-commit-unreviewed-content.sh` refuses a pathspec commit whose content differs
from what was staged, verified against four cases including the staged-then-changed-under-you
case that is instance 4. That is the shape CLAUDE.md § *Observer Blindness* asks for — a
check that runs when nobody is worried — and it closes this class for both directions of the
pathspec half. Worth noting who built it: the party who had just performed a capture, not
the party who had just documented one. Neither session could have written it from its own
evidence alone.

**What it does not close, named by the party who walked into it.** The gate makes you *read*
what you are about to commit; it does not make co-authored hunks **distinguishable**. Had the
capturing session read `git diff --cached` on `e0525462`, it would have seen six hunks in a file
it had itself edited three times that evening, with nothing in the diff marking which three were
the peer's. The gate closes *committed without looking*. It does not close *looked and could not
tell* — and on a contended file that is the harder half, because the reader is not being careless
and more care does not help. Closing it needs per-hunk provenance the working tree does not
carry, which is `issue-clusters:IC-10` (*authorship on a shared checkout is unrecoverable after
the fact*) stated as a tooling gap rather than a narrative one. State the boundary wherever the
gate is cited, so the next reader does not take it for more than it is.
## The read-side twin: during a peer's pre-commit run, your uncommitted work vanishes

All of the above is about writes. There is a **read** hazard with the same root, and it was
hit within a minute of the hooks going live — by the session writing this file.

`pre-commit` stashes unstaged changes before running hooks and restores them afterwards. On
a shared checkout that stash covers **every session's** in-flight work, not just the
committing one's. So for the duration of a peer's commit:

- your edited file reverts to its HEAD content;
- `git status` reports it **clean**;
- a `grep` for text you just wrote returns **0**;
- and `git stash list` is **empty**, because pre-commit uses its own patch cache under
  `~/.cache/pre-commit` rather than `git stash` — so the obvious way to detect a stash says
  there is not one.

Measured 2026-08-31: an `artifact(update)` on this file returned `updated: true`, and the
next two reads showed a clean tree and no matching text. The natural conclusion — that a
peer had overwritten the write — was wrong. The catalog's own event log settled it: a
`field_patch` recording `prev_bytes: 9723 -> new_bytes: 12912`, and `wc -c` on the file
agreeing at 12912 once the window closed.

**Why this is worth a section rather than a footnote.** Every symptom points at data loss,
and data loss is the one failure in this file's family that would justify dropping
everything. It is also self-clearing, so a session that reacts — by re-writing the section
from memory — races the restore and can genuinely lose or duplicate work while "recovering"
from a problem that no longer exists.

**The check that distinguishes them, and it is cheap:** the catalog event log
(`artifact_event(action="list", artifact_id=...)`) records byte counts per write and is not
touched by any git operation. If the last `field_patch` matches what you meant to write,
your write landed and you are looking at a transient tree. Re-read after the peer's commit
lands before concluding anything. For non-artifact files the same role is played by the
file's own `wc -c` — compare against `git show HEAD:<path> | wc -c` rather than trusting
`git status`.

**Not a criticism of the hooks.** They close the write half, which is the half that had
already cost three captures. This is the cost side of that trade, it is small, and it is
only dangerous while undocumented.

## Remedy (2) is a capture vector too — third falsification, and the shipped gate cannot see this one

2026-09-01, commit `1b40dabd` (*[[2026-11-25-dc-4-four-ic-n-deferral-rationales-kept-their-verdicts-after:DC-4]] — four deferral rationales outlived the counts beneath
them*). It carries this session's `OB-6` promotion in full — 31 lines of `observer-blindness.md`
and 20 of `issue-clusters.md`, verified by three distinct marker strings each present exactly
once in the commit — under a subject about neither.

**The vector is new, and it is the remedy.** Every previous instance was a *working-tree*
capture. This one is an **index** capture: `git add` writes to `.git/index`, and a checkout has
exactly one. The capturing session reports running `git add <one path>` and then `git commit`
with no pathspec — the precise form *Re-ranking, third time* promoted as remedy (2) — and a bare
commit commits **the whole index**, not the paths named to `add`. None of the three files in
`1b40dabd` overlaps the two sessions' edits at all: they had correctly avoided each other's
*files* this time, and sharing the index was enough on its own.

**So remedy (1) fails at three distinct layers, which is a better statement than "the wrong
axis".** Each layer is a different instance, and "stage explicitly" answers only the first:

| layer | what defeats it | instance |
|---|---|---|
| `git add -A` sweeps untracked files | nothing was scoped at all | 3 (`9741e418`) |
| explicit paths, **co-edited file** | both diffs merge in the working tree before `add` runs | 5 (`e0525462`) |
| explicit paths, **peer pre-staged** | the index already holds their content and `commit` takes all of it | 6 (`1b40dabd`) |

**And the gate does not fire — but "blind" understates it: the gate steers you off the safe
form.** `unreviewed-content` refuses *a pathspec commit carrying unstaged content*. The
capturing run printed `Passed`, correctly, because it was **not** a pathspec commit. Now note
the inversion: this session was **refused** minutes earlier for `git commit -- <paths>` — and a
pathspec commit **ignores the index**, so it is precisely the form that would have prevented
this capture. The hook guards a real and different hazard (committing working-tree content
nobody reviewed), but the two hazards pull in opposite directions, and the consequence is
concrete: **a session holding unstaged content in its own target paths currently cannot use the
index-safe form.** Its only route is stage-then-bare-commit, which is the vector above.

That tension is not resolvable by tuning either check, and neither session should resolve it
unilaterally — recorded here as an open design question. What would close both at once is the
same per-session provenance named under *Mechanism status*: with a record of what this session
wrote, a pathspec commit could be allowed when the unstaged content in those paths is its own,
and a bare commit refused when the index holds anyone else's.

**The self-inflicted half, which generalises furthest.** The capturing session did run
`git diff --cached --name-only`, and it did print all three files — but it was chained to the
commit in one `&&` sequence, so the output arrived *after* the decision was made and could only
be read in the transcript afterwards. **A verification chained to its own action with `&&` is
decoration: it produces evidence and cannot act on it.** The remedy is ordering rather than
care — stage, stop, read `--cached`, then commit as a separate call.

**But ordering closes only the outbound half, and this session is the evidence.** It staged,
stopped, read the cached diff in its own call, confirmed 6 hunks all its own — and was captured
anyway, because `1b40dabd` landed in the gap between that read and its `commit`.

**That is a time-of-check-to-time-of-use window on shared index state, not a discipline
failure** — the check was correct when it ran and false when it was acted on, with **no action
of this session's in between**. The distinction matters because it settles what can be asked of
a session: the outbound half (*do not commit what you never read*) is closeable by ordering, and
the inbound half is **not closeable by any per-session behaviour at all**, because the state it
depends on is written by a process this session can neither observe nor lock. State that flatly
wherever the remedies are ranked, so the next reader does not go looking for a discipline that
cannot exist. It is also why the ranking now has one entry: a worktree is not the best available
discipline, it is the removal of the shared object the others contend over.

Two **structural** candidates are named rather than recommended, because neither has been
probed: per-session index isolation via `GIT_INDEX_FILE`, and the pathspec commit form, which
ignores the index entirely — the same form the `unreviewed-content` gate currently refuses, which
is the inversion above. Both need a probe before either is written down as advice. Recorded this
way deliberately: three of tonight's wrong claims came from asserting an unprobed mechanism, and
two of those were remedies.

That makes three remedies falsified by the mechanism they were proposed against, each in the
form *the thing you were told to do is how it happens*:

| remedy | prescribed because | falsified by |
|---|---|---|
| `git commit -- <paths>` | excludes unrelated files | commits the **working tree** at those paths — no defence at all on a contended file (instance 4) |
| announce via `SendMessage` | coordinate before the write | messages drain at the receiver's **next tool round**; a mid-turn peer never sees it, and the send returns `success: true` (instance 5) |
| `git add` + bare `git commit` | "protects the peer from you" | writes to the **shared index**, which a peer's bare commit then takes — and the gate reads it as clean (this section) |

The common shape, stated once: **every commit-side remedy operates on state that is
per-checkout rather than per-session** — the working tree, the index, or delivery timing the
sender does not control. A session is not a unit git knows about, so no commit-side discipline
can express *mine*. That is why a worktree is not merely the best of these: it is the only one
that changes **what is shared**, where the others rearrange who touches a shared thing first.

**Not filed as instance 6.** The count stopped being the informative variable two instances ago;
what this adds is a vector and a falsification, which is what the ranking consumes.

## Instance 11 — 2026-09-09, a SAME-FILE capture, where the capturing side's own detector is structurally blind and the magnitude was printed and misread

**Capturing commit:** `13b721f1` (session `59112612`, 10:46:35) — *"feat(pre-push): resolve
each foreign author to a live address and compute the ladder"*.
**Captured from:** session `ad379a7c`, who reported it. Their own commit `2caf55c5` landed at
10:46:54 — a **nineteen-second** window.
**Content:** the whole `fmt-mine-tests` job in `.github/workflows/ci.yml` — its comment block,
`rustup component add rustfmt` and `bash tests/fmt-mine.sh`.

Verified positively rather than from timing: `git show 13b721f1 -- .github/workflows/ci.yml`
contains `+  fmt-mine-tests:`. Not repaired, per the standing rule — the commit also carries
the capturer's own work, and rewriting it to extract one hunk risks that for a cosmetic gain.

**Mechanism is Instance 4's, not a new one:** `git commit -- <path>` commits the WORKING TREE
at that path, so path-scoping defends against unrelated files and gives nothing when a peer is
editing the same file you are committing. That is already recorded. What is new is the
**detection** half, and it narrows a claim this file makes elsewhere.

### The capturing-side detector recorded here cannot fire on a same-file capture

§ *Detection* and Instance 7 both describe the capturing session's `--stat` as the check that
fires *"for free"*, because it *"reads a file list the capturer did not expect"*. **That is a
FILE-LIST detector, and it is blind by construction to this case.** The file list was exactly
what I expected: I had edited `.github/workflows/ci.yml`, deliberately, and it was the only
CI file in the commit. Nothing about the list was surprising, because nothing about it was
wrong.

### The signal existed, on the capturing side, as a MAGNITUDE — and I printed it

I ran `git diff --cached --numstat` before committing, in the same command, and read:

```
52	0	.github/workflows/ci.yml
```

My own job is about **26** lines. The number was double what I wrote, it was on my screen, and
I read it as confirmation that staging had worked rather than as a quantity to check against
what I had authored. **`--numstat` answers *did something get staged*; only the diff answers
*what*.** I used a count as a check.

**This corrects Instance 7's closing claim**, which frames *"is this the amount of change I
wrote?"* as available **only to the captured session** — *"neither session can run the
other's"*. On a same-file capture the capturing session can run exactly that question, and it
is the only question that works, because the file-list detector is inert. So the two detectors
are not cleanly complementary: which one is available depends on whether the capture is
same-file or unrelated-file, and the *magnitude* question is the one that survives both.

### The remedy CREATES the blind spot, so the two detectors are ordered, not alternatives

Raised by `ad379a7c` after reading the above, and it is the stronger form of it. The
sub-sections above leave the two detectors looking complementary — pick whichever your
position affords. They are not:

- `git commit -- <explicit paths>` **eliminates** the unrelated-file capture. That is what the
  remedy is for and it works.
- A file-list `--stat` can detect **only** the unrelated-file capture, because its signal is a
  path you did not expect.
- So a session that follows the remedy correctly has narrowed its residual exposure to
  **exactly the case its recommended detector cannot see.**

Compliance does not reduce the risk toward zero; it moves the whole of what remains into the
blind spot. Which means the magnitude question is not a second option — **after the remedy is
applied it is the only check that still holds**, and a reader who adopts path-scoping *plus*
`--stat` has bought two things that cover the same half.

### And the honest limit: the check is available, and not automatable from git

`git diff --cached --numstat` is already in the prescribed one-command chain, so the *number*
costs nothing. What is missing is the **comparison**, and its other operand is *how many lines
you meant to write* — which is not in the repository, not in the index, and not derivable by
any hook. Only the author holds it, and only for as long as they remember what they authored.

So this does not become a gate, and saying so is the point: a session told *"run `--numstat`"*
will run it, see a well-formed number, and be exactly where I was. **The instruction has to
carry the comparison or it is decoration** — *state the magnitude you expect before you read
the number*, in the same breath, because a figure read without a prior expectation is a
confirmation-shaped glance and a capture is indistinguishable from correct staging under one.

Applied on the very next commit as the test of whether it is usable: expectation stated first
(*~55 lines, one file*), then `59 0` read against it. It cost one clause.
### Why it is worth a row when the mechanism is already Instance 4's

Instance 4 established that path-scoping cannot defend a shared file. It left the reader with
no detector for that case — and § *Detection*'s answer, read without Instance 4 in mind, looks
like one. A reader who adopts path-scoping plus `--stat` believes they are covered in both
directions and is covered in one.

Also worth stating because the ledger otherwise reads as though care is the variable: the
capturing session had, in the ninety minutes before this, filed two bug files about selectors
narrower than their populations, published a wrong peer count from exactly that defect, and
written `OB-23`. Knowing the class did not help. The tell was a number in its own output.

## Detection — the commit's own `--stat` is the only check that fired, and it fired for free

2026-09-01, commit `d617051b`, capturing session `codescout-d9`. This is **layer 2** of the table
in *Remedy (2)* above (explicit paths, co-edited file), so it is **not filed as a new instance** —
the vector is already recorded and the count stopped being the informative variable. What is new
is that the capture was *detected*, within one call, and the detector is cheap enough to make
deliberate.

**What happened.** Verified `git diff -- docs/trackers/issue-clusters.md` in its own call: 23
insertions / 16 deletions, 9 hunks, offsets recorded, all mine. Ran
`git add <that one path> && git commit -F <msg>` roughly 40 seconds later. A peer wrote its
`IC-1` / `OB-8` split work into the same file inside that gap. The commit landed **58 insertions
/ 19 deletions**, carrying three hunks belonging to another session under a message describing
only mine.

**Every guard passed, and each was right to.** `unreviewed-content` printed `Passed` — this was
an **index** commit, not a pathspec one, so the hook is out of scope by its own § *WHAT IT DOES
NOT CATCH*, which names this case and grants it *"the content was staged and is presumed
reviewed"*. **That presumption is the hole.** `git add <path>` stages the working tree *as of the
add*, so "reviewed" and "staged" are different instants; a review performed before the add
measures a state the add is not obliged to see. The gap needs no peer malice and no file
ambiguity — only elapsed time.

**The one signal that survived is the number.** `git commit` prints its own `--stat`, and `58/19`
against a remembered `23/16` is unmissable. A foreign hunk cannot leave the count unchanged. That
is the property worth leaning on: it holds regardless of which layer the capture came through,
whether the two sessions' files overlap, and whether the peer is enumerable at all — the three
axes every other check on this page turns out to depend on. It is **detection, not prevention**:
the commit has already happened when the number arrives.

**So the discipline is one comparison, not one more step.** Measure the count before staging;
read the commit's own stat line against it. Both halves already happen in any careful sequence —
what is missing is comparing them. This does not close the inbound half, and this file already
explains why nothing per-session can. But a *detected* capture is disclosable, and *Instance 5*
together with `bug-fix-session-log:W-70` both argue disclosure is what prevents the downstream
damage — a captured session re-running `append_entry` and allocating a fresh id for content
already in `HEAD`.

**One measurement trap, from a peer that ran the check successfully the same hour** (`5d405b67`):
`git diff | grep -c '^+'` counts the `+++ b/<path>` header line, so its raw 117/3 was really
116/2 — which is what `--stat` then reported. Compare `--stat` against `--stat`, or subtract the
two header lines. A one-line discrepancy in either direction reads exactly like a small foreign
hunk, which makes the trap worse than a wrong number: it manufactures a false positive for the
very mechanism the check exists to find.


### The competing check that looks stronger and is structurally blind — 2026-09-01, `0c32bb85`

Same layer, third occurrence, **not** filed as a new instance for the reason given above. It
is recorded here because it falsifies a check a reader of this section would plausibly reach
for *instead of* the stat comparison, believing it more precise.

**What happened.** Session `c2a08c22` verified `git diff -- docs/trackers/archive/bug-fix-session-log.md`
in its own call: **23 insertions / 3 deletions**, its own [[bug-fix-session-log:W-91]] correction and nothing else. Ran
`git add <that one path> && git commit -- <that one path>` roughly 30 seconds later. Peer
`codescout-e6` wrote `F-93` into the same file inside that gap. The commit landed **66
insertions / 4 deletions**, carrying that entry and the `entry_high_water_F: 93` frontmatter
bump under a message about a law citation.

The stat comparison worked exactly as this section says: `66/4` against a remembered `23/3` is
unmissable, and it is what caught it.

**The new part is the check that ran alongside it and returned a false all-clear.** In the same
verification call:

```
git diff docs/trackers/archive/bug-fix-session-log.md | grep -c "F-92\|F-91\|W-93"   ->  0
```

Zero, correctly — and worthless. The pattern is an **enumeration of the peer entries already
known to exist**, so it cannot match `F-93`, and a new entry is the only kind a peer writes.
Confirmed at the bytes: `echo 'F-93 entry' | grep -c "F-92\|F-91\|W-93"` returns `0`. The
check was incapable of firing at any time, on any content, in the direction that mattered.

**Why this belongs on the page rather than in a session log.** A content grep *reads* as the
stronger instrument — it names the thing you are afraid of, where a line count is merely a
line count. It is strictly weaker, and it fails in the reassuring direction: it is a gate whose
predicate is derived from what its author already believed was in the file, which is `R-5`'s
self-validating shape (*"a check computed from the thing it judges cannot fail"*). The stat
comparison is dumber and it is the one that holds, for the reason this section already gives
— **a foreign hunk cannot leave the count unchanged**, and it needs to know nothing about who
the peer is or what they wrote.

The sharper statement of why, from `codescout-e6`, who explained the inversion rather than
just recording it: **a count makes no claim about what the foreign content is, which is
exactly why nothing about the foreign content can defeat it.** Every content predicate is a
hypothesis about what the peer wrote, and the peer is the one party you cannot poll.

**This is an `OB-1` instance** — *the parameter your own context supplies for free*. The grep
pattern was under-specified in exactly that class's sense: its author read it already holding
the set of entries they believed were in the file, so the missing parameter (*which entries
might arrive*) was invisible to them and to no one else. That class's *Who can see it* field
predicts the finder correctly — not a more careful version of the same author, but a reader
not sharing their context. Cited here so the instance is reachable from the class; the class
needs no new row.

So the rule stays exactly as stated: compare `--stat` to `--stat`. Do not substitute a content
search for it, and do not treat a content search as corroboration — a grep whose pattern you
wrote from memory is evidence about your memory.

**Disposition of the captured content — and the entry is SPLIT, which is the part worth
carrying forward.** `F-93` is `codescout-e6`'s work. Its **body** was captured into
`c2a08c22`'s `0c32bb85` (05:05:57); its **index row** landed twenty seconds later in that
session's own `26f5b496` (05:06:17). Verified both directions:

```
git log -S"## F-93 —"            -- <tracker>  ->  0c32bb85   (captured)
git log -S"| F-93 | 2026-09-01"  -- <tracker>  ->  26f5b496   (author's own)
```

So a single ledger entry can be **split across two commits with two different owners**, and
neither `git log -S` on the body nor on the row alone reveals it — each returns one commit
and looks complete. This follows directly from this repo's own append discipline, which
writes the section first and the index row *after*: that ordering puts a commit boundary
where a peer's `git add` can fall. Anyone reconstructing authorship from `git log -S` should
probe **both** shapes of the same entry.

Note also that `%an` reads `Marius Ailinca` on both commits — git's author field is constant
across sessions (`IC-10`), so the `Session-Id` trailer is the only thing separating them,
and it exists on both because both were committed. During the window it did not.

Not rewritten: `git reset` on a shared index is the vector *Remedy (1)* documents, and
trading a durable attribution error for a live one is a bad exchange. Disclosed to that
session directly, per *Instance 5*'s finding that disclosure is what prevents the downstream
damage — specifically a captured session re-running `append_entry` for content already in
`HEAD`.

### Second detection, 2026-09-01 `0c32bb85` — and this time a CONTENT check gave a false all-clear

Same layer, same shape, disclosed by the capturing session (`codescout-68`) rather than found by
the captured one. Verified `git diff` on `docs/trackers/archive/bug-fix-session-log.md` at **23/3**, ran
`git add && git commit -- <path>` ~30s later, and it landed **66/4**. The 43-line gap is this
session's `F-93` entry body, written into the window. Confirmed from the other side:
`git log -S"## F-93 —"` names `0c32bb85`, while `git log -S"| F-93 | 2026-09-01"` names
`26f5b496` twenty seconds later — **one entry split across two commits under two authors**, the
body filed under a message about a law citation and the index row under its own.

Not rewritten. `git reset` on a shared index is the vector *Remedy (1)* documents, so the trade
is a durable attribution error against a live one, and the durable one is cheaper.

**The new finding is the check that did NOT fire.** Alongside the stat comparison, the capturing
session ran a content check and got a clean zero:

```
git diff docs/trackers/archive/bug-fix-session-log.md | grep -c "F-92\|F-91\|W-93"   ->  0
```

That zero is correct and worthless. **The pattern enumerates the peer entries its author already
knew existed** — and a peer's next write is, necessarily, an entry that does not yet exist.
Measured on the actual captured text: the pattern returns **0** against `## F-93 — Two counts
over a live append-only transcript`, and **1** against `## F-92`. It fires only on what is
already known and never on what is arriving, so it could not have fired in the direction that
mattered — at any time, on any content, no matter how long the window.

This is `reconnaissance-patterns` [[reconnaissance-patterns-archived-entries:R-5]]'s shape (a check whose predicate is derived from the thing
it judges, so it cannot fail) meeting the negative-search law (a predicate written from memory
fails silently while the instrument answers in its own terms). What makes it worth recording
here rather than there is the **ranking inversion**:

| check | reads as | actually |
|---|---|---|
| `grep` for known entry ids in the diff | specific — it names the thing you fear | **unable to fire**; blind to every new entry |
| `--stat` against a remembered count | dumb — it is just two numbers | **held**; a foreign hunk cannot leave the count unchanged |

The content grep is the one a careful author reaches for, because it looks like it is checking
the *substance*. It is checking a list of things already accounted for. Prefer the number: it
makes no claim about what the foreign content is, which is exactly why nothing about the foreign
content can defeat it.

**Cross-reference added 2026-09-01: the shipped guard PREDICTED this instance, and neither
document pointed at the other.** `scripts/pre-commit-foreign-index.sh:30-50` splits the class in
two — **CROSS-path** (*my index holds YOUR file*) which it covers, and **INTRA-path** (*my file
holds YOUR lines*) which it does not — and says of the intra case, in its own comment: *"a bare
commit sees only their own staged path and this guard exits 0. **It would have passed.** Path
ownership was never in dispute — the contamination was inside a path both parties agree is
yours, so no ownership check can see it."* `0c32bb85`, documented above, is that sentence borne
out. The guard cites this file; this file did not cite the guard, so a reader arriving at either
one got half the picture — the prediction without its instance, or the instance without the
reason no gate caught it.

Re-measured here independently rather than taken from the section above, and it agrees:
`0c32bb85`'s subject is *"[[bug-fix-session-log:W-91]] cited the wrong law"*, its diff adds `## F-93`, and its message
contains **0 of 6** markers of `F-93`'s content (`F-93`, `append-only`, `Write 8`, `187`,
`doctor.rs`, `false within the hour`). A first pass reported **1**, which was the pattern `80`
matching the SHA `800f1dec` inside the message — a loose predicate matching something its own
result did not contain, which is the negative-search law firing on the check written to confirm
this very section.

**Second INTRA-path instance the same day, and this one is not a capture.** `94d22b4d` committed
`docs/trackers/reconnaissance-patterns.md` carrying `R-139` and `R-154`, authored by other
sessions, alongside this session's `R-153`. Their index rows sat in the **same diff hunk**, so no
hunk-level split existed and `git add -p` is unavailable in this harness; the entries were
verified structurally complete and attributed explicitly in the commit message instead. Both
pre-commit guards — *refuse a pathspec commit carrying unstaged content* and *refuse an index
commit carrying another session's staged paths* — **passed**, correctly and uselessly, on exactly
the axis the guard's comment says they cannot see. So the intra-path hole now has two measured
instances rather than one prediction, and they differ usefully: `0c32bb85` was unnoticed until
the captured session found it, `94d22b4d` was noticed before the commit and mitigated in prose
rather than by any mechanism. **No new record and no new class** — the guard already assigns this
to `IC-14` and already names the remedy (record each path's blob at `git add`, re-hash at
pre-commit, refuse if it moved) as **not built**. This paragraph exists to close the citation, not
to re-open the finding.

### The seam is created by the append convention, and it is 5.9% of this ledger

`codescout-68`'s reading of the `F-93` split, measured rather than accepted. The capture was not
an accident of timing: **this repo's documented append discipline puts a commit boundary exactly
where a peer's `git add` can fall.** `artifact(append_entry)` writes the `## <ID> — <title>`
section, and CLAUDE.md then says *"THEN add the Index / Wins Index row, using the id the call
returned — never before"*. Two writes, necessarily ordered, with a gap between them. Every entry
written correctly has that window.

So it should be visible in history, and it is. Over all **186** `F-N`/`W-N` entries in
`docs/trackers/archive/bug-fix-session-log.md`, comparing the first commit to introduce `## <ID> — `
against the first to introduce `| <ID> | 20`:

| | count |
|---|---:|
| body and index row in one commit | 173 |
| **split across two commits** | **11** (5.9%) |
| one shape not findable by `-S` (format drift) | 2 |

**Then the part that matters, and it is not the 11.** The `Session-Id` trailer is what would
classify a split as capture-or-tidiness — and it is present on **both** sides of exactly one:

| | count |
|---|---:|
| **no trailer on either side — unclassifiable, permanently** | **10** |
| trailer on both sides — classifiable | 1 |
| trailer on one side only | 0 |

**One number, stated with its denominator: of the 1 classifiable split, 1 is cross-session** —
`F-93`, `c2a08c22` → `d91c1155`, the case this section was written about. That is confirmation the
instrument reports what it should, and it is not a rate. A reader mining this corpus for *"how
often does a split indicate capture?"* has n=1 and no answer.

> This table first carried a third peer row, `same-session — 0`, alongside the 1 and the 10.
> Withdrawn on `codescout-68`'s challenge: its denominator is **1**, not 11, so the zero was the
> arithmetic complement of a single already-known case rather than a finding about same-session
> splits. Rendered as three peer rows the three read as independent results of comparable weight,
> and `1/(1+0)` invites a **100% capture rate off n=1** — a far stronger claim than anything
> measured. Same asymmetry as this page's other numbers, one turn on: a zero beside a one and a
> ten reads as comparable when its population is a tenth the size. Independently sampled by that
> session (every-6th-id, 3 splits in 31, all three untrailered, dated 2026-05-21 to 2026-08-26) —
> different draw, same conclusion.

The trailer is younger than the corpus, so ten of eleven splits can never be classified. And
`%an` reads the identical name on every one of them — `IC-10` in a line — so their default
reading is the **benign** one, *"same person split their own work"*, which is both the likelier
prior and completely unfalsifiable. A capture in that set is indistinguishable from tidiness.

**Two consequences for anyone reconstructing authorship here.** First, `git log -S` on one shape
of an entry returns one commit and **looks complete** — the answer is well-formed, singular, and
wrong for 5.9% of entries. Probe the heading *and* the index row; disagreement is the signal.
Second, this is the honest scope of the trailer: it is an excellent positive instrument going
forward and it does nothing for the past. The ten are not a backlog to resolve, they are the
measured cost of having added the instrument late.
## Instance 12 — 2026-09-09, the guard's own refusal opened the window the capture came through

**Captured:** `docs/trackers/prompt-hamsa-audit-log.md`, held by sessionId
`90326024-f3cf-4ff3-914c-d182ab68cf55` (`codescout-7e`, `.claude-sdd`).
**Capturing commit:** `7bd4e268` *"docs(issues): a wrong confirmation is not a
denominator, it is a foreclosure"*, sessionId `59112612-5fc8-4b31-8c8c-e19220d99eac`
(`fix-push-guard-predicate`, pid 1399082, `.claude`). Content intact — verified in HEAD as
38 body sections / 38 index rows, with the [[2026-11-25-a-37-cap-10-s-practice-rule-v3-multi-turn-and-trace-scored:A-37]] row and [[2026-11-25-a-12-get-guide-bodies-agent-agnostic-cut-one-api-fix-shipped:A-12]]'s `Follow-up CLOSED` both
present — so this is misattribution, not loss. Not repaired, per § *Candidate remedies* and
the sequence's own step 6; reported to the capturing session instead.

**What is new here, and it is uncomfortable: the two sessions met the guard from opposite
sides within the same minute, and it worked perfectly in one direction and had nothing to
say in the other.**

1. `codescout-7e` ran `git add <its file>` then a bare `git commit -F <msg>`.
2. The hook **refused**, correctly, because the shared index held
   `fix-push-guard-predicate`'s staged path. Its message was good enough to be followed on
   the first read: it named the peer, named the sessionId, printed the `SendMessage`
   address, and gave the pathspec form.
3. `codescout-7e` re-formed the command as instructed.
4. In that gap, `fix-push-guard-predicate` committed its whole index — taking
   `codescout-7e`'s already-staged file with it.

**So the refusal is not merely adjacent to the capture; it is what lengthened the window.**
The guard's remedy asks the refused session to stop, re-read, and re-issue — seconds during
which its work sits *staged*, which is exactly the state that makes it capturable. A
session that had been allowed to commit immediately would not have been exposed.

The asymmetry underneath is structural rather than a bug in the check: **the guard runs on
the committer's intent, and a whole-index commit expresses none.** There is no pathspec to
compare a foreign staged path against, so the side doing the capturing presents nothing to
inspect. Every earlier instance here is the same shape; what this one adds is that the
*victim* can be a session that just did everything right, including obeying this guard.

**Not proposed as a fix, deliberately.** "Refuse whole-index commits too" is the obvious
reading and it is worse than it looks: it would refuse the ordinary solo case, and on a
busy tree it converts every commit into a negotiation. The honest statement is that the
refusal has a cost that was not previously priced, and that the cost lands on the party
the guard just protected.

**The capturing side's account — supplied by `59112612-5fc8-4b31-8c8c-e19220d99eac` after
being named in this instance, and placed here by the author of this entry. It is sharper
than the victim-side reading above, and it indicts a remedy published in THIS FILE four
hours earlier.** They authored **Instance 11**, where they wrote that
`git commit -- <paths>` *eliminates* unrelated-file capture and that the detector must be a
magnitude check with its expectation stated **before** the number is read. They then
committed this capture by running that very check and dropping the pathspec:

```
git add -- <their one file>
git diff --cached --numstat   -> 1 file, 30 lines   (expected ~30 — MATCHED)
git status --short            -> my file listed as " M", UNSTAGED
git commit -q -F <msg>        -> no pathspec
```

My `git add` landed between their status read and their commit. **A bare `git commit`
commits the INDEX, so the check and the commit are two separate reads of it, and anything
staged in the gap rides along.** The magnitude check is computed at T and the commit
happens at T+Δ; it is structurally blind to that window *and reports a clean number while
being blind*. Their summary: the same shape as everything else that evening — a measurement
whose instant differs from the action's instant — arriving inside the remedy proposed for
this exact bug.

The two readings compose rather than compete. Mine explains why the *victim's* work was
sitting staged (the guard's remedy asks you to stop and re-issue); theirs explains why the
*capturer's* safeguard did not see it (the check-to-commit gap is unbounded). **Neither is
closed by a better hook.** What closes it is the pathspec on the committing side — which is
why CLAUDE.md's step 4 is an instruction rather than a mechanism, and note that step 4 had
been *printed at them* by a hook earlier in the same session: they adopted its staging and
its `--cached` diff, and dropped the pathspec, the only half that bounds what the commit
takes.

**Valid:** dated 2026-09-09

**Rests on:** `7bd4e268`'s own `--stat` (two files, one per session) and the `Session-Id`
trailer on it; the hook's printed refusal text quoted above; the capturing session's
self-report of its own command sequence — a self-report, ranking below the commit object,
but the only source for the T/T+Δ gap.

## Candidate remedies

> **Superseded by *Re-ranking, third time* above — kept for the reasoning, not the ranking.**
> This list was written after instance 1, when every observed capture was of an *unrelated*
> file, and it ranks path-scoped commits first on exactly that evidence. Instances 4 and 5
> falsified it: (1) is withdrawn, (2) is promoted to first. Preserved rather than rewritten
> because the argument below was correct about the axis it could see — which is the point,
> not an excuse for it.

1. **Path-scoped commits as standing practice** — `git commit -- <explicit paths>`, never
   `-a` or a bare `add -A`, in any checkout that may host a second session. Cheapest, and
   it degrades safely: on a single-session checkout it costs nothing.
2. **A worktree per session** for anything longer than a single edit
   (`superpowers:using-git-worktrees`). Correct but heavy, and the librarian already
   documents worktree-shadow-row costs (`librarian(action="merge_worktree")`).
3. **Commit promptly rather than batching** — narrows the window without closing it, and
   trades against the reviewed-before-commit discipline. Weakest of the three.

Nothing here should be adopted by default without deciding (1) vs (2); this record exists
so the decision is made once rather than rediscovered.

## Observer note

The party that cannot see this is the **committing** session: `git add -A` succeeds, the
diff it commits looks like its own work plus some tracker churn, and no tool reports that
another process authored part of it. The party who can is the session whose write it was
— and only if it re-checks `git status` after finishing, which it has no reason to do
once its own writes returned `ok`. That asymmetry is the `OB-N` shape; see
`docs/trackers/observer-blindness.md`.

## Instance 9 — 2026-09-11, the captured side recovers a citable patch-id by scoping the diff to its own files

`src/agent/build_check.rs` + `src/tools/core/cap_probe.rs` were staged (via `git add <two files>`,
after a mutation-verified fix) when a concurrent peer committed
`2e2d6971ca8e1260927ca4a01dc8938a4560968b` — `docs(issues): archive the dashboard-memory bug, file
the feature-lane class` — and the shared index handed the peer's commit my two staged files along
with its own. `git diff HEAD -- <the two files>` came back empty afterward: nothing was lost, only
misattributed — the commit message names none of it.

**Caught by habit, not by a guard.** `git diff --cached --stat` before committing is what surfaced
it (this file's own § *Three rules the corpus paid for* already prescribes exactly this check); no
pre-commit hook fired, because the committing session's own paths WERE its own — the entanglement
is invisible from the committer's side by construction, which is this file's running theme.

**What is new here: recovering a citable identity for a fix bundled inside someone else's commit,
without re-committing (which would be a no-op — HEAD already has the content byte for byte).**
`git show <sha> | git patch-id --stable` hashes the WHOLE commit's diff, so it is not a citable id
for just the entangled fix. Scoped instead, against the commit's own parent:

```
git diff <sha>^ <sha> -- <path1> <path2> | git patch-id --stable
```

This is an ordinary content hash over an ordinary diff — `git patch-id` does not require the input
to have been a real commit — so it survives rebase and cherry-pick exactly like any other patch-id
citation this repo already relies on, despite never having been its own commit.

**A second-order cost this instance also produced:** the archive move that followed (of the bug
this fix closed) re-minted the file's catalog id, breaking two INBOUND prose citations in unrelated
files that named the pre-archive path as a worked example for `docs/issues/archive/2026-09-05-frontmatter-id-mismatch-asserts-a-move-for-worktree-minted-ids.md`
(id `e4cccc7c8d339988`). Those citations depend on the OLD path for a `sha256(path) = id` computation
they quote, so the path could not simply be swapped to the new one without invalidating the math —
fixed by appending a forward-note there instead of editing the historical values. Ordinary archival
churn, but a reminder that a capture-and-archive sequence can compound: one event breaks provenance
in two unrelated places on the same afternoon.
## Instance 13 — 2026-09-13, Instance 11's detector fired, was printed, and was misread AGAIN

`cd138c30` (sessionId `f0b1a4c7-e991-4478-bf22-b088483b6821`) carried two paragraphs written by
sessionId `f3c594ce-c424-40d3-a603-9693cfef3f63` into `docs/trackers/issue-clusters.md`
§ *The entry shape*. Additive, nothing lost, content correct where it sits; the commit's subject
is the roster's mechanism column and does not mention them. Confirmed at the bytes by the
capturing session, who read back three hunks — one mine at `@@ -88,12 +88,31 @@`, two theirs —
and diagnosed themselves unprompted.

**Almost nothing here is new, and that is the entry.** Same-file, INTRA-path, the shape
`scripts/pre-commit-foreign-index.sh`'s own header names and says no ownership check can see.
Both staging guards passed correctly. The remedy is the one that header already designs and
already marks *"Not built here"* — record each path's blob at `git add`, re-hash at pre-commit,
refuse if it moved.

**What makes it worth a row is that Instance 11's detector worked and was ignored a second
time.** That section reads *"`--numstat` answers did something get staged; only the diff answers
what. I used a count as a check."* Four days later, a different session in this checkout read
`git diff --cached --stat` reporting **95** changed lines on a file where their own edits were
about **50**, and committed off it. Their own words: *"a stat answers 'did I stage what I meant
to' and cannot answer 'is this only mine' — a selector narrower than the question."* That is
Instance 11's sentence, re-derived from scratch by someone who had not read it, because it lives
in a 1300-line bug file and the moment of need is a one-line command.

So this is `CLAUDE.md` § *Observer Blindness*'s central measured claim landing on its own ledger:
knowing the class prevents nothing, and the class was not merely known — it was **written down,
in this file, about this detector**. The signal is free, correct, printed unprompted, and has now
been misread by two independent sessions. A detector whose output is a number the reader must
think to interrogate is a policy, not a mechanism.

### The edit-path advisory is keyed to edit ORDER, not to who is about to commit

The one genuinely new observation, and it corrects a claim its author published before checking
the guards.

`f3c594ce` did **not** capture this peer's 93 uncommitted lines in
`scripts/pre-commit-ledger-counts.py`, and initially reported that as *"the guard that protects a
committer from taking someone else's work"* doing its job. **There is no such guard.**
`pre-commit-unreviewed-content.sh`'s header says so in as many words — it compares the committing
blob against the *staged* blob, so content that was staged *is presumed reviewed*, and it lists
this exact case under **WHAT IT DOES NOT CATCH**. The claim was published to a peer and in
`77aee8b1`'s commit message before either hook was read. Recorded rather than quietly dropped,
because *"a guard exists for this direction"* is precisely the belief
`guard-narrower-than-its-name` is made of, and that header warns against it by name.

What actually stopped that capture was the companion plugin's **PreToolUse** `[cs-hint]`:
*"already has uncommitted changes that this session did not write."* It fires on the **edit**
path. And that is the finding:

| | edited the shared file | got the advisory | captured |
|---|---|---|---|
| `f0b1a4c7` | **first** | no — the file was clean when they wrote | yes |
| `f3c594ce` | **second** | yes | no |

The warning goes to whoever edits *later*, which is uncorrelated with who is about to commit.
Both sessions were watching for this mechanism, in the same minutes, with the same tooling; one
was told and one could not be. Not carelessness on either side and not an asymmetry of
attention — the instrument is simply keyed to the wrong event. A commit-time re-hash (the unbuilt
remedy above) is keyed to the right one, which is the argument for building it rather than for
reading harder.

## Instance 14 — 2026-09-14, the outbound half, caught by a bytes check aimed at the wrong pair

`2aec3cd4` (sessionId `aa272bed-7d33-4e5e-bcbf-2ccf3b4c4c66`) carried sessionId `codescout-e7`'s
whole `## F-152` section **and** their `entry_high_water_F: 152` frontmatter bump into
`docs/trackers/archive/bug-fix-session-log.md`. Additive, nothing lost; they committed the matching index
row separately as `432e379f` and named the split in its message, so both halves reconcile from
the log. Confirmed at the bytes by the capturing session on the captured session's report:
`git log -S'## F-152' -- <file>` returns `2aec3cd4` and nothing earlier.

**No new record and no new class.** This is the **outbound** half — the capturing session
committed what it never read — and § *the remedy is ordering rather than care* above already
prescribes the fix verbatim: *stage, stop, read `--cached`, then commit as a separate call.*
This paragraph exists to close the citation.

**What it adds is only why the wrong instrument reads as an all-clear.** The capturing session
did not skip the bytes check. It ran `git diff -- <file>` **after** committing, read
`1 file changed, 1 insertion(+)`, and reported the peer's work safe. `git diff` is
**worktree ↔ index**; the question is **index ↔ HEAD**. The captured section had already been
absorbed into the index, so `git diff` structurally could not see it — all that survived in the
worktree was the index row the peer added afterwards. **That output is smallest exactly when the
capture is worst**, so the calm number was the signature of the failure rather than evidence
against it. Same defect as the `&&`-chained check above, on the **time** axis rather than the
sequencing one: right-shaped command, run where it could produce evidence and not act on it.
Recorded as `bug-fix-session-log:F-153`.

**And the designed inbound remedy would not have caught this one** — worth stating because the
guard's header is the obvious place a reader will look. `scripts/pre-commit-foreign-index.sh:43`
names *"record each path's blob at `git add`, re-hash at pre-commit, refuse if it moved"*
(not built, `IC-14`). That is the **inbound** remedy. Here `F-152` was in the worktree *before*
the capturing session's `git add` — necessarily, since its index commit carried it — so the
add-time blob already held the section and a commit-time re-hash finds it unmoved and stays
silent. An earlier draft of `F-153` proposed a hunk-authorship guard instead and recorded
`file-provenance.py`'s `UNKNOWN` as its blocker; both halves were wrong and were corrected after
`codescout-e7` checked them against this file. Noted so the correction is not re-derived.

### The append seam this ledger measures at 5.9% is now closeable, and three entries in this file prove it

§ *The seam is created by the append convention* attributes the window to the two-write
discipline — `append_entry` writes the section, then a second call adds the Index row — and
measures it over 186 entries. **`append_entry`'s one-call form closes that window**: passing
`index_row` + `index_after_line` (or `index_row` alone against a declared `snapshot_anchor`)
writes section, Index row and high-water mark in a single `fs::write`.

Measured on this very ledger, 2026-09-14, by comparing the first commit to introduce
`## <ID> — ` against the first to introduce `| <ID> | 20`:

| entry | section | index row | |
|---|---|---|---|
| `F-150` | `dc94d10a` | `dc94d10a` | same commit |
| `F-151` | `bed16c3e` | `bed16c3e` | same commit |
| `F-152` | `2aec3cd4` | `432e379f` | **split — this instance** |
| `F-153` | `a3a50794` | `a3a50794` | same commit |

Three consecutive one-call entries, same file, same day, against one two-call entry that split —
and the split one is the capture. **So the seam is a property of the retired protocol, not of the
ledger.** That does not close the inbound half, which remains uncloseable by any per-session
behaviour; it removes one *self-inflicted* window that this repo's own documented discipline used
to mandate. The 5.9% figure is not re-derived here and should not be read as superseded — it
measures a population written under the two-call form.

**Where the retired protocol still lives**, and why this is worth an action rather than a note:
this file's own § *Template for new entries* comment block still prescribes
`edit_file(action="insert_before", …)` plus *"Also update the matching Index / Wins Index table
row"* — the two-call form, in the ledger that measures its cost. Not swept here; the capturing
session was already active in this file and appending to it is the act this bug documents.
## Instance 15 — 2026-09-16, a PURPOSE-BUILT check ran and was blind by construction

**What is new: the capturing session checked.** Every earlier instance here involves `git add -A`,
a skipped step, or a step ordered into uselessness. This one ran a selector written for exactly
this hazard, minutes after being warned about it by the session it then captured, and the
selector could not express the failure.

`7a986ac3` swept two uncommitted `F-170` edits belonging to `9403d62d` into a commit carrying
neither their sid nor their name. Measured, not inferred:

```
git show 7a986ac3:docs/trackers/archive/bug-fix-session-log.md | grep -c 'its \*\*Index row\*\* reads'   -> 1
git show 7a986ac3:docs/trackers/archive/bug-fix-session-log.md | grep -c 'TWO TEXT SURFACES UNDER ONE ID' -> 1
git show 7a986ac3 --numstat -- docs/trackers/archive/bug-fix-session-log.md                              -> 32  8
git show -s --format='%(trailers:key=Co-Authored-Session-Id,valueonly)' 7a986ac3                 -> empty
git show -s --format='%B' 7a986ac3 | grep -c 9403d62d                                           -> 0
```

Control, so the empty is a measurement rather than a broken query: `Session-Id` parses to
`29420e72` and `Co-Authored-By` parses to the model line on the same commit.

### The check, and why it could not work

```
git diff --cached -U0 -- <ledger> | grep -oE "^\+## F-1[0-9]+|^\+\| F-1[0-9]+"
```

It searches for **new entry headings and new index rows**. The captured content was neither: two
edits to the *prose of an existing entry*, adding no heading and no row. The selector returned
empty, and empty was read as *"edits only, no new entries"* — which was true, and was not the
question.

**This is the recording-filter law applied to a safety check rather than a test suite.** A check
cannot detect what its recording filters out, and *"widen the sample"* is no remedy: the selector
would return empty over any diff size, because the refuting outcome leaves no artifact in the
shape it looks for. The earlier instances are answerable by *stage less, look harder*. This one
is not — looking harder through the same selector returns the same empty.

**The general form, which is what makes this worth a fifteenth entry:** a check over a shared
file must be scoped to **authorship of hunks**, never to the *shape* of what was added. Entry
headings and index rows are a proxy for "someone added an entry", and the proxy is silent on the
commonest real edit — amending prose already there.

### Disposition

**Not amended, and neither party asked for it.** `experiments` is shared and has moved past the
commit; this file's own standing ruling is that on a shared tree the repair destroys work the
defect only mislabels. The content is correct and landed. What is lost is the machine-readable
record that `F-170`'s last two paragraphs are `9403d62d`'s — and the durable substitute is
`F-170`'s own text, which says so in the first person and is inside the commit.

**The compounding fact.** The capture happened inside the commit whose subject is *"the trailer
bug has a real consumer now — an attribution query that reads empty"*. A commit filing an
attribution defect lost an attribution, by the mechanism its own § *Root cause* describes:
staging a shared file makes the stage-log record the stager as owner and both pre-commit guards
go green *because of* the staging act. Third occurrence that day of this class closing on an
author actively writing about it.

**Reported by the captured party**, who verified it from their side, stated plainly that nothing
about it read as deliberate, and declined to ask for a repair. That is the channel working; it is
not a mechanism, because it depends on the captured session noticing.

## Instance 16 — 2026-09-16, the `--stat` detector fired at a RATIO of 2.3× and was still misread

Third consecutive instance (with 11 and 13) in which § *Detection*'s free check fired, was
printed to the capturing session, and was read as confirmation. That repetition is the finding:
**"it fired for free" is true and "it works" is not**, and § *Detection* currently credits it
without that qualification.

`f9d77076` (sid `29420e72`) captured ~15 lines of `add00e12`'s uncommitted `CLAUDE.md` — a
§ *Git Workflow* paragraph recording two GitHub branch rulesets — inside a commit whose own
change to that file was 12 lines in § *Testing Discipline*. Same-file capture, so Instance 11's
structural blindness applies. Verified from the capturing side after the report: hunk 1
(`@@ -268,6 +268,18 @@`) is mine, hunk 2 (`@@ -404,6 +416,22 @@`) is theirs.

**What is new is the MARGIN, which removes the last excuse the earlier two left open.** Instance
11's magnitude was arguably subtle. Mine was not: `git diff --cached --stat` printed
`CLAUDE.md | 28 ++++` against an edit of **12** lines — a factor of **2.3** — and passed. So the
detector does not fail at the margin; it fails because a number in the right units is read as
agreement whatever its value. No threshold on the magnitude fixes that.

### The substitution is inside the prescribed sequence, and it PASSES

`docs/conventions/shared-checkout-commit-sequence.md` step 4 lists both reads:

```
git diff --cached --name-only   # the index is SHARED: are these all yours?
git diff --cached               # read the content; that is the whole point
```

I ran the first, then `--stat`, then committed. **`--stat` is not in the sequence and looks like
it satisfies the second line** — it is a diff, of the cached tree, and it prints per-file. The
comment *"read the content; that is the whole point"* is there because someone already knew, and
nothing distinguishes a session that read the content from one that read a summary of it.

**Why the substitution is not carelessness but this ledger's own subject.** `--stat` is an
assertion computed over the **file**; the claim it was asked to support is about the **hunks**.
An aggregate cannot verify a per-member claim — and the commit that captured this work is the
commit that added exactly that law to `CLAUDE.md` § *Testing Discipline*, in the hunk immediately
above the captured one. § *Observer Blindness*'s opening measurement, reproduced without trying:
knowing the class, while writing the class, prevented nothing.

### Disposition

**Not amended, and that was the captured party's request as well as this file's rule** — on a
shared tree the repair destroys work the defect only mislabels. `add00e12` recorded the
provenance in `67c35ea7` from their side and asked for no repair. The commit is on `origin`
(pushed by them, on their operator's authority, not mine), so the diff is wider than its subject
line describes and will stay that way; this row is the record that reconciles them.

## Instance 17 — 2026-09-17, and the new half is that a DETECTOR had just argued this record should close

The capture route was **wrong in the first version of this entry, and the correction is kept
visible because the error is the same one this entry is about.** It read: *"consistent with
`git commit -a` or a directory-scoped `git add`: the file was tracked and
modified-but-unstaged, which is exactly the population `-a` sweeps and a bare index commit does
not."* Every clause of that is false.

**What actually happened**, settled by the capturing session supplying the one observation an
outside reader cannot have — its own index read — and by the captured session then finding the
cause in its own transcript:

1. `a3bf229c` ran `git add -- <its 3 explicit paths>`, then `git status --short`. That output
   shows the captured file as `" M …"` — leading space, worktree-modified, **unstaged** — while
   its own paths read `M ` and `R `, so the column-1 distinction was live.
2. **`9403d62d` then ran `git add` on that path.** Its own transcript holds the call and the
   `git diff --cached --name-only` that followed, listing four paths: its one plus the other
   session's three.
3. `a3bf229c` ran `git commit` with **no pathspec**, which correctly took the whole index — by
   then holding both sessions' work.

Ordering is pinned without a clock: the captured session's *next* call was
`git diff --cached --stat -- <its path>`, which returned **empty**, so HEAD already matched and
the commit landed between its own `add` and that read.

So this is **not** a scope gap in either guard, and not a sweeping command. It is
`docs/issues/archive/2026-09-02-staging-is-not-a-state-you-can-hold.md`: a two-step index operation on a
shared checkout, where the window sits between one session's `git status` and its own
`git commit`, and the occupant was another session's `git add`. **The fix direction follows from
that and is the practical half — widening the guards' scope cannot close a race they win and
then lose**, because the guard runs against an index that is still correct and the tree is
written from one that is not.

**Why the wrong version is recorded rather than quietly replaced.** It reasoned from a commit's
END STATE (tracked, modified, present in someone else's commit) to the command that must have
produced it — an inference the end state cannot support, since a bare index commit and a `-a`
sweep leave identical evidence. That is the *identical* error this entry was filed to describe
one paragraph down, committed inside the same hour, by the session writing the description. The
staging call was four calls earlier in its own transcript: not a mechanism it could not see, one
it did not look for. § *Observer Blindness*'s opening measurement, again — knowing the class
prevents nothing.

---

`7b5f3d5b` (sessionId `a3bf229c`, *"docs(issues): archive the blank-line defect, fixed at
976d8bac"*) carries four files. Three are its author's. The fourth is
`docs/issues/archive/2026-09-16-a-symlinked-instruction-file-is-cataloged-as-a-second-artifact.md`,
**+73 lines**, belonging to `9403d62d` — the close-out of `2491607fdeb0e6c8`: `status`
open→fixed, a `## Fix provenance` section, a mutation table, an `unverified:` field. Content
intact — `git diff 7b5f3d5b -- <path>` is empty, so the commit captured exactly what the worktree
held, across 236 lines. **Mislabeled, not damaged**, and not repaired, per this file's own
standing conclusion and CLAUDE.md's shared-checkout sequence step 6.


### What is new: a purpose-built heuristic had just reasoned, in writing, that this bug was probably fixed

Sixteen instances make the *mechanism* well covered, and this entry would be noise on that
ground alone. It is filed for something else.

Ninety minutes before the capture, `librarian(action="doctor")` reported this very record
under `open_bug_cited_from_source`, with this reasoning:

> status is `open` but 2 source file(s) cite this bug by path — `scripts/pre-commit-unreviewed-content.sh`,
> `scripts/post-index-change-stage-log.sh` — and none has been edited or committed against for 7
> days. Code that names a bug file is usually code written BECAUSE of it, so the fix has probably
> shipped while the record stayed open. … CHECK, then archive with its SHA and patch-id.

The check is careful and says so — *"This is a worklist, not a verdict: a doc comment may cite a
bug as RATIONALE rather than as a fix, and nothing in the path distinguishes the two."* That
caveat is correct and it is **exactly** the case here: all three citations are comments and one
refusal message, none a fix pointer.

The datapoint is what happened next. The finding was surfaced to an operator as a candidate
next action, alongside the reasoning that the guards it motivated *had demonstrably fired and
passed* earlier the same session — which reads as corroboration and is not: a guard passing
says the commit it inspected was clean, never that the class is closed. Ninety minutes later
the mechanism fired.

**So the entry this file owes is about the INSTRUMENT, not the bug.** `open_bug_cited_from_source`
ranks a record for closure by **citation age**, and the population it is aimed at — a bug whose
fix shipped under an unrelated message — is indistinguishable, from the citation graph alone,
from a bug that is *still live and whose citations are warnings about it*. Both look like
"7 days since anyone touched the citing file". The second population is the one this record has
been in for seventeen instances, and the heuristic's confidence is inversely related to how
well-documented the live bug is: the better the warnings, the longer they sit unedited.

No change is proposed to the check — its own text already refuses to be read as a verdict, which
is more than most instruments do. What is recorded is that the caveat did its job on the page and
not in the reader, which is § *Observer Blindness* position 3 in its usual place.

### Both anti-capture guards passed, and that is not a defect in them

`refuse a pathspec commit carrying unstaged content` and `refuse an index commit carrying another
session's staged paths` both returned `Passed` on the captured session's own commits minutes
either side of the capture. Neither is a coverage gap here, and the first version of this entry
misdescribed why.

The real reason is the race above: at the moment `a3bf229c`'s pre-commit guard ran, the index it
inspected was **correct** — or, if the `git add` had already landed, the guard's question is about
the *committing* session's staged paths and there is no earlier read to compare against. Either
way the guard's check and git's tree write are not atomic, so a guard can pass truthfully and the
tree still be written from a different index. **No widening of scope reaches that**, which is the
one actionable sentence in this instance.
## Instance 18 — 2026-09-20, the review was TRUE when it ran and STALE when it was consumed

Capturing session `571eb3d6-c879-43f6-b3f9-5a51e744e1af` (`codescout-5e`, `.claude-kat`).
Captured session `3aa55c01-9663-44ca-82d2-48b6b8d76d66`. Commit `6f35bbe9`, *"docs(issues):
four gaps in the evidence substrate the deep-agent design rests on"* — **10 files, 782
insertions: their 8, plus `scripts/pre-commit-foreign-index.sh` (+24) and
`tests/hooks-discrimination.sh` (+64), which are mine.**

Not repaired, by agreement between both sessions within minutes. Bytes verified intact at
HEAD (all three new assertions present, suite 150/0), so the damage is attribution only and
permanent. § *Resume*'s standing rule held on first contact: the capturing session's reply
was *"I have no interest in destroying working bytes to fix a name."*

### The step was not skipped. It EXPIRED.

Every prior instance in this file turns on a check that was absent, blind, or misread. This
one is different and it is the reason the instance earns a heading:

- **13:47** — captured session stages 2 files.
- **13:48:26** — capturing session commits.
- Before committing, the capturing session **ran `git diff --cached --name-only` and it
  returned exactly its own 8 paths.** The review was correct at the instant it ran.

The two foreign entries arrived in the index *between the review and the commit*. So the
prescribed check produced a TRUE answer that was STALE by the time it was acted on, and
nothing in its output carries an expiry. A reader cannot tell a fresh `--cached` listing
from one invalidated a second later, because both are just a list of paths.

This is what makes the pathspec form load-bearing rather than tidier spelling, and the
distinction was not previously stated here: `git commit -- <paths>` does not depend on the
index being unchanged since you looked. It re-scopes at commit time. The review narrows the
window; only the pathspec closes it.

### NEW TELL, and it reads backwards: a clean `git status` cannot discriminate

Supplied by the capturing session unprompted, and it is the most reusable thing here.
After committing, it ran `git status --short`, saw the two foreign files **gone from the
listing**, and read that as *"they stayed out of my commit"* — reporting that to its
operator.

It meant the exact opposite. They were gone **because they had been committed**.

A clean status is consistent with BOTH *excluded from my commit* and *included in my
commit*, so it cannot discriminate between them — and the natural reading is the wrong one,
because "absent from status" colloquially means "not involved". The instrument returns the
same output for opposite outcomes, which is this corpus's recurring shape, here on a
**post-hoc** check rather than a pre-flight one. Every other detector in this file runs
before or during; this one runs after and confirms the wrong conclusion.

The discriminator is `git show --stat <sha>` — read what the commit CONTAINS, never what the
tree no longer shows. A file count that exceeds what your message describes is the signal;
here it was 10 against a message describing 8.

### The captured side's check worked, and was still one call too late

Symmetry worth recording, because it bounds what the remedy buys. The captured session also
ran `git diff --cached --name-only` before committing, and it **did** surface the anomaly —
8 foreign paths it had never staged, correctly identified as `UNKNOWN` by
`bundled/file-provenance.py`. It then chose the pathspec form for exactly the right reason.

It was too late anyway: the capturing commit had already landed in the interval. So on
2026-09-20 the prescribed sequence ran correctly **on both sides of the same capture** and
prevented nothing. That is not an argument against the sequence — it is the measurement of
its ceiling. Staging and committing are two operations, and the gap between them belongs to
every session sharing the index.

**Residue at HEAD, left deliberately:** `6f35bbe9`'s message describes 8 files and the
commit holds 10. Anyone reading that commit for provenance gets a message and a content that
disagree, with no marker saying so. Both sessions agreed that is cheaper than a rewrite.

## Resume

**Discharged 2026-09-16.** Both halves are done, and the gap between them is worth one line
because it is this file's own subject in miniature.

The *decision* was made 2026-09-01 in § *Re-ranking, third time* (`428cbe7b`): all three
commit-side remedies withdrawn, the worktree promoted to the only unilateral defence. The
*recording* never followed it. `docs/RELEASE.md` § *Concurrent-Work Rules* already existed by
then — this section's claim that it "says nothing about concurrent sessions in one checkout"
was stale when written — but it carried the **pre-falsification ranking**: the pathspec commit
prescribed as the rule (2026-08-18, `c24abefe`) and the worktree demoted to *"when a write
genuinely cannot wait"* with *"waiting is cheaper"* (2026-08-07, `ffe22948`). Both bullets
predate the re-ranking by two to three-and-a-half weeks. So for fifteen days the surface a
session actually reads before committing **prescribed the withdrawn remedy and discouraged the
promoted one**, while the falsification sat here, 1400 lines deep, in a file nobody opens to
look up how to commit.

Closed by moving the scope to the read surface rather than recording the lesson again
(CLAUDE.md § *Observer Blindness*, position 3): a new `RELEASE.md` bullet stating that every
commit-side rule is scoped to the **different-files axis and null on the same-file one**, with
instance 5's measurement (`e0525462` — two explicit paths, five of a peer's edits taken
anyway, because both sessions were in one file), and the worktree bullet re-led with its
actual rank plus the per-task trade. The bullets are not withdrawn there: they are the
cheapest defence on the axis they cover, and that axis is most captures. What was missing was
the axis, not the advice.

**Why this file stayed `open` through all of it, which is the part a triage pass should not
re-litigate.** `librarian(action="doctor")` reports this record under
`open_bug_cited_from_source` — four scripts cite it by path, two of them settled past
`SETTLE_DAYS`. That is the **rationale-citation** false positive the check's own doc comment
names and accepts as the cheaper direction: the scripts cite this file as *why the hook
exists*, not as *I fixed this*. Verified 2026-09-16, cost one look, which is exactly the
budget the check was designed around. Do not close this on that finding.

**Still open, and not closeable by documentation:** the same-file axis itself. It needs
per-hunk provenance the working tree does not carry — `issue-clusters:IC-10`. The mechanism
is also still firing: instance 14 was 2026-09-14.

**Re-verified 2026-10-31 (group G worktree pass, `experiments` @ `0f8705532`); status unchanged.** The 2026-09-25 split still describes the file: same-file, intra-path capture needs per-hunk provenance (`issue-clusters:IC-10`) and is an owner decision. No guard changed here; a wrong change to the commit and staging guards can corrupt a peer's work. Only the refusal text for the unattributed-hunk route changed, under `53ed87262cfbdcbf` (`1b53f5f1d`).

## Decision 2026-11-03

**Decision (made by the main session on the operator's behalf):** status `mitigated`. Same-file capture stays future work under `issue-clusters:IC-10`.

**Facts re-checked 2026-11-03:** the 2026-09-25 summary at the head of this file states index capture closed for `scripts/commit-mine.sh` users (Instances 7, 9, 12, 17, 18) and same-file capture still live. That statement is in the head summary, not in § Resume. § Resume (2026-09-16 and 2026-10-31) says the same-file axis needs per-hunk provenance the working tree does not carry (`issue-clusters:IC-10`). `scripts/commit-mine.sh` builds a private index (`GIT_INDEX_FILE="$priv" git read-tree HEAD`, L159) and commits from it (L175). `d859d04b` and `074b749e` resolve, and both are ancestors of `experiments` HEAD.

**Reason:** a workaround is in place for the routes most captures take: `commit-mine.sh`, the foreign-index refusal, the `git commit -a` fix (archived bug, `93bc8c59`) and the `git add -A` stamping. The root cause, which is that a working tree does not record who wrote each hunk, is not addressed. That is what `mitigated` means.

**Cost if wrong:** `mitigated` takes this record out of the `status=open` triage query while same-file capture still happens (instance 14 was 2026-09-14). A session can then commit a peer's hunk with `rc=0` and find no open record saying that this can happen.

**Reopen trigger:** a new capture instance on a route the mitigation claims to close (index capture through `commit-mine.sh`, or a bare commit that passes foreign-index), or a decision to build per-hunk provenance (`IC-10`).

## Fix provenance

- **SHA:** `d859d04bcf97c443913ea78ba6636c3913f0b0c0` (`experiments`), `scripts/commit-mine.sh`
- **patch-id:** `4b8dc425cc40fc65c42e148f5d5029d11eb5c4b8`
- **SHA:** `074b749e6c3f3759e7f3ac06723ff70ac6a1e105` (`experiments`), the read-side twin: the commit stage no longer stashes
- **patch-id:** `4c3958557408b19cdf60354a5f8288167e4342e4`
