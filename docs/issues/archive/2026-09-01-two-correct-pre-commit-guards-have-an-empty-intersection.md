---
id: cecd0bb43d082406
kind: bug
status: fixed
title: Two correct pre-commit guards have an empty intersection on an entangled index
owners:
- marius
tags:
- cluster/shared-resource-carries-no-owner
topic: shared-checkout commit coordination
closed: 2026-09-24
opened: 2026-09-01
owner: marius
related: []
severity: high
unverified: 'RESOLVED 2026-09-24. The record now closes on its OWN fix, d859d04b / patch-id 4b8dc425cc40fc65c42e148f5d5029d11eb5c4b8; the 0e7feedf232c5ed9e22fd975c6fe36baa109e1d2 in the body stays a citation of d5af3d3ceff1d08c (74b9cc67), not a claim. Was: This record is LEGITIMATELY OPEN and the declared patch-id is a citation, not a claim. `## Fix` reads "Not designed. Three directions, none costed", and direction 3 was falsified 2026-09-02 by codescout-8a hitting the same empty intersection inside a private linked worktree. The patch-id 0e7feedf232c5ed9e22fd975c6fe36baa109e1d2 in the body belongs to a DIFFERENT bug -- d5af3d3ceff1d08c, fixed at 74b9cc67 -- cited because it superseded the two guards this file proposed. doctor''s non_terminal_status_with_fix_anchor cannot separate a cited patch-id from a claimed one, and that misreading is itself filed as docs/issues/archive/2026-09-13-fix-anchor-check-reads-a-cited-patch-id-as-a-claim.md. Verified at the bytes 2026-09-15 by reading the citing paragraph; not inferred from the status field.'
---

# BUG: two correct pre-commit guards have an empty intersection on an entangled index

## Summary

`pre-commit-foreign-index.sh` accepts **only** a pathspec commit when the shared index
holds another session's paths. `pre-commit-ledger-counts.py` accepts only a commit whose
index carries every ledger count **together with** its member files — which, once two
sessions' coupled changes are entangled in one index, is only the **bare** commit. Neither
guard is wrong. Their intersection is empty, and a session that satisfies one is refused by
the other with no path between them that does not involve a human choreography or
`--no-verify`.


**This file was itself blocked by the defect it describes, and that is the worked example.**
Filing it means adding an 18th member to `IC-17` and bumping that cluster's count — and on
2026-09-01 the count lived in `docs/trackers/issue-clusters.md` while a peer was mid-edit in it,
and the run's rulings lived in `docs/trackers/archive/sdd-ruling-log-2026-11-24.md` while a *different* peer was
mid-edit in that. Two files, two owners, neither splittable by pathspec. Cost: two cross-session
round-trips (`codescout-3e` landed `5e5383e3`, `codescout-8a` landed `c00e383b`) before a single
line of this could be staged. Nothing here was hard; the coupling was.

**And the coordination that resolved it is the evidence for the root cause, not a workaround
around it.** Both owners were enumerable, both were reachable, both answered within minutes.
Enumeration was never the binding constraint — which is `IC-17`'s discriminator (*would a
complete, correct peer listing have prevented this?* — **no**) holding on the very file that
records it.
## Symptom (Effect)

Every proper subset of the entangled set is refused; only the whole set passes. Measured by
simulation against the real hooks (`GIT_INDEX_FILE` + `git read-tree HEAD`), session
`codescout-3e`, 2026-09-01, with a HEAD-only control row:

```
b7 pair (bug file + ledger)          FAIL  IC-17 17-vs-16, IC-12 1-vs-0
b7 bug file only                     FAIL  IC-3  22-vs-23
3e pair (2 bug files + ledger + OB)  FAIL  IC-3  23-vs-22
3e bug files only, no ledger         FAIL  IC-17 16-vs-17, IC-12 0-vs-1
ALL FIVE                             PASS
HEAD only (control)                  PASS
```

The observable cost, same day, same checkout: **nine cross-session messages, two windows
where the shared working tree was red, one refused commit, and roughly two hours of two
sessions' wall time** to land five files that no single session could commit.

## Reproduction

