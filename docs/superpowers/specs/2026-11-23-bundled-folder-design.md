---
anchors:
- src/tools/trusted_formatter.rs#SCRIPTS sha256:6bb330719eb6100c9558010b48f6cb32c6d57f5fd6d5e6493c54f49f1125d82f
---

# One folder for the files the binary embeds (design)

**Status:** approved by the operator 2026-11-23 (folder name `bundled/`).
**Bugs:** `docs/boxes/quality/bugs/2026-11-23-the-packaged-crate-does-not-compile-18-scripts-files-are.md` (this design fixes it). Out of scope: `docs/boxes/quality/bugs/2026-11-23-codescout-embed-gained-public-api-in-37-commits-since-v0-15.md`.

## Intent

The packaged crate does not compile: the library embeds 18 files of `scripts/` with `include_str!`, and `Cargo.toml` excludes `scripts/` from the package. The operator's direction: put every file the binary embeds in one folder that the package ships, and let the repository run the same files from there, as a user's binary does. One copy, one place.

## Goals

- `cargo package -p codescout` ships every embedded file, and a build of the unpacked crate passes the 29 `couldn't read …/scripts/…` errors.
- The repository's own callers (`scripts/gate.sh`, hooks, tests, `CLAUDE.md` commands) run the files from the new folder. No second copy and no forwarding stub stays in `scripts/`.
- The gate catches the next embedded file that the package would not ship.

## Non-goals

- The `codescout-embed` version bump (its own bug). A packaged build still fails on its 6 errors until that lands.
- Moving any dev-only script of `scripts/`.

## Anti-goals

- A folder that collects files the binary does not embed, or an embed that again points into an excluded path.
- A citation of an old path left in live text: `audit_doc_refs` reds CI on it (`docs/conventions/parsers-over-a-namespace.md`).

## Constraints

- The 16 Python files import only each other (measured: every local import of each file). They move as one set with `fmt-mine.sh` and `fmt_paths.py`.
- `fmt-mine.sh` finds `fmt_paths.py` beside itself (`$SCRIPT_DIR`) but `file-provenance.py` at `$ROOT/scripts/` unless `FMT_MINE_PROVENANCE` is set. In the new folder it finds both beside itself.
- About 150 tracked files cite the old paths in 352 lines (`git grep -cE`, excluding `docs/evals/data`, `.codescout/audit`, archives and research data).
- The checkout is shared, and peer sessions' hooks and gate runs call these paths.

## Approaches

| Approach | Trade-off | Outcome |
|---|---|---|
| `!scripts/<file>` negations in `exclude` | Two lists to keep in step: the embeds and the negations | Rejected by the operator |
| Ship all of `scripts/` | Ships 145 dev scripts with the crate | Rejected |
| Files under `src/` | Python inside the Rust source tree | Rejected |
| **A top-level `bundled/` folder** | Paths change in about 150 files, once | **Chosen** |

Name: `bundled/` names the membership rule ("the binary bundles it"). `runtime` was rejected because the root ledger box is `runtime`. `libexec/` was rejected because Unix reads it as "not run by the user".

## Decided

- **Folder:** `bundled/` at the repository root holds exactly the files that `include_str!` embeds from outside `src/`.
- **Membership rule, a test in both directions:** every file of `bundled/` is embedded, and every embed whose target is outside `src/` (and is not one of the shipped `docs/` exceptions) is under `bundled/`.
- **Gate:** `include_str_literals` (`tests/packaged_includes.rs`) reads the `concat!(env!("CARGO_MANIFEST_DIR"), "/…")` form, with a discrimination case: an excluded `concat!` target makes the gate red.
- **`fmt-mine.sh`:** finds `file-provenance.py` beside itself.
- **Repointing:** `scripts/repoint_files.py`, dry run first; no stubs.
- **Landing:** a worktree, targeted tests per commit, the gate once at integration, a fast-forward merge, and a notice to peer sessions.

## Left to the builder

- Commit boundaries and order.
- Whether `FMT_MINE_PROVENANCE` stays as an override or goes, after reading its callers in `src/tools/trusted_formatter.rs`.
- The exact form of the membership test (a Rust test beside `tests/packaged_includes.rs` is the default).
