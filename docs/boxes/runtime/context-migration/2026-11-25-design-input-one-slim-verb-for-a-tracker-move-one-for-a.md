---
kind: entry
status: blocked
title: 'Design input: one slim verb for a tracker move, one for a ledger migration'
created: 2026-11-25
entry_kind: lesson
log:
- '2026-11-25 open created codescout:166477e8-bb8f-48f9-9305-fb2060dc9977'
- '2026-12-17 open -> blocked codescout:post-release-d16'
- '2026-12-18 edited:revisit_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 edited:revisit_when codescout:53442150-b8fe-42da-8e11-5db8672645c2'
revisit_when: the operator decides on trackers move, a first-word status map and sidecar carry
status_since: 2026-12-17
---

**What this is:** the design input from the 2026-11-26 run that moved the flat trackers of `docs/trackers/`. It follows the iron law of `CLAUDE.md` (simplicity, few turns, lenient, known by name). Each point rests on one friction of this stream.

**Two paths, one verb each**
1. A tracker with no records is a report, a design or a policy. One verb, `trackers move <path> [--to <dir>]`, should do `doc(move)`, repoint every citation in three spellings (path, relative path, id), rewrite the outbound relative links and check that all of them resolve. See [[2026-11-25-doc-move-leaves-the-relative-links-of-the-moved-file-broken]]. The attached `mv.py` is a working sketch of it, 110 lines.
2. A tracker with records becomes a collection. Today this takes inventory, mapping, apply, check and review. Most of the mapping can be derived. The attached `gen.py` derives it from the inventory (kinds by prefix, statuses by first word, sections by title) and leaves only the refusals for a human.

**What would make both verbs slimmer**
- A list of the flat trackers, with record count, readers and writers, in one call. See [[2026-11-25-the-migrating-trackers-skill-has-no-command-to-list-the]].
- A class on each inbound citation (live, archive, recorded data, immutable). See [[2026-11-25-the-inbound-citation-list-of-a-move-has-no-class-and-the]].
- A status map that matches by first word. See [[2026-11-25-status-values-are-free-text-so-a-mapping-needs-one-row-per]].
- A sidecar that can carry its fields into the entries. See [[2026-11-25-a-sidecar-carries-per-row-data-and-the-mapping-can-only]].
- Code mentions proposed as `comment` by comment syntax, and repointed by `apply`. See [[2026-11-25-each-non-markdown-file-that-names-a-source-needs-a-class]].
- A precondition on the old catalog that tests a lock, not the presence of a file. See [[2026-11-25-apply-refuses-on-the-presence-of-the-old-catalog-side-files]].
- One description of the mapping, generated from its struct. See [[2026-11-25-the-manual-page-of-tracker-migration-documents-a-mapping]].
- A rule for the tracker with no records. See [[2026-11-25-a-tracker-that-holds-no-records-has-no-documented-way-to]].

**Measured in this run:** 47 flat files; 13 hold no record; 11 have a sidecar; 7 moved with `doc(move)` in about 30 calls, 4 of them only after the helper existed. The record-bearing migrations did not start, because `apply` exits 2 on the old catalog.

## Now

Waits on the operator: `trackers move`, a first-word status map and `sidecar carry` do not exist (`codescout trackers --help` lists inventory, apply and check). The class on inbound citations is filed as a friction in `quality/frictions`. Checked 2026-12-17.
