---
kind: entry
status: fixed
title: 'OSS boundary: scrub private consumer mentions and private cross-repo citations from codescout'
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:anonymous'
- '2026-12-17 open -> fixed codescout:anonymous'
severity: med
status_since: 2026-12-17
---

## Summary

`codescout` is an MIT open-source repository and must remain completely agnostic of private sibling consumer repositories in any local umbrella. At `fc3a2abe2`, `codescout` contained cross-repo citations to a private sibling repository in two box readmes (which break or warn in `codescout box check` outside a local umbrella), mentions in two Rust source/test files, one memory file, and ~104 documentation/box files.

## Symptom

1. Cross-repo citations to a private repository in live OSS box readmes:
   - `docs/boxes/context-engineering/readme.md:9`
   - `docs/boxes/system/readme.md:9`
2. Source comments and test fixtures naming a private consumer:
   - `src/cli/boxes/timeline.rs`
   - `src/map/mod.rs`
3. Memory and documentation corpus mentions across `.codescout/memories/project-overview.md`, `docs/boxes/` (live entries across ADRs, `codescout/recon`, `knowledge/horizon`, `quality/frictions`, `quality/probes`, `runtime/*`), `docs/superpowers/`, `docs/sdd/`, `docs/reviews/`, and `scripts/audit-doc-refs-baseline.txt`.

## Root cause

1. **No ingestion guard against private umbrella sibling names:** `docs/boxes/quality/frictions/scripts/note.py` previously rejected only foreign absolute paths (`FOREIGN_PATH`), allowing cross-repo `--project` friction notes to name private sibling repositories in prose.
2. **Cross-repo provenance notes written directly as `[[repo/key]]` citations:** `docs/boxes/context-engineering/readme.md:9` and `docs/boxes/system/readme.md:9` cited entries in a private sibling repository instead of stating the design self-containedly.
3. **Contract comments and fixtures written while bootstrapping the first external `--json` consumer:** `src/cli/boxes/timeline.rs` and `src/map/mod.rs` named a specific local consumer instead of generic external consumer / fixture names, and no pre-commit or CI leak-guard checked for configured private sibling identifiers.

## Fix

1. **Closed re-contamination doors:**
   - `docs/boxes/quality/frictions/scripts/note.py` rejects configured private tokens (`.codescout/private-tokens.txt` / `CODESCOUT_PRIVATE_TOKENS`) alongside `FOREIGN_PATH`.
   - Shipped a product-neutral built-in `rulings` template targeting `knowledge/mining/rulings`.
2. **Cleaned Rust code & fixtures (zero behavior loss):**
   - Generalized comments in `src/cli/boxes/timeline.rs` to refer to external consumers of the versioned `--json` contract.
   - Replaced private collection names in `src/map/mod.rs` test fixtures with generic names (`"product/design"`, `"product/residuals"`).
3. **Made box readmes, ADRs, memories, and tracked docs self-contained:**
   - Removed private cross-repo citations from `docs/boxes/context-engineering/readme.md` and `docs/boxes/system/readme.md`.
   - Generalized `.codescout/memories/project-overview.md`, tracked `docs/boxes/` entries (renaming paths containing private tokens and updating internal citations), `docs/{superpowers,sdd,reviews}/`, `scripts/audit-doc-refs-baseline.txt`, and this bug entry itself.
4. **Added automated regression gates:**
   - Added `scripts/pre-commit-private-tokens.py` (wired into `scripts/pre-commit-run.sh` and `.github/workflows/ci.yml`) to reject configured private tokens across tracked/staged file contents and file paths without hardcoding private tokens in the public repository, plus `LIBRARIAN_WORKSPACE="" codescout box check` verification.

## Fix provenance

- **Scrub & leak-guard:** `fix/oss-scrub` worktree off `bdc7f0414` (2026-12-17):
  - Generalized `src/map/mod.rs`, `docs/boxes/{context-engineering,system}/readme.md`, `.codescout/memories/project-overview.md`, and all tracked docs/box entries/paths.
  - Added `scripts/pre-commit-private-tokens.py`, `tests/test_pre_commit_private_tokens.py`, pre-commit dispatch hook in `scripts/pre-commit-run.sh`, CI step in `.github/workflows/ci.yml`, and `.gitignore` twin rules for `.codescout/private-tokens.txt`.
- **Verification:** zero tracked content or path matches for configured private tokens; Python leak-guard unit tests and Rust `hook_config` / `map` tests pass.
