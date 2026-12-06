# Doctor Health

> ⚠ **Unreleased — on the `experiments` branch only.** Not in v0.15.0 and not on
> crates.io; the API may change without notice. The full cohort is listed under
> `[Unreleased]` in
> [CHANGELOG.md](https://github.com/mareurs/codescout/blob/experiments/CHANGELOG.md).

`librarian(action="doctor")` checks each checkout's derived index, which is rebuilt from the
files: a file that disappears leaves the index on the next read, and one that comes back
returns with it, so there is no index row to collect or repair.

## `doctor`'s health block

```text
librarian(action="doctor")
```

The report carries a `catalog_health` block. Its keys:

- `declared_roots`, `unregistered_worktree_dirs` — the configuration checks, with
  what each examined;
- `archived_fix_shas`, `open_bug_source_citations` — the coverage of two bug-record
  checks;
- `row_checks_scoped_by_project`, `entry_validity_scoped_by_project`,
  `cited_prefix_scoped_by_project` — findings scoped out of the report, by project;
- `cross_root_cites_edges` — citations that cross the scope's boundary;
- `hint` — one sentence per condition a reader can act on.

## No repair

`doctor` only reads. A call with a `fix` is refused: author a missing augmentation sidecar by
hand and commit it.

## Where this lives

`src/librarian/tools/doctor.rs` for the checks and the health block.

## Related

- [Librarian](librarian-embedded.md)
