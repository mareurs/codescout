---
kind: convention
status: active
title: Cross-Machine Catalog Resume
owners: [marius]
tags:
  - librarian
  - catalog
  - onboarding
  - cross-machine
---

# Cross-Machine Catalog Resume

**Run this when you pull codescout onto a machine that has not been building it,
or after any loss of its machine-local state.** It is a normal, expected process — not an incident.
A clone is *supposed* to arrive with layers missing; this page is how you
put them back and how you tell the difference between "missing" and "broken".

First measured end-to-end 2026-08-28, pulling 437 commits onto a laptop after a
desktop work stream. Every number below came from that pass.

## Why a clone is never enough

codescout keeps its state in stores with **opposite** durability:

| Layer | Lives in | Travels with `git pull`? |
|---|---|---|
| Markdown bodies, frontmatter, `entry_prefix`, `entry_high_water_*`, augmentation sidecars (`docs/augmentations/`) | the repo | **yes** |
| Derived index of the checkout (documents, keys, links, events) and its vectors sidecar | the checkout's `.codescout/`, gitignored | **no** — the index is rebuilt from the files on the next read; its vectors by `reindex` |
| Semantic index (code chunks + memory vectors) | Qdrant / local store | **no** |
| Audit trail (`catalog_audit`) | `catalog.db`, machine-local | **partial** — see below |

**Each missing layer is silent, and silent in a different way.** That is the whole
reason this page exists:

- A semantic `doc(find)` over a checkout whose vectors are not built answers from fewer
  chunks; its `semantic_coverage: {embedded, chunks}` is the tell (`embedded < chunks`).
- Memory points missing from the store make `recall` return *fewer* results, never
  an error.

Nothing fails. You just quietly get less.

