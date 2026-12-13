---
kind: entry
status: done
title: buddy gates.md Law 6 is not synced to source.md
anchors:
- docs/boxes/context-engineering/composition/files/2026-12-13-iron-law-subagent-brief-law-6-a-subagent-sees-only-the-brief/iron-law-subagent-brief.md sha256:2e6eb50fd150b4aefe97de590a693a3e627338da61679238f05daecf45225617
closed: 2026-11-18
created: 2026-11-18
direction: code-mode
entry_kind: decision
log:
- '2026-11-18 done created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-22 done confirmed codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-26 done confirmed codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
- '2026-11-27 done confirmed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-12-13 done confirmed codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-13 done confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
source: 'claude-plugins: buddy/data/gates.md'
status_since: 2026-12-13
---

**Decision:** leave it. The file calls itself an at-a-glance cheat sheet and says the canonical text wins on any disagreement. Its Law 6 reads `Subagents see only what you brief them with.` and `src/prompts/source.md` reads `Subagents see only your brief.` and adds `Re-discovery is your dispatch defect, not theirs.` The meaning is the same except for that last sentence.

**Reversible:** yes. Copy the sentence if the cheat sheet should carry it.

## Reaffirmed

2026-11-27: 2026-11-28: checked both files at the bytes. The decision holds: gates.md says the canonical text wins, and both Law 6 texts give the same rule about a brief. The two texts differ in one clause each. source.md adds "Re-discovery is your dispatch defect, not theirs." gates.md adds "Name the guides they must fetch themselves", which the decision text did not name. The source.md changes since 2026-11-26 are outside Law 6.

2026-12-13: 2026-12-13: checked both files at the bytes. The decision holds. `src/prompts/source.md` Law 6 reads "Subagents see only your brief. Name prior results, paths, symbols — at every spawn. Re-discovery is your dispatch defect, not theirs." and `claude-plugins/buddy/data/gates.md` Law 6 reads "Subagents see only what you brief them with. Name the guides they must fetch themselves, prior results, paths, symbols — at every spawn." The rule about a brief is the same, each text adds one clause, and gates.md still says "canonical wins on any disagreement". The source.md edits since 2026-11-28 do not touch Law 6.

2026-12-13: Law 6 now lives in its box text file (the iron-law-subagent-brief segment of src/prompts/source.md is `<!-- @box -->`; the build assembles it back byte for byte), so the anchor moves from the whole source.md to that file. Its text, read at the bytes, is unchanged: "Subagents see only your brief. Name prior results, paths, symbols — at every spawn. Re-discovery is your dispatch defect, not theirs." The decision holds.
