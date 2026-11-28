---
kind: bug
status: open
title: 'BUG: Windows migration tooling (`cutover`, `trackers apply`, `box add`) hits six defects when moving flat trackers and the old catalog into boxes'
owners:
- marius
tags:
- cluster/unclassified
opened: 2026-11-28
severity: medium
unverified: field report from one real migration of a private repository on one Windows machine; nothing was reproduced in a scratch repository and the tool source was not read. Root causes are hypotheses unless a section says otherwise.
---

## Summary

Moving a repository's flat tracker files and its old catalog rows into boxes on Windows (codescout 0.15.0, Git for Windows, `core.autocrlf=true`, old catalog about 1.2 GB under `%LOCALAPPDATA%\librarian\catalog.db`) hit six defects. Each is a separate section below. Related frictions already on file: stopping every server for `trackers apply`, and the `wal_checkpoint(TRUNCATE)` step it requires.

## 1. `cutover export` refuses every file whose working copy is CRLF, although git reports it clean

With `core.autocrlf=true`, working copies are CRLF while HEAD blobs are LF. `cutover export` refuses each such file with "changed since HEAD: commit or revert it, then run again", though `git status --porcelain -- <path>` is empty.

- First run: 103 files written, 5 renamed, 132 refused, exit 1. The export is partial and the tree is left half changed.
- Evidence: all 132 refused files were CRLF (`git ls-files --eol` read `i/lf w/crlf`; 115 all-CRLF, 17 mixed). After converting them to LF a re-run refused only 4 files whose names contain spaces and which the conversion script had skipped; after those, exit 0 with 0 refused.
- Hypothesis: a byte comparison of the working file with the HEAD blob, without line-ending normalisation. Related, fixed elsewhere for other call sites: the `.gitignore` warnings in `src/cli/boxes/files.rs`.
- Fix idea: compare through git's own clean filter, or through `git status`, so a CRLF checkout counts as unchanged.
- Workaround: convert each refused working copy to LF, only where the result is byte-identical to the HEAD blob; quote paths with spaces. `git status` showed the converted files as modified (empty `git diff`) until the export was committed.

## 2. `trackers apply` reports "no rows for this repository" and has no `--old-root`

The old catalog holds the repository's rows under `//?/C:/Users/<user>/work/<repo>/...`, while the git root is read as `C:/Users/<user>/work/<repo>`. `cutover plan` and `cutover export` accept `--old-root` for this; `trackers apply` lists only `--project`, `--no-old-catalog` and `--json`.

- Symptom: `trackers apply` refuses with "The old catalog on this machine has no rows for this repository ... run this again with --no-old-catalog", although it has. Without `--old-root`, `cutover plan` fails with "no old row lies under the git root (<n> rows lie under other roots ...)"; with the `//?/C:/`, `\\?\C:\` and plain `C:/` spellings it reads 14 classes of facts.
- Fix idea: give `trackers apply` the same `--old-root`, or reuse the roots `cutover` resolved. The refusal text should also say that the rows may sit under another spelling of the root.
- Workaround: `cutover export` and `cutover build` with `--old-root`, commit the export, confirm with `cutover plan` that nothing is left to move, then `trackers apply --no-old-catalog`. That bypasses a guard, so it needs the repository owner's word.

## 3. After a flat ledger is migrated, `cutover export` cannot place its old params rows

`trackers apply` deletes the flat ledger. The old catalog's `params_entry` rows for it are keyed by the old document path, so a later `cutover export` classes them "document not in HEAD" and writes nothing.

- Evidence: the plan for one ledger read `params_entry`: 31 moved, 54 already exported before the migration commit, and 0 moved, 37 already exported, 48 unrecoverable ("document not in HEAD: 48") after it. A second `cutover export` exited 0 and wrote 0 files. The row text is not lost: 17 rows are inside the live entries and 31 are verbatim in the ledger's history file.
- Fix idea: let a `trackers apply` mapping name the params rows it carries, or let `cutover export` match a migrated ledger's rows to its entries by token.
- Workaround: export a ledger's params rows before running `trackers apply` on it, while its sections are still in the live file.

## 4. `box add` does not commit the entry it files on Windows

In a collection whose readme says `commit: new-entries`, `codescout box <box>/<collection> add` files the entry, reports `done: true`, and the commit step is refused: `not committed: //?/C:/Users/<user>/work/<repo>/docs/boxes/<...>/<entry>.md is not a clean repo-relative path`. The path carries the `//?/C:/` prefix of the git root, so the repo-relative strip did not apply. Seen on every add on this machine, so this is not a one-off. Fix idea: strip the root in the same spelling it prints it. Workaround: commit the entry by exact name.

## 5. `cutover` reports 22 files in 11 pairs as a key collision and suggests poor renames

Eleven document keys were each held by two files (a key is the lowercase file stem; a `readme.md` takes its folder's name). `cutover plan`, class `rename`: 5 already in HEAD, 22 unrecoverable with reason `key collision`. The suggestion field is `None` for three files, and the suggested new name sits under `.codescout/` for four, although the cutover's own report calls those files read by name by other tools.

- Fix idea: suggest a name for every file of a pair; never suggest renaming a file under `.codescout/`; say in the plan which file of a pair is the better one to rename.
- Workaround: exclude a subtree or one file under `exclude` in `.codescout/key-space.toml` (an excluded document has no key). That cleared 8 of the 11 pairs here. None of the excluded files was cited as `[[key]]`.
- Unverified: whether anything reads the `.codescout/` files by path was not tested, so a suggested rename may or may not break a lookup.

## 6. The remedy for a catalog `-wal` file fails on this catalog's schema

`cutover` and `trackers apply` tell the user to stop every codescout process and run `sqlite3 <catalog> 'PRAGMA wal_checkpoint(TRUNCATE)'`. This machine has no `sqlite3` binary, and Python's bundled SQLite 3.45.1 cannot open the catalog: `sqlite3.DatabaseError: malformed database schema (audit_artifact_update) - parser stack overflow`.

- Evidence: after the failed open, `catalog.db-wal` and `catalog.db-shm` were gone and the main file's header change counter had moved (1945 to 1947), the result of a checkpoint on close. So the failed open reached the remedy's aim, by accident. Catalog integrity after it was not checked; the first codescout read afterwards (`cutover plan`) succeeded.
- Fix idea: name a command that works, ideally a codescout subcommand that checkpoints the catalog, or checkpoint inside the tools.
- Workaround: back up `catalog.db*` first, stop every codescout process, then open the catalog with an SQLite client that can parse the schema.

## Tests added

None; all six are open.

## Resume

Reproduce 1, 2 and 4 in a scratch repository on Windows with `core.autocrlf=true` (they need no private data), then decide the fix order. 2 and 4 look like one cause: the git root spelled `//?/C:/...` at call sites that expect `C:/...`.