> **RE-DERIVED 2026-09-14 — THE REPRODUCTION BELOW NO LONGER HOLDS AS WRITTEN, and the
> general case is fixed.** Read this box before the steps; they describe a substrate that
> changed under them twice.
>
> **What fixed it: `015c13e5` (2026-09-13) split the monolithic ledger into per-class files
> under `docs/trackers/issue-clusters/`** — twelve days after this was filed, under a commit
> message naming no tracker entry, which is why nothing here moved. Textbook zombie-open.
>
> A pathspec commit's temp index is HEAD plus the NAMED paths only (verified 2026-09-14:
> with two paths staged, `git commit -- Q.txt` yields a temp index whose
> `git diff --cached --name-only` is `Q.txt` alone). With one monolithic ledger every
> session's count edit landed in that one file, so any two sessions entangled. With
> per-class files, a session filing in [[ic-2-gate-keyed-on-unobservable-event:IC-2]] names `IC-2-*.md` and leaves every other class
> at HEAD — so a peer's concurrent edit to [[ic-11-doc-contradicted-by-code:IC-11]] never enters the consistency check.
>
> **Measured 2026-09-14 against the real hook, temp index over HEAD, working tree untouched:**
>
> ```
> bug file alone, no ledger                       REFUSE  exit=1
> bug file + ITS OWN per-class ledger             PASS    exit=0   <- the third form
> HEAD only (control)                             PASS    exit=0
> ```
>
> *"There is no third form"* was true of the monolith and is false now.
>
> **WHAT REMAINS, and it is much narrower: a SAME-CLASS collision.** Two sessions filing
> into one cluster still need the same `IC-N-*.md`, and there the intersection is still
> empty — each leg verified separately 2026-09-14, the composition inferred rather than
> driven end-to-end:
> - bare → `foreign-index` refuses (peer paths in the shared index);
> - pathspec naming the contested ledger, peer's blob untouched → `foreign-index` refuses;
> - pathspec naming it after editing ON TOP of the peer's content → `unreviewed-content`
>   refuses (its INTRA-path axis; measured, with a working control);
> - pathspec naming the bug file alone → `ledger-counts` refuses (measured, above).
>
> **And `93b30111` (today) removed this bug's last unsafe escape.** Until then a pathspec
> commit naming a contested path was ALLOWED by `foreign-index`, so the same-class case had
> a route that worked — by silently committing the peer's blob under your message. Removing
> a capture is right, but it is a trade and should be recorded as one: the intersection is
> now genuinely empty where it was previously non-empty-and-wrong.
>
> **Owed before any fix is designed:** re-adjudicate whether a same-class collision is
> frequent enough to mechanise. The cost figures in § *Symptom* — nine cross-session
> messages, two hours of two sessions — were paid under the monolith, where EVERY pair
> collided. They do not transfer to the narrowed case and must not be cited for it.

Two sessions on one checkout, both with a coupled pair staged — a `cluster/<slug>` count in
`docs/trackers/issue-clusters.md` and the bug file it counts.

1. Session A stages its bug file and bumps its cluster's count.
2. Session B stages its bug file and bumps its cluster's count.
3. Either session runs `git commit -- <its own paths>` → `ledger-counts` refuses: the
   pathspec index carries A's count and HEAD's member set for B's cluster.
4. Either session runs `git commit` (bare) → `foreign-index` refuses: the shared index
   holds the other's paths.

There is no third form.

## Environment

Linux, git 2.x. codescout `experiments`. Any checkout shared by two or more Claude Code
sessions; this machine routinely runs six in this tree.

