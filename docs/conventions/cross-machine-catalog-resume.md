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
or after any catalog loss.** It is a normal, expected process — not an incident.
A clone is *supposed* to arrive with three layers missing; this page is how you
put them back and how you tell the difference between "missing" and "broken".

First measured end-to-end 2026-08-28, pulling 437 commits onto a laptop after a
desktop work stream. Every number below came from that pass.

## Why a clone is never enough

codescout splits its state across two stores with **opposite** durability:

| Layer | Lives in | Travels with `git pull`? |
|---|---|---|
| Markdown bodies, frontmatter, `entry_prefix`, `entry_high_water_*` | the repo | **yes** |
| Semantic index (code chunks + memory vectors) | Qdrant / local store | **no** |
| `cites` edges (the link graph) | `catalog.db` | **no** |
| Artifact **augmentations** — `prompt`, `params`, `params_schema`, `render_template`, `entry_collection` | `catalog.db` | **no** |
| Event log, observations | `catalog.db` | **no** |
| Audit trail (`catalog_audit`) | `catalog.db` | **partial** — see below |

`~/.local/share/librarian/catalog.db` is machine-local and gitignored, and it is
**machine-global** — one DB spanning every repo on the host, not one per project.
Both facts matter below.

**Each missing layer is silent, and silent in a different way.** That is the whole
reason this page exists:

- `reindex` **preserves** augmentation keyed by id rather than regenerating it — so
  it reports success and repairs nothing.
- `doc(get)` returns `augmentation: null` with no comment.
- A missing `cites` edge is indistinguishable from an artifact that cites nothing.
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

**A fifth mode has the OPPOSITE shape, and it is not on the table above.** The four
above are state that fails to arrive. This one is state that arrives *without* its
catalog counterpart: **an artifact moved on the other host.** Because
`id = sha256(abs_path)`, `doc(action="move")` re-keys the row *there* and drops the
old one — but git carries only a file rename, so your catalog keeps a row keyed on a path
that no longer exists. Archiving a bug file is the routine case, and it happens constantly.

The symptom is reported, but you have to look at the right field:

```
librarian(action="doctor")
  → "missing_file": 2    ← THIS is the check. It names the artifact and its dead path.
librarian(action="link_scan")
  → "unreadable": 2      ← corroborating, but only ARTIFACT IDS — resolve them yourself
index(action="verify")
  → "orphan_count": 2    ← the semantic index holds point-sets for the vanished paths
```

`reindex` repairs the catalog side (`removed: N`) and `index(action="build")` clears the
orphans. Measured 2026-08-31: the other host archived two bug files it had fixed; the pull
brought both renames, and this host held both stale rows until a reindex.

**None of the three says "your catalog is stale after a pull" — and that is enough to miss
it.** `missing_file` is one row among ~30 checks in a 127-violation report, and it reads as
a local-hygiene problem rather than a sync consequence. On the 2026-08-31 pass the value
went 0 → 2 across the pull, and the session carried the earlier `0` forward and only
noticed via `link_scan`'s `unreadable` — then nearly wrote *"doctor stays clean, it has no
such check"* into this very page. It has the check. Re-read it after every pull rather than
trusting a reading taken before one.



## The sequence

Run in this order. Later steps read state the earlier ones write.

### 1. Pull, and confirm it was a fast-forward

```
git fetch --all --prune && git status
git pull --ff-only
```

`--ff-only` is the point: if the branch diverged you want to know before any
repair runs against a tree you did not expect.

### 2. Reindex the catalog

```
librarian(action="reindex")
```

Adds rows for files the catalog has never seen. **Do this before any `doc(find)`
query** — a `find` against a stale catalog returns a confidently wrong empty set. The
response's `unindexed_hint` on a prior call is the tell you skipped it.

*2026-08-28: 99 added, 67 updated, 23 removed, 165 embedded.*

**Reindex is also the repair for a move made on the other host.** Any artifact the other
machine archived or renamed leaves this catalog holding a row keyed on the pre-move path
(`id = sha256(abs_path)`); the pull brings the rename, not the re-key. The `removed:` count
(for a row that carries history, `vanished_kept_ids`) is where that shows up. Skip this step and `doctor`'s `missing_file` is what names it —
re-read that field after every pull, because a reading taken *before* the pull says 0. See
§ *Why a clone is never enough*, fifth mode.

