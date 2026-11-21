---
status: open
opened: 2026-11-21
closed:
severity: low
owner: marius
related: []
tags:
- cluster/record-asserts-an-unchecked-completion
kind: bug
---

# BUG: memory(action="reviewed") re-hashes every anchor of a topic and answers "ok" without naming the paths whose content had changed

## Summary

`memory(action="reviewed", topic=...)` overwrites the stored hash of every path a topic anchors. It does not compare the new hash with the old one and does not report which paths differed. A caller who edited one anchored file therefore also accepts, unseen, every other drift in that topic's sidecar, and the answer is `"ok"`.

## Class fit

The sidecar hash set records that the topic was reviewed against each path, but the call wrote that record for paths whose content had changed since the last review and that nobody re-read. It differs from the other members of this class: those are prose or script output that claims a completed step, while this record is a machine-written hash that looks the same whether or not the review happened.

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

Not started. Two candidates, none chosen:

- Return the paths whose hash differed from the stored one, in the same shape as `dropped_machine_local`, for example `rehashed_changed`.
- Accept an optional `path` or `paths` argument that limits the re-hash to those paths.

Deleted files are also dropped from the sidecar without a word (the doc comment calls it pre-existing behaviour). That part of the same gap is not in scope of the symptom above.

## Tests added

N/A. No fix yet.

## Workarounds

- Read `git diff --numstat` on the sidecar right after the call. A count larger than the number of paths you changed means unreviewed hashes were absorbed. Restore the file from HEAD and edit the single `hash` line by hand.
- Set one hash by hand instead of calling `reviewed` when only one anchored path changed.

## Resume

Decide between the two candidates under Fix. For the first one, read `refresh_hashes` at `src/memory/anchors.rs:471` and add a pre-write comparison of `a.hash` with the new hash; the caller is `src/tools/memory/mod.rs:1572`. Then extend `reviewed_clears_staleness_as_refresh_anchors_does` to anchor two paths and change both.

## References

- `docs/trackers/prompt-hamsa-audit-log.md` — `A-54`, where the case was found and undone.
- `docs/issues/archive/2026-09-08-refresh-anchors-schema-says-re-derives-but-the-code-only-re-hashes.md` — the earlier gap in how the action describes itself.
- `docs/issues/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` — another open gap in the same tool.