**Corrected 2026-09-02 (not by this file's author):** this block previously read
`core.hooksPath` → `scripts/`. That is false — `core.hooksPath` is **unset** here
(`git config --show-origin --get-all core.hooksPath` → exit 1, every scope), which is this
repo's *healthy* state and is asserted by
`tests/hook_config.rs::a_set_core_hookspath_must_point_at_a_directory_that_exists`; a *set*
value silently disabled every hook here for a day
(`docs/issues/archive/2026-08-30-core-hookspath-points-at-pre-rename-path.md`). Hooks reach
`scripts/` via pre-commit's generated `.git/hooks/pre-commit` plus `language: system`
entries in `.pre-commit-config.yaml`. Recorded rather than silently amended because the
false line had already been copied into a second file and a commit message before anyone
checked it — an `## Environment` block reads as background, so nothing treats it as the
claim it is.

**Second correction, same day, same source — when a hook edit actually reaches anyone.**
pre-commit clears unstaged changes before running hooks (`staged_files_only.py`; it is the
root cause of `74d7306647646956`, filed here the day before), so a `language: system` entry
executes the **committed** copy of its own script rather than the one in your editor.
Reproduced independently in a throwaway repo before acceptance, three cases:

```
hook-script edit UNSTAGED             -> ran the committed copy; the edit is inert
hook-script edit STAGED               -> ran the edit
further UNSTAGED edit over committed  -> ran the committed copy again
```

So **the moment a hook edit goes live is `git add`, not the editor save** — and that has two
consequences for this file. *For testing:* a proposed fix to either guard cannot be validated by
editing it and committing something, because the edit does not execute until it is staged; §
*Resume*'s probe has to be run with the change staged. *For the class this bug is filed under:*
that same `git add` makes the new rules live **for every other session on the checkout at
once**, with no signal to any of them — a session midway through the commit sequence can have
the guards change under it, authored by a peer it cannot see. That is
`cluster/shared-resource-carries-no-owner` holding about the **guards themselves**, not only
about the index they read.

*Reported by `codescout-8a` and reproduced here rather than accepted. The mechanism is also
visible in this session's own commit output without any probe: every commit made against a
dirty tree printed `Stashing unstaged files to …` and `Restored changes from …`, and the one
made against a clean tree printed neither.*

## Root cause

**FREQUENCY RE-ADJUDICATED 2026-09-14 — the narrowed case is real but INFREQUENT, and the
proportionate remedy is routing, not a cross-guard protocol.**

*Unit, because two of these numbers are not comparable without it.* An **ordered pair of
bug-file creations by different sessions into the same cluster**, whose ADD commits fall
within a window W. Population: 517 tagged bug files, 24 clusters, 51 active days, derived
at `5b3e8061` on 2026-09-14; session identity is the `Session-Id` trailer on the ADD commit.

```
within 30 min :  29 contended pairs   (0.3% of 9371 same-cluster pairs)
within  2 h   :  85                   (0.9%)
within  6 h   : 244                   (2.6%)
within 24 h   : 747                   (8.0%)
```

And the coarse upper bound, in a **different** unit — a `(day, cluster)` pair in which at
least one bug file was created, 263 of them:

```
monolith-era collision-eligible : 151/263  (57%)
post-split   collision-eligible :  69/263  (26%)   narrowing factor 2.19x
```

**Read the 26% as a ceiling and the 30-minute figure as the estimate.** Same-day is not
concurrency: two sessions filing into one cluster twelve hours apart never share an
uncommitted state. At the realistic window the rate is **29 events across 51 days**, about
one every other day — and only some fraction of those ever reach a commit attempt.

**CEILING, stated because it cannot be closed with what this repo records:** a commit
timestamp marks when work **ended**, not the window it occupied. True overlap needs edit
windows nobody logs, so every figure here is a proxy. It bounds the answer; it does not
settle it.

**Contention is concentrated, which matters more than the mean.** The clusters carrying it
are the large ones — `guard-narrower-than-its-name` (11 days with ≥2 sessions),
`selector-narrower-than-its-population` (8), `unclassified` (8), `doc-contradicted-by-code`
(8). A remedy that helps only the tail helps nothing.

**Verdict: do NOT build a cross-guard protocol.** At ~0.6 eligible events per day, with a
sub-fraction actually blocking, the machinery costs more than the jam. What the narrowed
case needs is for the refusal to ROUTE — name the owner holding the contested ledger and
say that their commit unblocks yours — which turns a two-hour choreography into one
message, and is OB position 3's *unconditional policy tied to a trigger that happens
anyway*: the refusal already fires. `93b30111` added exactly that routing to the pathspec
branch of `foreign-index` today. **What is owed next is to check whether `ledger-counts`
routes as well, and to re-measure this after a month rather than re-deriving it from the
same 51 days.**

**ANSWERED 2026-09-16 — `ledger-counts` DOES route, and by a better instrument than
`foreign-index`.** Five of its refusal branches carry the form *"IF YOU DID NOT TOUCH X, THIS IS
NOT YOUR DEFECT"*, name `python3 scripts/file-provenance.py <path>` as the way to reach the
owner, and put an ANSWERABLE question to them with its answers enumerated — *"landing now" or
"backed out"*, *"yes, not yet, or I will revert it"* — alongside *"waiting clears nothing on its
own: the index moves only when somebody stages"*. Pinned by
`tests/pre-commit-ledger-divergence.sh` § 5. That is `observer-blindness:OB-20`'s ceiling
already handled, which `foreign-index`'s `LIVE — <name> (pid N)` block does NOT do: a socket
address buys ARRIVAL and says nothing about what the addressee can reply. **So the routing
direction is done on this half, and the remaining difference runs the OTHER way** — the
instrument worth copying is `ledger-counts`'s question, into `foreign-index`.

Measured by sessionId `e5691fad-9f78-4cd1-ad14-edfdd1fee41f`, whose first pass grepped for
`foreign-index`'s own identifiers (`cc-socks`, `sessionId`, `uds:`), found a single comment, and
read that scoped zero as absence of the capability — a selector narrower than its population,
and the reason this answer cites the branch text rather than a grep count.

Two guards read the **same** discriminator in **opposite** directions, and nothing composes
them.

**STALE AS OF 2026-09-14 — the first bullet below no longer describes the code, and it is the
bullet the "opposite directions" framing rests on.** `foreign-index`'s pathspec `exit 0` was
REMOVED as the defect itself; its header now reads *"THE PREMISE IS FALSE, and the stand-down
was the entire defect"*, and the discriminator is kept with its meaning inverted so it selects
the REMEDY rather than standing the guard down. Two consequences for a reader of this section:
the two guards no longer read one discriminator in opposite directions, because `foreign-index`
no longer uses it for engagement at all; and a pathspec commit's temporary index holds ONLY the
paths it names, so `foreign-index` cannot see a peer's unrelated staged paths there — measured
2026-09-14, recorded in
`docs/issues/archive/2026-09-02-a-pathspec-commit-does-capture-staged-content-and-both-guards-stand-down.md`.

**The `ledger-counts` half of the pair still holds, so the deadlock this file documents is
real:** it has no pathspec exemption, and a coupled set split across a pathspec boundary still
mismatches against HEAD's corpus. The bullets are left standing rather than rewritten because
the second is load-bearing and the pair is how the section argues. Checked at the bytes by
sessionId `e5691fad-9f78-4cd1-ad14-edfdd1fee41f` on 2026-09-16.

- `scripts/pre-commit-foreign-index.sh:95-98` exits 0 when
  `${GIT_INDEX_FILE##*/}` matches `next-index-*` — the temporary index git builds for a
  pathspec commit. So with a foreign path staged, the pathspec form is the **only** accepted
  one. Its own header (`:91-94`) states this is *"the same discriminator
  scripts/pre-commit-unreviewed-content.sh uses, read in the opposite direction."*
- `scripts/pre-commit-ledger-counts.py:12` reads *"the INDEX and nothing else — `git
  ls-files` for the population, `git show :<path>`"* for content, and `main()`
  (`:314-413`) has **no pathspec exemption at all**. Under a pathspec commit the active
  index is HEAD plus the named paths, so any count whose member falls outside the pathspec
  is compared against HEAD's corpus and mismatches.

*Read in the source 2026-09-01 — the two exemption paths and their absence — not inferred
from the simulation above, which was run by another session and whose staged state no
longer exists to re-run.*

*Every line number in this section was re-checked against `HEAD` on 2026-09-02 and four of
five had drifted — `foreign-index` by one, `main()` from `:290-340` to `:314-413` — shifted by
`3bf2f5f5`, a commit by this file's own author, made after this section was written. The
conclusions did not move; only the coordinates did. Re-derive them before quoting rather than
trusting the pair, and note that `git status` reported worktree == index for all three scripts
at that check, so the copy read is the copy that executes (see § Environment).*

The deeper cause is `IC-17`'s missing field: **the git index records what changed and never
who changed it.** Both guards are workarounds for that absence, and they work around it with
opposite assumptions about which commit form is safe. Give the index an owner and the
tension dissolves — `foreign-index` could accept a bare commit restricted to your own
staged subset, which is exactly the form `ledger-counts` wants.

## Evidence

`foreign-index`'s pathspec exemption, `scripts/pre-commit-foreign-index.sh:95-98`:

```sh
idx="${GIT_INDEX_FILE:-}"
case "${idx##*/}" in
    next-index-*) exit 0 ;;
