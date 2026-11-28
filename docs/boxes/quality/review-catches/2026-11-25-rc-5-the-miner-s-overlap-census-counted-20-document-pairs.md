---
kind: entry
status: promoted
title: 'RC-5: The miner''s overlap census counted 20 document pairs sharing a shingle; there are 25'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-5
**Author:** 571eb3d6
**Bug:** [[2026-09-24-codex-miner-shingle-pair-undercount]]
**Cluster:** cluster/value-correct-in-a-frame-its-name-does-not-state
**Date:** 2026-09-24
**Fix:** a63adc78 (patch-id 2c568203f402597d7f6958b8dd616225a1646772)
**Lesson home:** buddy:data-leakage-snow-pheasant
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex gpt-6-astra medium
**Source:** docs/research/2026-09-24-codex-rule-tell-followup-review.md
**Title:** The miner's overlap census counted 20 document pairs sharing a shingle; there are 25
**Promoted to:** ~/.buddy/memory/data-leakage-snow-pheasant/new-vs-new-overlap.md (extended 2026-09-28, not in git)

### RC-5 — The miner's overlap census counted 20 document pairs sharing a shingle; there are 25

**Missed:** keeping one owner per shingle records star edges (A-B and A-C, never B-C), and that number was published as a count of document pairs.
**Found by:** an inverted index listing every unordered pair of owners.
**Lesson:** a star-edge map preserves connected components, not pairs. Publish a count under the frame it actually measures.