*2026-08-31: 4 added, 8 updated, **2 removed**, 12 embedded — the two removals were bug
files the other host had fixed and archived the same day.*

**A moved artifact that carries local history is kept, not removed.** `removed:` counts only
rows with no events and no augmentation. A pulled move of an artifact that carries either
leaves its old row in the catalog, cleared of everything its file supplied (title, fields,
chunks, vectors), with its events and augmentation intact. The response lists it in
`vanished_kept_ids` and `vanished_kept_paths` and does not count it in `removed:`; read those
two fields after every pull. The kept row stays in the catalog and is reported on every
reindex while its file stays gone; no `doc` action carries its history to the file's new path.
Before 2026-11-12 reindex deleted such a row, and its events and augmentation survived only as
`catalog_audit` images.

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

Then **partition the violations three ways before touching anything** — they need
opposite responses, and the report does not separate them for you:

1. **Machine-local drift** — `augmentation_declared_but_absent`. This is your work.
2. **Pre-existing content debt** — `terminal_status_with_caveat`,
   `cited_prefix_with_no_definer`, `entry_dated_stale`,
   `entry_cited_from_outside_but_undeclared`. These travel in git and are
   *identical on every machine*. They are not caused by the move and are not
   yours to fix as part of a resume.
3. **Other repos** — `abs_path_outside_managed_roots`, and most `missing_file`.
   The catalog is machine-global, so it holds rows for every repo on the host.

**`missing_file` has TWO populations and this triage used to collapse them.** Most rows are
category 3 and correctly ignorable. But a row whose path is **inside this project** means an
artifact moved on the other host and your catalog never re-keyed — category 1, your work,
and repaired by `reindex`. Read the paths, not just the count: project-internal paths render
*relative*, foreign repos stay absolute (§ *Traps*, second trap), so the leading `/` is the
discriminator. Measured 2026-08-31: this page's own "most `missing_file`" line is why a
session skipped the field entirely and found the stale rows only via `link_scan`'s
`unreadable` — the guidance was right about the majority and wrong about the case the
reader was in.

**Never run `fix=prune_missing` as part of a resume.** Those rows may be perfectly
valid for a repo that is simply in a different state on this machine. Pruning is
destructive and the resume is not the moment to decide.

*2026-08-28: 125 violations — 22 machine-local, 65 content debt, ~23 other repos.
Only the 22 were in scope.*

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
and the **catalog**. Both bit during the 2026-08-28 pass.

- **Untracked files appeared mid-session** — two `resume-*.md` trackers, written by
  a peer at 12:45. `git add -A docs/` would have swept them into a commit that had
  nothing to do with them. **Stage explicit paths, never `-A`**, and re-read
  `git status --short` before every commit. The failure mode is already on record:
  `bug-fix-session-log:F-60`, *"a peer's routine commit absorbed this session's
  uncommitted `append_entry` writes."*
- **With linked worktrees present, an unpinned write lands in the active project.** The answer
  carries `wrote_to`, the checkout it reached. On a resume that is the main checkout. To write in
  another tree, pass `workspace=<path>` on the call; for longer work there, `workspace(action="activate")`.
- **Subagents must not call `workspace(action="activate")`.** It mutates the
  *parent's* active project mid-turn
  (`docs/issues/archive/2026-08-23-subagent-activate-mutates-parent-active-project.md`, since fixed and archived).
  Brief them to pass `workspace=<path>` per call instead. All four restore agents on
  this pass were briefed that way and none tripped it.

## Related

- `get_guide("tracker-conventions")` — what a box is, the citation grammar, the two entry lines (`**Valid:**`, `**Rests on:**`)
- `get_guide("librarian")` — augmentation lifecycle, `merge` semantics
- `docs/conventions/retrofitting-trackers-for-filtering.md` — making entries filterable (a box)
- `docs/trackers/archive/bug-ledger-resume-2026-08-28-2026-10-30.md` — the handoff this process was derived from