esac
```

`ledger-counts`' corpus source, `scripts/pre-commit-ledger-counts.py:12`:

```
This reads the INDEX and nothing else -- `git ls-files` for the population, `git show :<path>`
```

`main()`'s only early exits are `--fixture-*` (stdin-pure test modes) and *"ledger neither
staged nor on disk"*. No branch consults `GIT_INDEX_FILE`.

### Fresh instance 2026-09-03 — and it sharpens the claim in two places

sessionId `12dee32b-d0db-40c0-b79a-770720fb3eab`. A docs-only pathspec commit of 8 paths (6
class files under `docs/trackers/issue-clusters/`, the trunk ledger, one new bug file) was
refused by `ledger-counts` naming **a file outside the pathspec**: a peer's
`classify-conflates-two-malformed-reasons-under-one-message`, staged `A` and tagged
`cluster/unclassified` with no matching `**Members:**` append. `refuse an index commit
carrying another session's staged paths` **Passed** in the same run — both guards behaving
exactly as designed, in opposite directions, on one commit.

**1. "No ordering of correct steps escapes it" is right, but "no move" is the wrong word, and
the difference is load-bearing.** The hook's own text names a legal move — leave your bug file
unstaged, since `git ls-files` is the population. That move exists only when the unpaired file
is **yours**. When it is a peer's you cannot take it, because step 6 of
`docs/conventions/shared-checkout-commit-sequence.md` forbids the repair. So the precise claim
is that the set of **permitted** moves is empty, not the set of moves. Worth the extra word:
`--no-verify` *is* a move, the config argues one line above that *"a hook that fires on every
commit to say nothing is how `--no-verify` gets learned"*, and describing the state as "no move
available" is exactly the framing under which a blocked session reaches for it — in the
entangled case, when the guard is most load-bearing. **The exit is social, not procedural.**
This one cleared only when another session acted: the owner was identified positively
(`pre-commit-foreign-index`'s stager field, the session registry, and `Session-Id` trailers on
the `result-cap-marker-gate` branch — three instruments, three different sources, all naming
`c95ba99b`), asked, and committed their pair at `964df77e`. The blocked commit then passed as
`20083067` with nothing about it changed.

