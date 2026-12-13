---
kind: entry
status: in-force
title: 'Which hook output field: State of ~/.codex after installing cs-hint-codex (2026-11-09, late evening)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- `codex plugin add cs-hint-codex@sdd-misc-plugins` (claude-plugins `a632678`), its one hook approved in `config.toml` (`trusted_hash` and `trusted_content_hash` from `hooks/list`), and buddy's PostToolUse hook (`buddy@sdd-misc-plugins:hooks/hooks.json:post_tool_use:0:0`) set `enabled = false` there, because it was the only buddy hook that emits `[cs-hint]` (`hook_helpers.handle_cs_tool_use`). buddy's other four hooks are untouched. Backup `~/.codex/config.toml.before-cs-hint-codex-20261109`; script `install_real.py` in the session scratchpad (not kept).
- Probe on the real config (`codex_real2.py`, ephemeral thread, activate, a concept-shaped codescout `grep`, one `head -3 src/main.rs`): 28 plugin hooks `trusted`, 30 hook runs; `cs-hint-codex` ran 4 times and produced exactly one `[cs-hint]` entry (the grep one); no buddy PostToolUse run. The native-Bash half was not seen on the real config (the model may have used codescout `run_command`); it was seen on the clean home.
- Seen, not investigated: the user-level `~/.codex/hooks.json` PostToolUse hook failed twice with `hook exited with code 1` in that probe (`codescout-wake.mjs`, matcher `mcp__codescout__run_command`).
- A refresh of buddy's heuristics reaches Codex only through `scripts/sync-cs-hint-codex.sh`, a version bump of `cs-hint-codex`, `codex plugin add`, and a renewed approval. buddy's Codex cache is still the pre-fix version (its PostToolUse hook is disabled, so its texts no longer matter there).

**Part of:** [[which-hook-output-field-reaches-the-model-and-which-reaches]]
