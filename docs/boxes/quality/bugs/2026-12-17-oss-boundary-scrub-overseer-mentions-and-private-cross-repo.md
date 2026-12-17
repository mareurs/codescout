---
kind: entry
status: open
title: 'OSS boundary: scrub overseer mentions and private cross-repo citations from codescout'
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:anonymous'
severity: med
status_since: 2026-12-17
anchors:
- src/cli/boxes/timeline.rs sha256:46e8269e31906d56ff5e0a28676e2279cff54b2c7111669b3e5461965f1df8ab
- src/map/mod.rs sha256:4aa09819f6d56efec4625b8bff86221caab320a2c38882bd636cd74c46c2aae5
- docs/boxes/context-engineering/readme.md sha256:0c9b77c8e70550a94fb70d1a624549f54b3d6d587dd1b1690b0b5f12cd3d1f7b
- docs/boxes/system/readme.md sha256:a008562347d7c0359b16f5442c59a782a3d5fd5d6b91ce781e2de319e61466da
---

## Summary

`codescout` is an MIT open-source repository and must remain completely agnostic of private sibling consumer repositories in the local maintainer umbrella (`overseer`). Today, `codescout` at `fc3a2abe2` contains cross-repo citations `[[overseer/...]]` in two box readmes (which break or warn in `codescout box check` outside the local umbrella), mentions in two Rust source/test files, one memory file, and ~104 documentation/box files (plus 3 untracked `2026-12-17` friction notes filed from sibling sessions via `--project ../codescout frictions note` and ~28 files in `claude-plugins`).

## Symptom

1. Cross-repo citations to a private repository in live OSS box readmes:
   - `docs/boxes/context-engineering/readme.md:9`: `([[overseer/2026-12-12-a-learning-sphere-one-self-managed-box-that-captures-live]])`
   - `docs/boxes/system/readme.md:9`: `([[overseer/2026-12-12-a-system-box-the-memory-of-the-overseer-itself-how-it-works]])`
2. Source comments and test fixtures naming the private consumer:
   - `src/cli/boxes/timeline.rs:43` and `src/cli/boxes/timeline.rs:1865-1869`
   - `src/map/mod.rs:530-555`
3. Memory and documentation corpus mentions across `.codescout/memories/project-overview.md`, `docs/boxes/` (31 live entries across ADRs, `codescout/recon`, `knowledge/horizon`, `quality/frictions`, `quality/probes`, `runtime/*`), `docs/superpowers/`, `docs/sdd/`, `docs/reviews/`, and `scripts/audit-doc-refs-baseline.txt`.

## Reproduction

At `HEAD` (`fc3a2abe2d3422ea87129345c75c18c26260ebb1` on `experiments`):

```sh
git rev-parse HEAD
rg -l -i '\b(overseer|broca)\b' src/ .codescout/memories/ docs/ scripts/
LIBRARIAN_WORKSPACE=/nonexistent codescout box context-engineering check
LIBRARIAN_WORKSPACE=/nonexistent codescout box system check
```

## Root cause

1. **No ingestion guard against private umbrella sibling names:** `docs/boxes/quality/frictions/scripts/note.py` rejects foreign absolute paths (`FOREIGN_PATH`), so sessions running in a private sibling repository file directly into `codescout` via `codescout box --project ../codescout frictions note ...` while naming private box keys in prose, and `box-flush-stop` commits them.
2. **Cross-repo provenance notes written directly as `[[repo/key]]` citations:** `docs/boxes/context-engineering/readme.md:9` and `docs/boxes/system/readme.md:9` cite entries in the private sibling repository instead of stating the design self-containedly.
3. **Contract comments and fixtures written while bootstrapping the first external `--json` consumer:** `src/cli/boxes/timeline.rs:43,1865` and `src/map/mod.rs:530-555` named the first local consumer directly instead of generic external consumer / fixture names, and no pre-commit or CI leak-guard checks for private sibling identifiers.

## Evidence

