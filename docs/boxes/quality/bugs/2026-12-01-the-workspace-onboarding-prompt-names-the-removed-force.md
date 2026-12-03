---
kind: entry
status: fixed
title: The workspace onboarding prompt names the removed force parameter, so a retry and Phase 2 cannot run
anchors:
- src/prompts/workspace_onboarding_prompt.md sha256:5270b54230f955222712ed6f3ae648d8312da1566f4ed188d59f243801eabd10
closed: 2026-12-03
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-03 open -> landed codescout:648b7f33-a105-4903-aafc-63966f8241ed'
- '2026-12-03 landed -> fixed codescout:648b7f33-a105-4903-aafc-63966f8241ed'
severity: medium
status_since: 2026-12-03
---

## Summary

`src/prompts/workspace_onboarding_prompt.md` tells the agent to call `onboarding(force: true)` (line 42, Phase 2: "Runs only when `onboarding(force: true)`") and `onboarding(force=true)` (line 184, the retry line). The `force` parameter was removed on branch `feat/onboarding-generated-map` (together with `refresh_prompt` and the version machinery). The tool drops an unknown parameter and answers "Already onboarded". A workspace therefore cannot run Phase 2 or retry its failed projects; the only way to re-onboard it is to delete the `onboarding` memory.

## Symptom

`onboarding(force: true)` on an onboarded workspace answers "Already onboarded", with no phase run.

## Reproduction

On `feat/onboarding-generated-map` (`git rev-parse HEAD` at filing: 97dc73343 plus the docs commits): onboard a workspace, then call `onboarding(force: true)`.

## Root cause

The workspace flow was left untouched by the map design (spec "Calls made by the author": workspace mode keeps today's flow), but the parameter it relies on was removed from the tool. Prompt lines: `src/prompts/workspace_onboarding_prompt.md:42` and `:184`. No test pins the workspace prompt against the advertised parameters: the tests of `src/prompts/mod.rs` (`workspace_onboarding_prompt_contains_key_sections`, `workspace_prompt_has_six_phases`, `workspace_prompt_requires_six_memories_per_project`) check headings and memories only.

## Evidence

Plan execution ruling R12 (`docs/superpowers/plans/2026-12-01-onboarding-generated-map.md`, "Execution notes"). The companion plugin's generated types (`../claude-plugins/codescout-companion/.claude-plugin/types/claude-code-mcp/index.d.ts`, lines 708, 1283, 1858, 2433) still list `refresh_prompt` as an input of the tool, so the generated types are stale too. The companion plugin text outside this repository that still teaches the removed flow: `../claude-plugins/codescout-companion/hooks/session-start.mjs:228-236` (line 229 "generates exploration memories"; line 245 the example `topic="architecture"`) and `../claude-plugins/codescout-companion/.claude-plugin/types/claude-code-mcp/index.d.ts:708` (`refresh_prompt?: boolean`).

## Fix

Either restore a way to re-run the workspace flow (a parameter, or the workspace prompt's own marker), or rewrite the two lines of the workspace prompt to the way that exists. Add a test that every parameter the prompt names is in the tool's input schema. Regenerate the companion types.

## Tests added

None.

## Resume

Decide the re-run path for a workspace, then change the prompt and add the schema test.

## Fix provenance

- **SHA:** `fb1dc09f073387993bbc17d31c81dca4a7bc7eb3` (`experiments`)
- **patch-id:** `ff0061cdb51da535bcb3f35d36041e68a315ea15`

## Closed

Fixed in `fb1dc09f0` on `experiments`: Phase 2 runs on every workspace onboarding, and the abort message says to delete the `onboarding` memory and call again. No `force` parameter. Test `the_onboarding_prompts_name_only_parameters_of_the_schema`. Not done: the generated types and `session-start.mjs` text in claude-plugins named under Evidence.
