---
kind: entry
status: done
title: 'e7b-2: the params refusal list misses doc(update) with patch.params'
closed: 2026-12-24
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the E7b design (`docs/superpowers/specs/2026-11-25-typed-state-file-homes-design.md`, E7b-2 step 3) lists three params writers to refuse: `append_entry` with params, `update_entry`, and `doc(augment)` setting `params` or `entry_collection`. The code holds a fourth: `doc(action="update", patch={params: ...})` (`src/librarian/tools/update.rs`: `UpdatePatch.params` at :45, `merge_params` at :706 on the old arm, `catalog_only_fields` at :806 and the derived arm at :877 and :931). Left unrefused, it keeps writing params to the old row after step 3.

**What I did:** the E7b-2 plan names `doc(update)` as the fourth refusal, with the same text as the other three. The spec step 3 gets the same fix in the plan commit.

**Worth keeping:** a list of writers in a spec is a claim; grep the field name (`params`) over the write tools before the plan fixes the list.

## Closed

The work it describes has ended. Params refusal list of a landed plan. (src/librarian/catalog/ no longer exists (e6b8d3df1))