- `src/cli/boxes/timeline.rs:42-44`:
  `/// The schema_version of the JSON of decisions (with and without --at) and timeline. A program outside this repository parses them (the overseer, src/sources/history.ts).`
- `src/map/mod.rs:539-540`:
  `n("overseer/design", 43), n("overseer/residuals", 29),`
- `docs/boxes/context-engineering/readme.md:9`:
  `The model is the box of the same name in the overseer repository ([[overseer/2026-12-12-a-learning-sphere-one-self-managed-box-that-captures-live]]).`
- `docs/boxes/system/readme.md:9`:
  `The model is the box of the same name in the overseer repository ([[overseer/2026-12-12-a-system-box-the-memory-of-the-overseer-itself-how-it-works]]).`

## Fix

1. **Stop re-contamination first:**
   - Extend `docs/boxes/quality/frictions/scripts/note.py` (and pre-commit/CI leak-guard rules) to reject private sibling repository identifiers alongside `FOREIGN_PATH`, and update the sibling repository's filing workflow to redact/generalize cross-repo friction notes.
   - Ship a product-neutral built-in `rulings` template in `codescout` targeting `knowledge/mining/rulings` (with zero private supervisor prose in its readme, entry body or commit message).
2. **Clean Rust code & fixtures (zero behavior loss):**
   - Generalize comments in `src/cli/boxes/timeline.rs:42-47,1865-1869` to refer to external consumers of the versioned `--json` contract.
   - Replace `"overseer/design"` and `"overseer/residuals"` in `src/map/mod.rs:530-555` with generic collection names (`"product/design"`, `"runtime/residuals"`).
3. **Make box readmes, ADRs, memories, and tracked docs self-contained:**
   - Remove the `[[overseer/...]]` citations from `docs/boxes/context-engineering/readme.md:9` and `docs/boxes/system/readme.md:9`.
   - Rewrite `.codescout/memories/project-overview.md`, the boundary ADRs in `docs/boxes/knowledge/adr/`, `docs/boxes/codescout/recon/`, `docs/boxes/knowledge/horizon/`, `docs/boxes/quality/*`, `docs/boxes/runtime/*`, and historical `docs/{superpowers,sdd,reviews}/` — **including renaming and generalizing this bug entry file itself when closing it with `## Fix provenance`** (closed entries stay tracked under `docs/boxes/quality/bugs/` at `HEAD`), and coordinating with the companion `claude-plugins` sweep (`session-bridge` default operator sender label and `box-layout` eval fixtures).
4. **Add automated regression gates & OSS-only history-rewrite rules:**
   - Enforce a pre-commit / CI check rejecting private sibling identifiers across both tracked file contents and `git ls-files` paths, and running `LIBRARIAN_WORKSPACE="" codescout box check`.
   - Register the private-identifier replacement rules in an OSS-only `replace-oss.txt` + `--filename-callback` overlay (applied only to `claude-plugins` and `codescout`, not to the private repository itself) for the scheduled post-`2026-12-27` history rewrite.

## Tests added

None yet (filing only, per operator instruction to track now and execute as a dedicated cleanup task).

## Resume

Operator rulings settled on 2026-12-17: (1) mined rulings move to `knowledge/mining/rulings` with product-neutral prose, and `note.py` gains a configurable private-token guard; (2) the companion OSS repository `claude-plugins` (`session-bridge`, `codescout-companion`, `codescout-display`) is under the same zero-knowledge OSS boundary; (3) scrub tracked files and file paths at `HEAD` (including renaming and generalizing this tracking entry when closing it), add pre-commit and CI leak-guards (`LIBRARIAN_WORKSPACE="" codescout box check` plus private-token scan over contents and `git ls-files`), and include OSS-only private-identifier replacement + `--filename-callback` rules (`replace-oss.txt`, applied only to `claude-plugins` and `codescout`) when the scheduled git history rewrite runs after `2026-12-27`. Execute the `HEAD` scrub in a linked worktree after the re-contamination doors close, and run `./scripts/gate.sh`.