**The audit trail is "partial," not "no," and the partiality runs in the direction
you don't expect.** `catalog_audit` itself — the live, per-row insert/update/delete
log — is machine-local like everything else in `catalog.db` and does not travel.
What *does* travel is a curated export: `librarian(action="audit_log",
export=true)` writes this host's own new rows, scoped to the repo being queried,
into a per-host-per-month file under `.codescout/audit/*.jsonl`; committing that
file is what lets `audit_log`'s query mode merge it back in on any host that has
the repo checked out (`get_guide("librarian")`'s `audit_log` row). So after a bare
`git pull`, a fresh clone's `audit_log` can answer "who deleted this, on the other
machine" — the other host's shard arrived as a file — but knows **nothing about
this host's own past** until this host runs its own `export=true` at least once;
there is no bootstrap read of the local `catalog_audit` table backward in time.
And the reverse gap is silent in the usual way: a host that never calls
`export=true` (or exports but never commits the file) is indistinguishable from a
host that made no catalog changes at all — freshness is bounded by each host's
*last export*, not by its actual activity.

**A document moved on the other host arrives as a rename.** The derived index follows the
file on the next read, so `doc(find)` and `doc(get)` by key see the new path. What can be left
behind is a *citation* of the old path, and the semantic index's points for the old path:

```
librarian(action="link_scan")   → the dangling citations, by document
index(action="verify")          → "orphan_count": points for paths that are gone
```

`index(action="build")` clears the orphans; a dangling citation is repointed by hand (or by
the `doc(action="move")` that should have moved it).

## The sequence

Run in this order. Later steps read state the earlier ones write.

### 1. Pull, and confirm it was a fast-forward

```
git fetch --all --prune && git status
git pull --ff-only
```

`--ff-only` is the point: if the branch diverged you want to know before any
repair runs against a tree you did not expect.

### 2. Embed the derived index

```
librarian(action="reindex")
```

The derived index itself needs no step: every read refreshes it from the files, so a
`doc(find)` right after the pull already lists what the pull brought. `reindex` fills its
vectors for semantic `find`; its `derived_embed` block reports `chunks`, `embedded` (made by
the embedder), `from_cache` and `errors`. A checkout that has not opted in (no
`/.codescout/derived.db*` line in its root `.gitignore`) is refused with the line to commit.

### 3. Repair memory vectors

```
index(action="verify")     # read-only; reports memories on disk with no point
./target/release/codescout migrate-memories --in-place
```

`verify` names the gap; `migrate-memories --in-place` reads the memories from disk
**server-side** and re-embeds them. Check `skipped` in the JSON result — a non-zero
`skipped` means those rows kept old vectors and are still on the previous embedding
convention.

*2026-08-28: 21 of 23 memories were on disk with no point — invisible to `recall`,
with no error anywhere. After: 23 upserted, 0 skipped, 7 anchors attached.*

### 4. Rebuild the semantic index

```
index(action="build")      # returns immediately; runs in background
index(action="status")     # poll — file_count and chunk_count climb
```

`git_sync.behind_commits` in the `verify`/`status` output is the honest measure of
how stale it was.

*2026-08-28: 437 commits behind, 116 files missing, 23 orphans.*

### 5. Scan for what is left

```
librarian(action="doctor")
```

Then **partition the findings two ways before touching anything** — they need
opposite responses, and the report does not separate them for you:

1. **Machine-local** — `claim_held_by_live_session`, `claim_held_by_dead_session`,
   `claim_unresolvable_here`, `declared_root_missing`, `unregistered_worktree_dir`. They
   depend on the sessions, paths and worktrees of this host. `claim_unresolvable_here` for a
   claim made on the other host is not evidence the claim is dead.
2. **Content debt** — every other check (keys, augmentation sidecars, bug records,
   statement validity). It reads the committed and working-tree files, so it is *identical on
   every machine* with the same tree. It is not caused by the move and is not yours to fix as
   part of a resume.

`summary.served` names each checkout the report read and how; a checkout `pending` or
`failed` was checked by nothing.

## Verify the resume

Do not trust the steps; check the outcomes.

```
index(action="verify")                 # git_sync.status, memories.missing_count → 0
codescout box <key> find "<words>"          # an entry of a migrated ledger answers
```

The last one is the real test: it is the call CLAUDE.md documents for browsing
entries.

## Traps measured on the 2026-08-28 pass

Both produced **plausible output**, which is what makes them dangerous — none
raised an error.

**Counting bare `---` to find duplicate frontmatter reports ~22× too many.**
Session logs use `---` as an entry separator: same string, different position. A
sweep for duplicated frontmatter must count a frontmatter-only key instead:

```
for f in docs/trackers/*.md; do
  n=$(awk 'NR<=60 && /^kind: /{c++} END{print c+0}' "$f")
  [ "$n" -ge 2 ] && echo "$n $f"
done
```

*Naive version: 22 hits, all false. Correct version: 1.*

**Filtering doctor output by an absolute project path matches nothing.** Response
paths are **relativized** — project-internal paths render relative
(`docs/trackers/<name>.md`) while foreign repos stay absolute. So
`grep -v '/home/.../codescout'` excludes *nothing*, which reads exactly like "this
project has no violations." Filter on the leading `/` instead: absolute means
another repo. See `get_guide("progressive-disclosure")` § Path-relative annotation.


## You are probably not alone in the checkout

A resume pass shares two things with any concurrent session: the **working tree**
and the **machine-local stores**. Both bit during the 2026-08-28 pass.

- **Untracked files appeared mid-session** — two `resume-*.md` trackers, written by
  a peer at 12:45. `git add -A docs/` would have swept them into a commit that had
  nothing to do with them. **Stage explicit paths, never `-A`**, and re-read
  `git status --short` before every commit. The failure mode is already on record:
  `bug-fix-session-log:F-60`, *"a peer's routine commit absorbed this session's
  uncommitted `append_entry` writes."*
- **With linked worktrees present, an unpinned write lands in the active project.** The answer
  carries `wrote_to`, the checkout it reached. On a resume that is the main checkout. To write in
  another tree, pass `workspace=<path>` on the call; for longer work there, `workspace(action="activate")`.
- **A subagent may call `workspace(action="activate")` where the server knows it** (Claude Code
  with the companion plugin, OpenCode): it moves only that subagent. Elsewhere, brief it to pass
  `workspace=<path>` on each call.

## Related

- `get_guide("tracker-conventions")` — what a box is, the citation grammar, the two entry lines (`**Valid:**`, `**Rests on:**`)
- `get_guide("librarian")` — augmentation lifecycle, `merge` semantics
- `docs/conventions/retrofitting-trackers-for-filtering.md` — making entries filterable (a box)
- `docs/trackers/archive/bug-ledger-resume-2026-08-28-2026-10-30.md` — the handoff this process was derived from
