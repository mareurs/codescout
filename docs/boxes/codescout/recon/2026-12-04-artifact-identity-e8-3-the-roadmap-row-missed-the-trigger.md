---
kind: entry
status: done
title: 'artifact-identity E8-3: the roadmap row missed the trigger installs, the reindex key and the committed shards'
closed: 2026-12-24
created: 2026-12-04
entry_kind: friction
log:
- '2026-12-04 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The roadmap row for E8-3 lists `catalog/audit/`, `tools/audit_log.rs`, the action, doctor's audit block and one test. The code also has: three `audit::install` and `install_session` calls in `Catalog::open*` (`catalog/mod.rs:793-832`); an `AUDITED_TABLES` trigger-count check in `migrate_v6.rs:874`; an `audit_export` key and a shard-export block in `reindex.rs:245-275`; `stamp_audit_verb` and `set_audit_verb` (4 call sites); 8 `audit_log`-only params in the `librarian` schema; 2 `cap_probe` rows; The size is 5,633 lines, not 4,600. "Can run before E8-2" no longer applies, because E8-2 is merged.

**What I did:** Wrote the E8-3 plan from the live code in four tasks, with a guard test that no live code names the trail after T1.

**Worth keeping:** A roadmap row names the files of a deletion, not its writers. Grep the writer (here, the trigger install) before sizing the slice.

## Closed

Learned: the rule or the fact is written where the evidence points. Skill: search the whole tree for the removed name before sizing.

Evidence: ~/work/claude/claude-plugins/codescout-companion/skills/reconnaissance/references/seam-classes.md:17
