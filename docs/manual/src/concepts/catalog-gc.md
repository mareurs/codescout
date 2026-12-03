# Catalog GC &amp; Repair

> ⚠ **Unreleased — on the `experiments` branch only.** Not in v0.15.0 and not on
> crates.io; the API may change without notice. The full cohort is listed under
> `[Unreleased]` in
> [CHANGELOG.md](https://github.com/mareurs/codescout/blob/experiments/CHANGELOG.md).

The artifact catalog tolerates files disappearing. A row whose file is gone is
stamped, not dropped — and if the file comes back, the row does too.

## Why a grace period

The catalog is keyed by absolute path, and paths move for reasons that have
nothing to do with an artifact being deleted: a branch checkout, a rebase, a
worktree pruned, a rename in progress. Dropping a row the moment its file is
missing loses that artifact's entire history — events, observations, links,
augmentation params — for what is usually a transient absence.

So the catalog records *when* a file went missing (`missing_since`, schema v10)
and defers the consequences.

## What the stamp changes

| Surface | Behaviour once past the grace window |
|---|---|
| `doc(action="find")` | Row is hidden (listing and semantic search) |
| `doc(action="get")` | Still returns it — an explicit id is an explicit request |
| `librarian(action="doctor")` | Still reports it, and counts it |

Hiding is deliberately confined to the surfaces an agent browses. A stale row
should stop polluting "what's live right now?" without becoming unreachable to
someone who holds its id.

An existence-based reconciliation pass (`reconcile_missing_since`) stamps rows
whose files vanished and *clears the stamp* on rows whose files returned. It
runs throttled and best-effort on ordinary librarian calls, so a catalog that
drifted heals without anyone remembering to run a repair.

## `doctor`'s health block

```text
librarian(action="doctor")
```

The report carries a `catalog_health` block. It holds no row count of the old
catalog: doctor reads each checkout's derived index. Its keys:

- `declared_roots`, `unregistered_worktree_dirs` — the configuration checks, with
  what each examined;
- `archived_fix_shas`, `open_bug_source_citations` — the coverage of two bug-record
  checks;
- `row_checks_scoped_by_project`, `entry_validity_scoped_by_project`,
  `cited_prefix_scoped_by_project` — findings scoped out of the report, by project;
- `cross_root_cites_edges` — citations that cross the scope's boundary;
- `audit` — the health of the audit trail;
- `hint` — one sentence per condition a reader can act on.

## Repair

`doctor` repairs no catalog row. Its one `fix`, `export_augmentations`, writes
each augmentation's shape to a committed sidecar; it is a dry run until
`confirm=true`.

## Where this lives

`src/librarian/catalog/gc.rs` (the `catalog_meta` accessors and grace/cutoff
helpers), the v10 migration, and `src/librarian/tools/doctor.rs` for the checks.

## Related

- [Librarian](librarian-embedded.md)
