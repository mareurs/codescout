---
kind: entry
status: fixed
title: With anchors on bugs, every second bug on a file is refused once by the anchor-overlap rule, which costs a retry with distinct_from
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-25 open -> fixed codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
severity: low
status_since: 2026-11-25
---

**Summary:** B6 (commit `71c08608e`) refuses an `add` whose anchor a live entry already holds, and tells the agent to resend with `{"distinct_from": [<key>]}`. That rule fits a decision or a law, where two entries on one file are probably a duplicate. A bug is the opposite: several live bugs about one file are normal (the replay of 2026-11-24 found up to 18 bugs that name `scripts/with-slot.sh`). Since the bugs box lists `bug` in `anchored_kinds` (commit `24059e890`), each later bug on an anchored file is refused once.

**Symptom:** on 2026-11-25 two of four consecutive `codescout box bugs add --anchor <file>` calls were refused with "a live entry holds the same anchor ... send the add again with {\"distinct_from\": [...]}". Each cost one extra call, and the whole body had to be sent again.

**Reproduction:** file a bug with `--anchor src/memory/intent/boxes.rs`, then a second one with the same anchor. The second is refused.

**Root cause:** the overlap check in `add` applies to every anchored kind and has no exemption by kind or by readme key.

**Evidence:** the filing of the four bugs of the phase B review (`docs/research/data/2026-11-25-phase-b-review/`), 2026-11-25. IRON LAW 5, few turns.

**Fix:** none yet. Options: the check applies to `decision` and the kinds that a readme names (a key such as `anchor_unique`), not to `bug`; or the refusal is a note (`related:` already prints it) for kinds that may share a file.

**Tests added:** none.

## Fix provenance

- **SHA:** `fde13c3b5c82c00e92939812b9851f4df33d5b19` (`experiments`)
- **patch-id:** `28b511ccbe8b180b90f6f985587f128e23ebdddc`

## Closed

Fixed by `fde13c3b5`: a new readme key `shared_anchor_kinds` (parsed and validated like `anchored_kinds`) names the kinds that may share an anchor with another live entry. For such a kind, an overlapping anchor files the entry and names the holders on its `related:` line, and no refusal fires. The bugs readme sets `shared_anchor_kinds: ["bug"]`. A box without the key refuses as before. Regression: the `shared_anchor` tests in `src/librarian/lifecycle/schema.rs` and `src/memory/intent/boxes.rs`. Open as deferred minors: the `related` list shows at most three holders, so with four or more bugs on a file the real duplicate can be cut; the `add` summary in `core.rs` still says an overlapping anchor refuses. Gate green 2026-11-25.
