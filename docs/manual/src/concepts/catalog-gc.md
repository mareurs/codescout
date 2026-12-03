# Catalog GC &amp; Repair

> ⚠ **Unreleased — on the `experiments` branch only.** Not in v0.15.0 and not on
> crates.io; the API may change without notice. The full cohort is listed under
> `[Unreleased]` in
> [CHANGELOG.md](https://github.com/mareurs/codescout/blob/experiments/CHANGELOG.md).

No call collects or repairs rows of the old artifact catalog. `find`, `get` and `doctor` read
each checkout's derived index, which is rebuilt from the files: a file that disappears leaves
the index on the next read, and one that comes back returns with it. The old catalog file stays
on disk for the audit trail and for `librarian(action="doctor", fix="export_augmentations")`.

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

`src/librarian/tools/doctor.rs` for the checks and the health block.

## Related

- [Librarian](librarian-embedded.md)
