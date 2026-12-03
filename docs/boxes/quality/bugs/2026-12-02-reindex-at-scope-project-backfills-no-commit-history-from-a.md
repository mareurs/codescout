---
kind: entry
status: superseded
title: reindex at scope=project backfills no commit history from a sub-project that is not a git root, so get freshness loses its commit distance
anchors:
- src/librarian/tools/reindex.rs#backfill_commits sha256:272e21647b38f03f246ee4560cc1d290eb33d65c1c82f5e5cfce170f37fea5fe
closed: 2026-12-03
created: 2026-12-02
entry_kind: bug
log:
- '2026-12-02 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-02 open -> landed codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-03 landed -> superseded codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
severity: low
status_since: 2026-12-03
---

## Summary

`backfill_commits` opens its target with `git2::Repository::open(path)`, which does not search parent directories. At `scope="project"` the target is `cp.abs_path`, the sub-project directory. When that directory is not itself a git root, the open fails, a `tracing::debug!` line says "not a git repo", and the function returns `Ok(())`: no commit row is written and the reindex answer carries no error.

## Symptom (Effect)

The old catalog `commits` table stays empty for that repository. `get` reads it by `current_project.git_root` (`get.rs`: `head_commit`, `topo_distance`), so `freshness` has no commit distance and judges a document without the horizon. Nothing tells the agent. The manual said reindex "fills its commit history" until 276319762 narrowed it.

## Reproduction

Read from the code on `HEAD` (reindex.rs, `Scope::Project => vec![cp.abs_path.clone()]`); a test that fails on `HEAD` is the first step of the fix.

## Fix options

1. Resolve the repository with `Repository::discover(path)` and key the rows by its working-directory root, the key `get` reads (`current_project.git_root`). Smallest; keeps the old-catalog table until E8-5.
2. Leave it: the table and its one reader die with the old catalog (E8-5). Costs a freshness figure for sub-projects until then.

## Fix provenance

- **SHA:** `0ce931401b7c22e6f5f61f1279a4ae5da91b2dcc` (`experiments`)
- **patch-id:** `37c120ff1eb0897eb34f6a856425cafc40466885`

## Closed

Superseded by E8-2 T5 (K4), commit 68147066f on branch e8-2-readers: `reindex` no longer backfills the `commits` table at any scope (`backfill_commits` is deleted), and nothing reads that table any more (`get` dropped the commit distance in E8-2 T2; `state_at` never read it). The sub-project case this bug describes has no backfill left to miss.