**2. The asymmetry, observed live rather than reasoned about.** A concurrent peer
(`66523284`) committing `docs/trackers/prompt-hamsa-audit-log.md` against the *same broken
index* saw `(no files to check) Skipped` and committed straight through, then reported
"pathspec commit clears it" as a general remedy. It does not: `files:` decides whether
`ledger-counts` **runs**, matched against the committer's own paths, and once it runs the
pathspec is invisible to it. Two sessions, one index, opposite outcomes, neither reading
wrong. **So the population that meets this bug is exactly the sessions doing bug-file or
ledger work** — a session committing Rust never sees it, which is why it stays open.

**3. Why publishing the correction did not work, which is the transferable part.**
`.pre-commit-config.yaml:122-135` already states this, in terms, and records that *"two
sessions misread this the same way within an hour"*. Two more of us misread it identically
anyway, so "state it in the config" is **falsified** here rather than unlucky. The reason is
read-surface, not diligence: the warning lives in the hook's **config**, the misreading happens
at the hook's **output**, and `(no files to check) Skipped` is pre-commit's generic string — not
the hook's — so the one surface a committer actually reads is the one surface that cannot carry
the correction. That is `CLAUDE.md` § *Observer Blindness*'s own shape: a bound published to
the enforcement layer, whose audience never reads it. A concrete remedy that informs without
widening the refusal (which the config rightly argues against): `always_run: true` plus an
explicit in-scope / out-of-scope line the hook **prints itself**.

## Hypotheses tried

1. **Hypothesis:** one guard is simply wrong and should be relaxed.
   **Test:** read both guards' stated rationale and the defect each was built against.
   **Verdict:** rejected. `foreign-index` exists because `1b40dabd` committed a peer's entire
   `OB-6` entry under another session's message; `ledger-counts` exists because a count
   without its member is a silently-wrong ledger. Relaxing either restores a live defect.

2. **Hypothesis:** a consent channel — one guard accepts an asserted "the other session
   agreed."
   **Test:** reasoned against the guard's purpose.
   **Verdict:** rejected, and it should stay rejected. A guard that reads an asserted consent
   is a guard you can talk out of refusing.

