---
kind: entry
status: in-force
title: Catalog SQL & Migration Hazards
anchors:
- src/librarian/filter.rs sha256:5bcf848b0b2a68fe1cceaac4e5e9b17e5a192a8450eb039c2c719867964a472b
- src/librarian/reindex_progress.rs sha256:6ef4a4e4caca6950fc08b01243708556d69154dfd093771d7e2829904f60d9f9
- docs/issues/archive/2026-07-17-like-escape-idiom-duplicated-no-shared-helper.md sha256:9a0f45bddaffbbc8f6769b811861d76d40d26f405392914068b2e6e4574198dd
- src/librarian/util.rs sha256:2fe7fc71173b6b7b6eb6ed9b210ed1c5453c810632ff7c5617d90640f2b177eb
- src/librarian/derived/schema.rs sha256:37f4c401dca38106223a8752ec9e39c3a0990538d10e37627ac624099947f59c
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force confirmed codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-24 in-force confirmed codescout:cb384926-e0ac-4483-bc59-6cb4d7e05c58'
revisit_by: 2027-03-14
status_since: 2026-12-24
---

**Moved from the topic `catalog-sql-hazards` on 2026-12-14.**

Discovered the hard way during entry-graph Stage 2 (2026-07-17). Companion to
`gotchas`'s SQLite / link-graph entries — kept as its own topic so these two
hazards are easy to recall before writing new catalog SQL or a migration.

## Table-Copy Migration Drops Later-Added Columns

A table-copy migration — `CREATE TABLE X_new (...)` / `INSERT INTO X_new SELECT ... FROM X`
/ `DROP TABLE X` / `ALTER TABLE X_new RENAME TO X` — hardcodes its column list at the time
it was WRITTEN. If a LATER-ordered migration adds a column to X, the copy silently drops it,
and X's indexes are only whatever the copy recreates. codescout hit this in the old catalog's
migrations (2026-07-17): a rebuild of `artifact` ran after the block that added `artifact.slug`
and dropped the column with its unique index, leaving `entry_cite` FKs dangling for one open. It
self-healed on the next open, so a twice-opening idempotency test did NOT catch it.

**Rule:** a table-copy migration must carry EVERY column the live schema declares and
recreate EVERY index. When you add a column, grep for table rebuilds of that table before
treating the add as isolated.

**Where it applies now:** nowhere yet. The old catalog's migrations and their schema-invariant
guard test were deleted with its code (E8-5), and no code migrates an old catalog file. The
derived index never copies a table: `init_schema` (`src/librarian/derived/schema.rs`) applies the
schema to a new file, drops and rebuilds a file of an older known version, and refuses any other.
The rule holds for the next schema that migrates in place.

## User Strings in LIKE Patterns Must Be Wildcard-Escaped

Any user/data string interpolated into a SQL `LIKE` pattern must escape `%`, `_`, and the
escape char, with an explicit `ESCAPE` clause — else `%`/`_` in the input act as wildcards
(e.g. a lookup of `foo_bar.md` also matching `fooXbar.md`).

**Rust side — settled, use the helper.** Call `crate::librarian::util::escape_like_pattern`
and pair it with an `ESCAPE` clause; never re-inline the triple-replace. The helper carries
5 unit tests plus a DRY gate, `like_escape_idiom_is_not_inlined_outside_helper`, that fails
if the Rust idiom appears anywhere but the helper itself. Live callers:
`src/librarian/filter.rs` (`compile_leaf`, 4 call sites) and `src/librarian/reindex_progress.rs`
(`read_all`). The extraction and its gate **shipped**, and the bug file that asked for them is
closed — `docs/issues/archive/2026-07-17-like-escape-idiom-duplicated-no-shared-helper.md`.

**Escaping does not cure case folding.** SQLite `LIKE` is ASCII-case-insensitive, so a `LIKE`
prefix match on paths also matches another-cased root: `.worktrees/feat_1` matched the rows of
`.worktrees/FEAT_1`, and `abandon` deleted them with their cascade. For an "at or under this root"
query on paths, compare bytes: `col = ?root OR substr(col, 1, length(?prefix)) = ?prefix`, with the
root without a trailing `/` and the prefix as the root plus one `/`; `substr` and `length` count
characters, so the comparison holds for a non-ASCII root. `LIKE` plus the escape helper is right
only when case-insensitivity is genuinely wanted. The helpers that built both forms for a column (`path_at_or_under_sql`, `descendant_path_like`)
were deleted in E8 with the code that used them, and no helper replaces them. The `abs_path` leaf of `filter.rs` is a `LIKE`, so it folds
ASCII case.

## `length()` on TEXT counts CHARACTERS, not bytes

`length(params)` is a character count; `length(CAST(params AS BLOB))` is the byte count.
Measured 2026-08-31 on one augmentation row: **25,455 characters / 25,521 bytes** — a 66-byte
gap from multi-byte punctuation, which is exactly the size of discrepancy someone will read
as evidence of a truncating write. Six wrong "N bytes" claims in one session came from this,
one of which reached a committed tracker before it was caught. Say which unit you measured,
or report both.

## Auditing `usage.db` — two traps that return a number rather than an error

Both measured 2026-08-31 while trying to prove a cross-machine task had not written to the
wrong host.

- **`called_at` is UTC.** A window built from local wall-clock time silently selects the
  wrong hours. On a UTC+2 host that is a two-hour shift — enough to make a task's own calls
  look absent and another task's look like yours.
- **A query containing a host's IP SELF-MATCHES.** Searching the call log for
  `'%192.168.1.162%'` to find `ssh` calls also matches the audit query you just ran, because
  that query is itself logged with the IP in its arguments. The count is therefore always at
  least one, and the extra row looks exactly like a real call.

And the boundary that makes both worse: **`usage.db` records MCP calls and `codescout call`
door calls** (the latter under a `call:<tool>` name, `src/usage/door.rs`). Work done
through native `Bash` is invisible to it, so a task that ran entirely on shell tools audits
as *zero activity* — indistinguishable from a task that did nothing. When a brief names
`usage.db` as the audit path for host-safety, substitute target-side forensics instead:
`git log` and `git reflog` on the remote checkout, and the `Session-Id:` trailers of its commits.

## Reaffirmed

2026-12-24: Knowledge Graph Slice 1 bumped derived.db SCHEMA_VERSION from 5 to 6 (adding edge origin/canonical_rel and anchor table) via init_schema drop-and-rebuild with zero table-copy migrations. All SQL & migration rules hold; anchors re-hashed.

## Relations

**Relates to:** [[2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and]]
