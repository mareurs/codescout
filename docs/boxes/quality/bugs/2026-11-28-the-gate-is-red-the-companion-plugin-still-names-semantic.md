---
kind: entry
status: fixed
title: 'the gate is red: the companion plugin still names semantic_search after its rename to search_by_description'
anchors:
- src/server.rs sha256:8e9571d26494c13c4ccd648d11cf7df31f9ffd7d79631c1742c765edbc318c41
closed: 2026-11-28
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:857b5cfe-dcdd-4a68-aa56-4f9d376b2e2b'
- '2026-11-28 open -> landed codescout:857b5cfe-dcdd-4a68-aa56-4f9d376b2e2b'
- '2026-11-28 landed -> fixed codescout:857b5cfe-dcdd-4a68-aa56-4f9d376b2e2b'
severity: high
status_since: 2026-11-28
---

**Summary:** `server::tests::companion_surfaces_reference_only_real_tools` fails in the lean and the default lane of `./scripts/gate.sh`, so the gate is red for every session on `experiments`. `1eaa62b0d` (feat(search): find code and trackers by description, 2026-11-28 13:48 +0200) renamed the MCP tool `semantic_search` to `search_by_description` in this repository. The companion plugin still names the old tool.

**Symptom:**

```
companion-surface drift detected:
  subagent-guidance.mjs: matcher references nonexistent tool `mcp__codescout__semantic_search` — update to a registered tool name or remove the alternation branch
```

**Reproduction:** on `bc64d9ee4`: `scripts/with-slot.sh cargo test --no-default-features --lib server::tests::companion_surfaces_reference_only_real_tools`. The gate run on the same commit reported `lean: FAIL` and `default: FAIL` for this test only.

**Root cause:** `../claude-plugins/codescout-companion/hooks/subagent-guidance.mjs:96`, `:97` and `:128` name `semantic_search` (STEP 1, the ToolSearch select list, and the "Find or understand code" line). The file's last commit is `81919fb0` (2026-11-26), before the rename. `1eaa62b0d` changed 42 files of this repository and none of `claude-plugins`.

**Evidence:** the test output above; `git show 1eaa62b0d -- src/prompts/builders.rs` replaces `semantic_search(` with `search_by_description(`.

**Fix:** in `claude-plugins`, replace `semantic_search` with `search_by_description` in `subagent-guidance.mjs` (three places), run its tests, release the plugin, and rerun the test here. Search the rest of the plugin for the old name in the same change.

**Tests added:** none; the failing test is the guard.

**Fix:** `claude-plugins:6b9edea2` (fix(companion): name search_by_description, the new name of semantic_search). Agent-facing text names the new tool; the matchers and the observation contract accept both names. `server::tests::companion_surfaces_reference_only_real_tools` passes on codescout `1793e6ae7` against that commit.

**Resume:** release in this order: `./scripts/rb.sh` in codescout (the installed binary still advertises `semantic_search`), then `./scripts/release.sh codescout-companion patch` in claude-plugins, then `/reload-plugins`. Close `fixed` after both. Still naming the old tool, not covered by this test: `buddy/scripts/cs_heuristics.py`, `cs-hint-codex/scripts/cs_heuristics.py`, `harnesses/opencode/plugins/*.js`.

## Closed

Fixed in the companion plugin, not in this repo. claude-plugins:6b9edea2 renames the agent-facing text to search_by_description; claude-plugins:fa3a3910 fixes the tier test that blocked the release; claude-plugins:6db90e62 released codescout-companion 1.23.15 into all five profiles (parity OK, each cache holds search_by_description). Local only, not pushed.