3. **Hypothesis:** hand choreography is a sufficient answer.
   **Test:** performed once, 2026-09-01 — five steps, no `--no-verify`: b7 reverted its count
   bump → 3e committed `1fc91b93` → b7 restored and committed `39f64a5b`.
   **Verdict:** deferred. It works and it is not a fix: it costs two hours, requires both
   sessions live and responsive, and leaves the tree red mid-sequence for every other
   session on the checkout.

## Fix

Not designed. Three directions, none costed:

- **An owner field on the index** — the root remedy `IC-17` names. `foreign-index` already
  resolves a staged path to a `Session-Id` via `$GIT_DIR/session-stage-log`, so the data
  exists; what is missing is a commit form that commits *your* subset of the shared index
  without a pathspec.
- **Teach `ledger-counts` the pathspec index.** When `GIT_INDEX_FILE` is `next-index-*`,
  evaluate counts against `HEAD ∪ pathspec ∪ the shared index`, so a coupled pair split
  across two sessions is not read as a broken count. Narrower, and it weakens the guard in
  exactly the case a genuine miscount looks the same.

  > **That objection is MOOT as of 2026-09-07, measured — which makes this the cheap
  > direction rather than the risky one.** The count gate was retired: `pre-commit-ledger-counts.py`
  > no longer enforces a stored count, it *refuses* one (`no_class_field_states_a_bare_n`), and
  > what it enforces instead is *"a class gaining a member must name it"* — a one-line append
  > carrying **no number**. Measured with its control: **0** `**Members:**` lines carry a bare
  > `n=`, against **17** `Members:` lines present. Widening the guard's index view therefore
  > cannot reintroduce a miscount, because the miscount class no longer exists.
  >
  > Two further facts the probe turned up, both at the bytes. `ledger-counts` reads content via
  > `git show :<path>`, which resolves against whatever `GIT_INDEX_FILE` names — so under a
  > pathspec commit it already sees the **temp pathspec index** and nothing else; there is no
  > `--git-dir` or `next-index` handling anywhere in the script. And its dispatch is now **scoped
  > to the committer's own paths** (`scripts/pre-commit-run.sh`: it runs only when the commit
  > touches `issue-clusters.md` or a `docs/issues/*.md`), so an already-broken ledger no longer
  > blocks an unrelated committer — a latency bound rather than a correctness hole, as that
  > script says at the site.
  >
  > **The empty intersection is still real and this does not close it** — both guards still run,
  > and the coupled pair must still land together. What changed is that the coupled edit is now
  > number-free, so a peer's commit cannot invalidate it between writing and committing, and the
  > gate documents a third state: leaving the bug file **unstaged** passes, because `git ls-files`
  > is the population and an untracked file is invisible to it. That escape is lossy and the gate
  > says so.
- **Per-session worktrees**, which dissolve this and most of `IC-17` — and which
  `pre-commit-unreviewed-content.sh`'s own header already names as the only complete answer.


### Direction 3 is FALSIFIED — per-session worktrees do not dissolve this (2026-09-02)

Reported by `codescout-8a`, who hit the same empty intersection **inside a private linked
worktree** (`.worktrees/audit-shards-t7`) during a `git rebase` — the one configuration this file
named as the escape.

1. The rebase stopped mid-replay on a transient `index.lock`. The staged content was commit
   `79a03aab`'s own diff, replayed by their own rebase. **A linked worktree's index is
   per-worktree**, so no peer could have staged into it.
2. `git commit -C 79a03aab` was refused by `pre-commit-foreign-index.sh` as *"paths staged by
   another session"*, attributed to `(unrecorded)`.
3. The hook's own prescribed remedy is **structurally unavailable** there:
   `fatal: cannot do a partial commit during a cherry-pick.`

**The discriminator is the defect, and it sits one layer above where this bug was filed.** The
guard keys on *"is this staging CLAIMED?"* rather than *"is this index SHARED?"* — and `rebase`
stages through plumbing that writes no `session-stage-log` entry, so a session's **own** paths read
as foreign. That is `IC-2` (a gate keyed on an event it cannot observe substitutes a proxy) rather
than `IC-17`, and it means isolating the resource does not help while the proxy stays wrong.

**Both of the guards they proposed were then MEASURED AND REJECTED, and what shipped is
neither.** Superseded by `docs/issues/archive/2026-09-02-foreign-index-prescribes-a-remedy-git-refuses.md`
(`d5af3d3ceff1d08c`), fixed at `74b9cc67`, patch-id
`0e7feedf232c5ed9e22fd975c6fe36baa109e1d2`. Read that file rather than the two bullets this
paragraph used to carry:

