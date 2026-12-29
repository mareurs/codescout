---
kind: entry
status: open
title: 'Two projects with the same id share their memory points: a write or an in-place refresh of one replaces the text of the other'
created: 2026-12-29
entry_kind: bug
log:
- '2026-12-29 open created codescout:11524cc6-514a-433f-9da3-1e332885a596'
severity: med
status_since: 2026-12-29
anchors:
- src/memory/checkout.rs sha256:5ab970c2022d92847ab57865db353a354f9ef4aea90abc1de5f2c5bfd67c4dff
---

**Seen 2026-12-29** in a review of the in-place memory refresh, by a read-only scroll of a live Qdrant store and by reading the code; not reproduced by a write.

**Cause:** the key of a memory is only the project name or the member id (`checkout_keys`), and the point id is a UUIDv5 of project id, bucket and title. All projects of a machine share one Qdrant collection. Two directories with the same id and a topic of the same name therefore share one point.

**Effect:** the last writer wins. `memory(action="read", query=...)` in one project answers with the text of the other. `index --verify` reports the topics of the other project as orphans and advises to delete them, and since 28dc03397 it reports the shared titles as different texts. `migrate-memories --in-place` then replaces them, and a refresh in the other project puts them back.

**Seen live:** one id used by a standalone project and by a member of an unrelated workspace, 8 points, 3 of them with titles that both hold.

**Today:** the hint and the manual say to read the `refreshed` list of `--dry-run` first.

**Fix in work (not merged on 2026-12-29):** the branch `memory-key-isolation`: the owner keeps the name, and a second directory gets `name~<hash of its path>`. Chosen over a refusal, see [[knowledge/adr/2026-12-29-one-name-has-one-owner-directory-memory-points-follow-the]]. Conditions: an independent review before the merge, and no copy of the `preferences` bucket. The code index had the same defect and is fixed: `2026-12-01-the-code-index-is-keyed-on-project-name-alone...`.
