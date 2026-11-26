---
kind: entry
status: fixed
title: 'The trusted formatter byte-checks 13 helpers but runs 3 more it imports: observation_store, operation_observations and observation_contract are not verified'
closed: 2026-11-25
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:d4d7bd93-855c-47ad-ae28-78c029869c34'
- '2026-11-25 open -> fixed codescout:8fe4d13e-d7a1-48d0-a84e-ff46954307f9'
related:
- '2026-11-23-the-packaged-crate-does-not-compile-18-scripts-files-are'
severity: high
status_since: 2026-11-25
unverified: whether a repository change to one of the three can alter what fmt-mine.sh does or reads; only the import chain and the list were read, no planted-file run
---

**Summary:** `trusted_formatter::verify` (`src/tools/trusted_formatter.rs`) trusts the foreground formatter only when each file of `SCRIPTS` is byte-identical to the shipped copy. `SCRIPTS` holds 13 files. `bundled/file-provenance.py`, one of the 13, is run by `bundled/fmt-mine.sh:79`, and imports three modules that are not in the list. A repository can change those and have its code run inside the formatter that the fence treats as trusted.

**Symptom:** none observed; found by review of the `bundled/` move (branch `feat/bundled-folder-20261123`). The same gap exists at `ddf222e55`, before the move.

**Reproduction:** at the base `ddf222e55` (or the same files under `scripts/`):

```
grep -nE '^(from|import) (observation_store|operation_observations|observation_contract)' bundled/file-provenance.py bundled/observation_store.py bundled/operation_observations.py
grep -oE '"[a-z_-]+\.(py|sh)",' src/tools/trusted_formatter.rs | sort -u
```

The first prints `file-provenance.py:106` (`observation_store`), `:107` (`operation_observations`), `observation_store.py:16` and `operation_observations.py:7` (both `observation_contract`). The second prints 13 names; none is `observation_*` or `operation_observations.py`. `git show ddf222e55:src/tools/trusted_formatter.rs | grep -c observation` prints `0`.

**Root cause:** `SCRIPTS` is a hand-kept list, and `file-provenance.py` gained imports (the observation modules) after the list was made. Nothing checks the list against the import closure. The attribution engine has such a check (`the_materialized_set_is_closed_under_its_own_local_imports`, `src/tools/run_command/attribution.rs`); the formatter does not.

**Evidence:** the grep output above.

**Fix:** not started. Add the three files to `SCRIPTS`, and add a test that `SCRIPTS` is closed under its local imports, as the attribution test does. Also note a smaller finding of the same review: `bundled/__pycache__` is written whenever a hook runs `publish-identity.py`, and `verify` refuses any `__pycache__` in a scanned directory, so native formatting is refused in a checkout where a hook ran; `PYTHONDONTWRITEBYTECODE` in `publish-identity.sh` would close it.

**Tests added:** none yet.

**Resume:** plant a changed `observation_store.py` in a scratch checkout and show that `verify` still returns `Ok`; then fix as above.

## Fix provenance

- **SHA:** `5bac5ad3bedfb22fa988e90149e027287d1ff6fe` (`experiments`)
- **patch-id:** `75606a53f1027c9b3cef5458d6a2c4be51366295`

## Closed

Fixed by 5bac5ad3b: SCRIPTS now byte-checks observation_store, operation_observations and observation_contract; test every_local_helper_imported_by_a_shipped_script_is_verified pins the import closure (red before, green after). Not established: the unverified field's question whether a change to one of the three could alter what fmt-mine.sh does or reads.