- *exit 0 in any linked worktree* (`--git-dir` ≠ `--git-common-dir`) proves **linked
  worktree**, not **unshared index**. Two sessions in the *same* worktree share its index
  exactly as two share the main checkout's, and the guard already handles that correctly —
  `session-stage-log` lives at `$git_dir/…`, which is per-worktree. It would have disarmed
  the guard where it currently works, on a machine running 16 sessions with worktrees as
  the isolation mechanism. **Rejected.**
- *exit 0 while a rebase or cherry-pick is in progress* is **wider than the defect**.
  Measured 2026-09-02 in a throwaway repo: a rebase stopped with `rebase-merge/` present and
  `CHERRY_PICK_HEAD` absent commits by pathspec fine, so the prescribed remedy still works
  there and the guard must not stand down. **Rejected.**

What shipped is the narrower condition — stand down **only** when `CHERRY_PICK_HEAD` or
`MERGE_HEAD` exists, which is exactly the set where git refuses `git commit -- <path>`. Both
the main checkout and shared worktrees stay fully guarded, and the `no sequencer -> still
refuses` control in `tests/hooks-discrimination.sh` § 7 is the single case that fails if this
is ever widened to an unconditional exit.

**They used `--no-verify` for that one commit and disclosed it**, having identified the content
*positively* first rather than by elimination: `git patch-id --stable` of the staged diff was
`09a31bb672d83b6c03c1694c23bc5802f73baa31`, byte-identical to `79a03aab`'s own. That is the right
shape for the one case where the guard is provably wrong, and it is worth separating from the habit
the guard's own text warns about — the disclosure and the positive identification are what make it
different.

**What this changes here:** § *Fix* direction 3 (*"per-session worktrees, which dissolve this"*) is
wrong as written and must not be costed as an escape. Directions 1 and 2 stand, and both remain
open — **this bug is NOT closed by that fix.** The entangled-ledger deadlock this file documents is
untouched: `74b9cc67` only covers the sequencer-stop route, where git itself refuses the remedy. A
fourth direction is now **shipped** for that route — fix the discriminator, asking a question git
can answer instead of one it cannot.
## Tests added

`tests/commit-mine.sh` (own CI job `commit-mine-tests`) — R1–R3 reproduction, F1–F9 contract;
red first (17 passed / 20 failed), then 37/0. `scripts/mutation-probe.sh`, 8 mutations one per
guarded site, **8 of 8 killed**; the suite header records which assertion kills each, including two
backstops (`b.txt is not in HEAD`, `HEAD's IC-1 lacks B's line`) that kill nothing alone because an
earlier guard refuses first. `tests/hooks-discrimination.sh` 151/0 and
`tests/pre-commit-ledger-divergence.sh` 24/0 unchanged.

None. This is a report, not a fix. The simulation harness that produced the six-row table
(`GIT_INDEX_FILE` + `git read-tree HEAD`, with a HEAD-only control) is the right shape for a
regression test and was not retained.

## Workarounds

The five-step hand choreography under *Hypotheses tried* #3. Never `--no-verify`: both
guards are protecting a real defect, and the entangled case is exactly when they are load-bearing.

## Resume

**The probe this section asked for was RUN on 2026-09-07 and its premise is gone. Read § *Fix*
direction 2 before re-deriving anything.** The question was whether teaching `ledger-counts` the
shared index reintroduces the miscount it was built to catch. **There is no longer a miscount to
reintroduce** — stored counts are not merely absent from the ledger, they are *forbidden* by the
same script (`no_class_field_states_a_bare_n`). Measured with its control: **0** `**Members:**`
lines carry a bare `n=`, against **17** `Members:` lines present, so the zero is a measurement and
not a broken pattern.

So direction 2's stated cost — *"it weakens the guard in exactly the case a genuine miscount looks
the same"* — no longer applies, and it is now the cheap direction rather than the risky one.

**What is still owed** is narrower than this section used to ask: decide between direction 1 (an
owner field on the index) and direction 2 (teach the guard the pathspec index), knowing that 2 is
no longer trading against a correctness hole. Direction 3 stays falsified — see the block above.

### Re-read 2026-09-24 — the `CODESCOUT_INDEX_ACK` escape does not reach this shape

