---
kind: entry
status: fixed-verified
title: 'box migrate: with no mapping it makes a box of one per collection and says nothing about grouping'
closed: 2026-11-27
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-11-27 inbox -> fixed-verified codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-27
tool: codescout box migrate
---

On claude-plugins the dry run printed 'mapping: none (every collection becomes a box of one)' and then 8 boxes of one collection (runtime, runtime-residuals, recon and the rest). The operator wanted runtime holding runtime, residuals and recon, and saw it only after --apply and the commit, when migrate could no longer regroup (see the other entry). A dry run with several collections and no mapping could say that --mapping groups them and show the file format.

## Closed

Fixed by the commit after df56b7c81 (feat(migrate): a dry run with several collections and no mapping says that --mapping groups them). The mapping line of a dry run with two collections or more and no mapping now ends with "--mapping <file> groups them: {boxes: {<box>: [<collection>, ...]}}"; an applied run, one collection, and a given mapping print the old line. Test: a_dry_run_without_a_mapping_says_that_mapping_groups_the_collections (red before, green now); cli::boxes:: and lifecycle::relayout 983 passed. The second half of the entry, that migrate cannot regroup after the default run, is another entry and stays open.
