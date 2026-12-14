---
kind: entry
status: dropped
title: 'Which hook output field: Check on the real configs (2026-11-09, evening)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- Claude Code: `buddy` 0.11.14, `codescout-companion` and `hint-echo` enabled in all four profiles; this session received the real hook's `grep` hint and `Parallel writes` hint.
- Codex 0.167.0, real config, ephemeral thread, read-only sandbox (probe `codex_real.py`, scratchpad, not kept): the real `[cs-hint]` arrived as a `context` entry on `postToolUse`.
- Found: 22 `codescout-companion` hooks were `modified` and every run failed with `plugin contents changed; hook approval required` (same error as [[codex-hook-content-trust-20261107]]). Two files in `~/.codex/plugins/cache/sdd-misc-plugins/codescout-companion/1.21.0/skills/reaching-peer-sessions/` had changed at 20:36 that day. No script in claude-plugins or codescout writes to that cache, and the writer was not identified.
- Repaired with the operator's authorization: only `trusted_content_hash` of the 22 records (declaration hashes unchanged, one new content hash), backup `~/.codex/config.toml.before-hook-trust-20261109`. After: 28 of 28 `trusted`, 16 of 16 hook runs `completed`, one more `context` entry on `sessionStart`. The approved bundle was first the cache as installed, which was OLDER than the repo for `hooks/subagent-guidance.mjs` and `buddy/scripts/cs_heuristics.py`. The operator then asked to update: `codex plugin add codescout-companion@sdd-misc-plugins` and `... buddy@sdd-misc-plugins` (local marketplace; `plugin marketplace upgrade` covers Git sources only) refreshed both cache dirs to be byte-identical with the repo (only `.codex-plugin/` extra), `config.toml` untouched by `add`. That changed the content again, so the same repair ran a second time: 27 records, two content hashes (one per plugin), backup `~/.codex/config.toml.before-hook-trust-20261109-b`. After: 28 of 28 `trusted`, 16 of 16 hook runs `completed`. Pre-update copies of both cache dirs and the config are in the session scratchpad (session-local).
- Trust is bound to content, so any edit under `~/.codex/plugins/cache/` invalidates it again. Re-run the same repair, or re-approve with `/hooks` in Codex.

**Part of:** [[which-hook-output-field-reaches-the-model-and-which-reaches]]

## Closed

Archived 2026-12-14 at the operator's word. An install or trust check of 2026-11-09 and 2026-11-10 against Codex 0.167.0 and the plugin state of that day (for example hook approvals marked modified); it describes one machine state, not the channel mapping. The mapping stays in which-hook-output-field-result-same-in-both-harnesses.