26 commits touched `pre-commit-foreign-index.sh`, `pre-commit-ledger-counts.py` or `pre-commit-run.sh`
since the 2026-09-07 probe. The one that reads like a path between the two guards is the index ack
(`fc1ad175`, `96d839c3`, `b37b888a`). **It is not one, by construction.** `scripts/pre-commit-foreign-index.sh`
honours `CODESCOUT_INDEX_ACK` (`:359`) only when `joint` (every contested path is half of a rename whose
other half is yours) or `all_contested` (a pathspec commit where `mine` is empty). The entangled-ledger
commit always has `mine` non-empty — the committer's own bug file — and no rename pairing, so it takes
the ordinary refusal.

The script's own argument for scoping the ack is the premise this bug falsifies: *"Under bare a narrower
route always exists and the guard prints it — `git commit -- <your paths>`"*. For a coupled file carrying a
peer's hunk, the pathspec form takes the whole worktree file, so that narrower route is refused too
(`93b30111`: *a pathspec commit DOES capture*). **Code-read verdict, not a live reproduction** — the
scratch-clone repro is the natural first red for whichever direction is chosen. Decision between
directions 1 and 2 still owed. Checked by sessionId `e4fbc7ef-27b7-4707-8469-ccdffa8e4e92`.

### Fixed 2026-09-24 — direction 1, `scripts/commit-mine.sh`

Operator chose direction 1. Landed as **`d859d04b`, patch-id `4b8dc425cc40fc65c42e148f5d5029d11eb5c4b8`**.

`scripts/commit-mine.sh -m "..."` builds a private `GIT_INDEX_FILE` from HEAD plus only the staged
entries the foreign-index guard attributes to the caller, and commits from it — so all three guards
judge exactly the caller's set: foreign-index finds no foreign path, unreviewed-content stands down
(not a `next-index-*` index, and every entry is one the caller staged), ledger-counts reads the
private index and sees the coupled pair together. The owner lookup is **not** copied: the guard
gained a read-only `--classify` mode that prints its own loop's verdict, and every stand-down that
fails open in the guard fails closed there (exit 2/3). No shared-index repair is needed afterwards — an
entry you own holds the blob you just committed — and the recorder already ignores private-index
writes (`scripts/post-index-change-stage-log.sh:102-110`). The bare-commit refusal now names the helper.

**Reproduced live before the fix** (not only code-read, as the 2026-09-24 re-read above had it):
`tests/commit-mine.sh` R1–R3 build the entangled index in a throwaway repo and all three commit forms
refuse, with the three guards' own texts. They stay as regression cases.

**The limit, stated at the site:** one index entry holding two authors' hunks — a peer re-staged the
file over yours — is still refused. Ownership is per `(blob, path)`, so that entry is theirs and is
left out, and the refusal that follows is correct rather than a deadlock of two right guards.

First real use: `d859d04b` itself was committed with the helper, through the live six-hook chain.

## References

- `docs/issues/archive/2026-09-02-foreign-index-prescribes-a-remedy-git-refuses.md`
  (`d5af3d3ceff1d08c`) — the sequencer-stop route out of this deadlock, and the only one
  fixed so far (`74b9cc67`). It carries the reproductions that rejected both of the
  originally-proposed guards.
- `docs/plans/archive/2026-09-01-shared-checkout-commit-sequence-guide.md` — the friction this bug
  is the guard-side half of; § *Where a two-author commit is genuinely unrepresentable*
  carries the simulation.
- `docs/trackers/issue-clusters.md` § `IC-17` — the class; its *Mechanism status* line
  already names the git index as unowned.
- `docs/issues/archive/2026-09-01-an-unstaged-pre-commit-config-blocks-every-session.md` and
  `docs/issues/archive/2026-09-01-pre-commit-stash-removes-every-peers-unstaged-work.md` — sibling
  hook defects on the same shared surface. **Both closed 2026-09-07 (`074b749e`) by retiring
  the pre-commit framework; this one is NOT, and the difference is the point.** Those two
  were defects OF the framework and died with it. This one is a property of the shared git
  index, which no hook change touches — so a reader who sees the siblings archived should not
  infer that the entangled-index problem went with them.
- `docs/trackers/response-envelope-session-log.md` — `F-2`, `F-3`, `F-5`.
- Simulation method and the six-row table: session `codescout-3e`, 2026-09-01.
