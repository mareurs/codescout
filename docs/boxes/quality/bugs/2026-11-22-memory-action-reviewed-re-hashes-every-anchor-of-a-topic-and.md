---
kind: entry
status: fixed
title: memory(action="reviewed") re-hashes every anchor of a topic and answers "ok" without naming the paths whose content had changed
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:e15cfd75-25a3-45d1-a567-17b50775b833'
severity: low
status_since: 2026-11-22
---

## Summary

`memory(action="reviewed", topic=...)` overwrites the stored hash of every path a topic anchors. It does not compare the new hash with the old one and does not report which paths differed. A caller who edited one anchored file therefore also accepts, unseen, every other drift in that topic's sidecar, and the answer is `"ok"`.

## Symptom (Effect)

Three `reviewed` calls on 2026-11-21, one per topic, each answered:

```
"ok"
```

`git diff --numstat` on the three sidecars afterwards:

```
6	6	.codescout/memories/architecture.anchors.toml
7	7	.codescout/memories/conventions.anchors.toml
3	3	.codescout/memories/gotchas.anchors.toml
```

The caller had changed one anchored path, `.codescout/system-prompt.md`. The other hash lines that changed were `src/server.rs`, `src/prompts/source.md`, `src/tools/core/types.rs`, `src/agent/mod.rs`, `CLAUDE.md`, `src/memory/anchors.rs`, `docs/RELEASE.md` and `src/tools/onboarding.rs` (some in more than one topic). Nobody had reviewed those memories against those changes in that session.

## Reproduction

1. Pick a topic whose sidecar anchors two paths, A and B.
2. Change A and B on disk, so the topic is stale for both.
3. Call `memory(action="reviewed", topic=<topic>)`.
4. Read the sidecar: both hashes are new. The response is `"ok"`.

Not run as an isolated test. The test `reviewed_clears_staleness_as_refresh_anchors_does` (`src/tools/memory/tests/intent.rs:155`) uses one anchored path, so it cannot show the scope.

## Environment

Branch `experiments`, shared checkout, the three calls ran before commit `2acea844a`. The MCP server was the one reconnected with `/mcp` on 2026-11-21.

## Root cause

`refresh_hashes` (`src/memory/anchors.rs:471`) walks `anchor_file.anchors` and, for each path that still exists, sets `a.hash` to the new `hash_file` value. It never reads the old value. It returns only the paths dropped as machine-local. `Memory::call`, branch `"refresh_anchors"` (`src/tools/memory/mod.rs:1572`), returns `json!("ok")` when that list is empty. The action name `reviewed` maps to this branch (`src/tools/memory/mod.rs:1154`).

The doc comment of `refresh_hashes` states the intent: "Used to acknowledge 'I reviewed this memory, it's still accurate.'" The same function already returns the dropped paths "rather than dropping them silently: the caller asked for a refresh and gets a smaller anchor set back, and nothing else would tell them why". The same reasoning applies to a hash that changed.

Measured 2026-11-21: three live calls and the three diffs above. Code read the same day at the lines cited.

## Evidence

Result of each call: `"ok"`. Diffs: `git diff -U1` on `architecture.anchors.toml` and `gotchas.anchors.toml`, `git diff -U0` on `conventions.anchors.toml`, all taken before the files were restored. Details are in `A-54` of `docs/trackers/prompt-hamsa-audit-log.md`.

## Hypotheses tried

1. **Hypothesis:** the call re-hashes only the paths the caller edited. **Test:** `git diff --numstat` of the sidecars after the call. **Verdict:** rejected (6, 7 and 3 hash lines changed, one of each was the edited path).

## Fix

The first candidate: `refresh_hashes` (`src/memory/anchors.rs`) returns `Refreshed { dropped_machine_local, changed }`, where `changed` holds every kept anchor whose stored hash differed from the file. The `refresh_anchors` arm (`src/tools/memory/mod.rs`) answers a plain `"ok"` when nothing changed and nothing was dropped, and otherwise `{status, rehashed_changed, dropped_machine_local?, hint}`. The description of `reviewed` in `long_docs` says what it returns.

Not done: the second candidate, an optional `path` or `paths` argument that limits the re-hash. It would add a parameter to the tool; the answer now lets the caller see what was accepted. Deleted files are still dropped from the sidecar without a word, as the entry said was out of scope.

## Tests added

- `src/memory/anchors.rs`, `refresh_hashes_names_the_anchors_whose_hash_changed_and_only_those`: three anchors, two stale and one current; `changed` names the two, a second call names none. Red before the fix (`left: []`).
- `src/tools/memory/tests/intent.rs`, `reviewed_names_every_anchored_path_whose_hash_had_changed` (the case of this entry: two paths drifted, both are named; red before the fix, the answer was a plain `ok`) and `reviewed_on_a_topic_with_no_changed_anchor_answers_plain_ok`.
- Two existing tests asserted a plain `ok` after a changed anchor, which is the behaviour of this entry, and now assert `rehashed_changed`: `reviewed_clears_staleness_as_refresh_anchors_does` and `refresh_anchors_clears_staleness` (`src/tools/memory/tests.rs`).

## Workarounds

- Read `git diff --numstat` on the sidecar right after the call. A count larger than the number of paths you changed means unreviewed hashes were absorbed. Restore the file from HEAD and edit the single `hash` line by hand.
- Set one hash by hand instead of calling `reviewed` when only one anchored path changed.

## Resume

None. Fixed.

## Fix provenance

- **SHA:** 2d8fb409a (experiments)
- **patch-id:** d8545187a5d5c9e5e0bb77edeca06c67f70ba67d

## References

- `docs/trackers/prompt-hamsa-audit-log.md` — `A-54`, where the case was found and undone.
- `docs/issues/archive/2026-09-08-refresh-anchors-schema-says-re-derives-but-the-code-only-re-hashes.md` — the earlier gap in how the action describes itself.
- `docs/issues/archive/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` — another open gap in the same tool.
