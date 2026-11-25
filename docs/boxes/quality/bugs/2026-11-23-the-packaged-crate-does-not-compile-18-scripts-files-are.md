---
kind: entry
status: fixed
title: 'The packaged crate does not compile: 18 scripts/ files are include_str!d through concat!, which the packaged-includes gate cannot read'
closed: 2026-11-24
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:d4d7bd93-855c-47ad-ae28-78c029869c34'
- '2026-11-24 open -> fixed codescout:d4d7bd93-855c-47ad-ae28-78c029869c34'
related:
- docs/issues/archive/2026-08-28-no-gate-catches-include-str-paths-excluded-from-the-package.md
severity: high
status_since: 2026-11-24
---

**Summary:** `cargo package -p codescout` ships no file under `scripts/`, but the library embeds 18 of them with `include_str!`. A build from the packaged crate fails, so `cargo publish` (which verifies) cannot succeed, and a crates.io user cannot get any codescout newer than v0.15.0 (2026-06-16). The gate that exists for this class, `tests/packaged_includes.rs`, passes.

**Symptom:** `cargo check --no-default-features` in the unpacked crate exits 101 with 29 lines like:

```
error: couldn't read `.../codescout-0.15.0/bundled/attribute-red.py`: No such file or directory (os error 2)
```

**Reproduction:** at HEAD `9c4c68f08412a9b51adfaee6b21a5939176a4dbf`:

```bash
export CARGO_TARGET_DIR=$(mktemp -d)
cargo package --no-verify --allow-dirty -p codescout
mkdir -p "$CARGO_TARGET_DIR/u" && tar -xzf "$CARGO_TARGET_DIR"/package/codescout-*.crate -C "$CARGO_TARGET_DIR/u"
cd "$CARGO_TARGET_DIR"/u/codescout-* && cargo check --no-default-features
```

`cargo package --list --allow-dirty -p codescout | grep -c '^scripts/'` prints `0` (1073 files listed).

**Root cause:** two parts.
- `Cargo.toml:34` excludes `scripts/`. Since `de546287f` (2026-09-08) the library embeds `scripts/*` through `include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/…"))`: 16 files in `EMBEDDED_SCRIPTS` (`src/tools/run_command/attribution.rs:122`) and 2 in `src/tools/trusted_formatter.rs:16,20` (`fmt-mine.sh`, `fmt_paths.py`). 18 distinct files; 29 errors because some files are embedded twice.
- `include_str_literals` (`tests/packaged_includes.rs:81`) reads only a literal as the first argument. Its doc comment states the blind spot: "an argument built with `concat!` or a `const` is invisible here". The `concat!` form is the only form these 18 sites use, so `escaping_sites` never sees them and `every_escaping_include_str_survives_cargo_package` passes over a population that lacks them. `the_scan_actually_finds_the_known_escaping_sites` only asserts that the population is not empty and holds one `docs/` target, so it cannot notice the missing `scripts/` sites.

Measured by reading both functions and by the reproduction above.

**Evidence:** the 18 files, from `grep -rhoE '"/scripts/[A-Za-z0-9_.-]+"' src crates --include=*.rs | sort -u`: attribute-red.py, claude_history.py, codex_history.py, file-provenance.py, fmt-mine.sh, fmt_paths.py, history_cache.py, inspect-observations.py, native_provenance.py, native_provenance_fence.py, native_provenance_history.py, native_provenance_policy.py, observation_contract.py, observation_store.py, operation_observations.py, provenance_records.py, session_context.py, write_targets.py.

The same build shows a second, separate cause (`codescout_embed::ceiling` and 5 more items missing from the published `codescout-embed` 0.2.0); that is its own entry.

**Fix:** not started. Two parts, and the second is a choice for the operator:
1. Gate: teach `include_str_literals` the `concat!(env!("CARGO_MANIFEST_DIR"), "/…")` form (resolve against the package root), or replace the scan with the build of the unpacked crate.
2. Product: ship the 18 files, either with `!scripts/<file>` negations in `exclude` (the pattern `Cargo.toml:34` already uses for `docs/`) or by moving the embedded files under a directory the package keeps.

**Tests added:** none yet. The gate fix needs a discrimination case: a `concat!` site whose target is excluded must make the gate red.

**Resume:** get the operator's choice for Fix part 2, then fix the gate and the exclude list together, so the gate is never committed red on the shared checkout.

## Fix provenance

- **SHA:** `361ca1c55d01daf320cc33b7e5dbda159820e308` (`experiments`)
- **patch-id:** `ce9a25c9259f905829b556a63bb7bfa25a763045`

## Closed

Fixed by 361ca1c55: the 18 helper scripts moved to bundled/, which the package includes. Gate tests in tests/packaged_includes.rs: include_str_literals (concat! form, Unreadable marker) and every_bundled_file_is_embedded_and_every_escaping_script_embed_is_bundled. Measured: the unpacked crate has 0 "couldn't read" errors; the 6 codescout_embed errors belong to the separate unbumped-crate bug.
