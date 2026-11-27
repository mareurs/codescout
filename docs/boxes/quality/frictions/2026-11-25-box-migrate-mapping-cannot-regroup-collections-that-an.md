---
kind: entry
status: fixed-verified
title: box migrate --mapping cannot regroup collections that an earlier migrate already moved to docs/boxes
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

Tried on a clone of claude-plugins after the default migrate. Mapping {"boxes": {"runtime": ["runtime","residuals","recon"]}} gives 'problem: the mapping puts recon in runtime, and no collection recon exists in docs/trackers or in docs/boxes/runtime' (same for residuals), because recon lives in docs/boxes/recon/recon. The workaround that works: git mv the collection folder into the box and git rm the old box readme; box, box check and the bare name 'codescout box recon' then resolve. A mapping could read collections from docs/boxes too, or the problem text could name this git mv route.

## Closed

Fixed in part by 524e8b233: the problem text now names the box that holds the collection and the git mv that regroups it (with the folders under .codescout/box/scripts and .codescout/box/state), which is the second of the two ways the entry proposed. Test: a_mapping_that_regroups_a_moved_collection_names_where_it_is_and_the_git_mv, mutant killed. Not done: migrate still does not move a collection between boxes, so the first way (a mapping that reads collections from docs/boxes too) is open; I did not check that the git mv route also fixes the keys of the collection readme, which the entry says it did on claude-plugins. The dry run now says that --mapping groups collections before the first apply (e44645222), which prevents most of these cases.
