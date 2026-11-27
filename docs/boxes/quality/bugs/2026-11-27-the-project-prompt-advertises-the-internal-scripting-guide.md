---
kind: entry
status: fixed
title: The project prompt advertises the internal scripting guide
anchors:
- '.codescout/system-prompt.md#Project Rules sha256:49dade1707407d667621be103699f8d856df36728b85d231ee818401f1843a37'
closed: 2026-11-27
created: 2026-11-27
entry_kind: bug
log:
- '2026-11-27 open created codescout:anonymous'
- '2026-11-27 open -> landed codescout:anonymous'
- '2026-11-27 landed -> fixed codescout:anonymous'
status_since: 2026-11-27
---

**Summary:** The project prompt advertises an internal guide and fails the public-guide contract check.

**Symptom:** `no_advertising_text_names_a_non_public_guide` reports `.codescout/system-prompt.md:39: get_guide("scripting")`. The listed public topics are `box` and `scribe`.

**Reproduction:** On `f9464ef5f94ed6bc8aad017e9779a3f168b17f7d`, run `scripts/with-slot.sh cargo nextest run --no-default-features --lib -E 'test(=prompts::tests::no_advertising_text_names_a_non_public_guide)'`.

**Root cause:** The recipe in `.codescout/system-prompt.md#Project Rules` points to `scripting` as a discoverable guide. The public topic check reads that prompt from the checkout and rejects the pointer.

**Evidence:** The integration gate failed this test in both Rust profiles. The same test failed in an isolated checkout of `f9464ef5f`, without the box search patch.

**Fix:** Give the `from codescout import doc` recipe directly in the project prompt.

**Tests added:** The existing public-guide contract test covers the correction.

**Resume:** Record fix provenance after the integration gate passes.

## Fix provenance

- **SHA:** `a1110f4e34f5dfa6ed463a15f9a16de24b3990c2` (`experiments`)
- **patch-id:** `c60f220d8f2a47ee29b4457e0b65b4f9e3c56279`

## Closed

The project prompt now gives the scripting import directly. The public-guide contract test passed in both Rust configurations of the integration gate.
