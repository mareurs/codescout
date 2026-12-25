---
kind: entry
status: done
title: 'Miss: D2 cannot see the intent a TAXONOMY row records, and `done` has no place in the archive vocabulary'
closed: 2026-12-25
created: 2026-10-30
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-32 — Miss: D2 cannot see the intent a TAXONOMY row records, and `done` has no place in the archive vocabulary

**Valid:** dated 2026-10-30

**Observed:** the 2026-10-30 sweep. D2 fired on five live trackers. Three had `status: archived` and two had `status: done`. The owner approved two moves, rejected one, and answered "no" to treating `done` as terminal.

- **`resume-tool-surface-budget`** (`status: archived`) was rejected as "kept on purpose". Its `docs/TAXONOMY.md` row says it is "Kept as the only documentation of the live `TOOL_SURFACE_CHAR_BUDGET` gate". The intent sits in a registry row, not in the file, and D2 reads only the file.
- **`resume-embedding-transport-stages-1-3`** and **`resume-tool-surface-structural-mechanisms`** were moved. `docs/trackers/archive/resume-queue-index.md` describes all three as "Excluded on purpose — three closed records", so a closed record that stays live is a known, named state here.
- **`done`** appears in no archive rule. `archive-cadence-policy-2026-11-24` § 1 and § 2 do not define it, and the skill's D2 names only `archived` and `superseded`. The owner decided that `done` stays a live-directory state.

**Verdict:** a `miss`, in two parts.

1. D2's input does not include the intent that the corpus records elsewhere: a registry row (`docs/TAXONOMY.md`), an index note (`resume-queue-index.md`). **Proposal:** D2 reads the TAXONOMY row for each finding and shows the row's own words in the evidence pair. A row that says "kept" or "only documentation" turns the finding into a question, like D3.
2. The vocabulary has a gap: `done` is neither live nor archived. **Proposal:** the archive policy states what `done` means. This sweep's answer: `done` stays live.

**D1:** no index exists to diff, as [[codescout-hygiene:HY-5]] recorded in 2026-08. `docs/TAXONOMY.md` maps prefixes to files and is not a tracker index. 53 of 90 live top-level trackers do not appear in it, and that is a fact about a registry, not a drift. D1 stays at zero findings until an index exists.

**A finding is not automatically a fix.** The two `done` trackers are cited from code and live issues. Archiving them would have needed the full procedure for no gain.

## Closed

still true; it lives on as the friction claude-plugins:2026-12-25-tracker-hygiene-a-sweep-proposes-to-repair-states-that-the
