---
kind: entry
status: done
title: cutover export on the codescout checkout trips two commit guards, and apply needs the export committed
closed: 2026-11-28
created: 2026-11-28
entry_kind: friction
log:
- '2026-11-28 open created codescout:9d8e9cfc-218b-433f-bfe5-3d547c06d7c4'
- '2026-11-28 open -> done codescout:6aa2c505-2727-46c8-998d-a017492c13b2'
status_since: 2026-11-28
---

**What happened:** On 2026-11-28 in a worktree of this repository (`codescout-migration-test`), `cutover export` edited 894 files (4,656 citations, 4 renames), and the commit of the `docs/` part was refused twice by the repository's own guards: (1) the Index of `docs/trackers/issue-clusters.md` lost the backticks of its slug cells (they became wikilinks), so the guard "classes declare a `**Slug:**` but have no parseable Index row" fired for 24 classes; (2) three renamed bug files under `docs/issues/archive/` (and one plan) count as new class members, and the guard demands a `## Class fit` section of at least 40 characters in each.

**Why it matters:** `trackers apply` refuses until the export is committed (the cutover step of skill `migrating-trackers`), so a tracker move in this repository waits for a decision on the export. Moving the `pika` trackers (`codescout-usage-frictions.md`, `codescout-usage-hookify.md`) is blocked at this step.

**What I did:** Restored the 9 issue-clusters files, then stopped before restoring the renames, because the citations of the export already point to the new names. Nothing was committed or pushed.

**Wanted:** The export leaves a backticked slug cell as it is (or the guard reads a wikilink), and a rename caused by the export does not count as a new class member.

## Closed

Fixed in 869f332ca (patch-id 21a8f618c033f5dadcdcc5c9375b551402581452): the guards read `| [[ic-N-slug:IC-N]] |` as an Index row and read `_` as `-` in a bug file stem, so a renamed file is the same member. Checked 2026-11-28: `tests/pre-commit-ledger-growth.sh` passes 40/40, `cargo test --test issue_clusters` passes 41/41, and `docs/trackers/issue-clusters.md` at HEAD keeps the backticks of its slug cells (only the class-id cell is a link). Not verified: the one plan that the entry says counted as a new class member.
