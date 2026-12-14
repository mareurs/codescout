---
kind: entry
status: dropped
title: 'Which hook output field: A new Codex user gets no hooks until they approve them (2026-11-09)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

Measured: a clean `CODEX_HOME` (auth.json symlink), `codex plugin marketplace add <claude-plugins>`, `codex plugin add buddy@sdd-misc-plugins` (config then holds only `[plugins."buddy@sdd-misc-plugins"] enabled = true`). App-server turn with one Bash call: `hooks/list` shows 5 hooks `untrusted`, 0 hook runs, no `[cs-hint]`, the turn completes with no error. With no hook run and no `[cs-hint]` the hooks are absent (with companion it would be 22 more), and a headless run (app-server, `codex exec`) says nothing. The interactive TUI does ask at its next start; see "Interactive TUI check" below.

From the Codex source at tag rust-v0.167.0 (read by a subagent via raw.githubusercontent.com: `plugin_fingerprint.rs`, `plugin_trust.rs`, `discovery.rs`, `dispatcher.rs`, `command_runner.rs`) and the plugin docs:
- The content hash covers the WHOLE plugin root, relative paths, lengths and bytes (no mtime). Skipped: only `__pycache__`, `.venv`, `*.pyc`, `*.egg-info`. README, tests, skills, node_modules, dotfiles are hashed. So any edit anywhere in the bundle, even a skill markdown, invalidates every hook approval of that plugin. This is the mechanism of the 20:36 break.
- Runtime discovery loads a hook only if an approval record exists; the content is compared right before each command runs ("plugin contents changed; hook approval required"; no process is spawned). What a trust error does to the tool call was NOT read (event parsers not fetched); in the probes the turns completed.
- Docs: "Installing or enabling a plugin doesn't automatically trust its hooks." Plugin hooks are never managed (`is_managed: false`), so managed policy cannot trust them. No install-time approval and no `plugin.json` field confers trust. Exemptions found: an internal builtin allowlist (contents not read) and the dangerous `--dangerously-bypass-hook-trust` / `bypass_hook_trust` flag. A legacy approval without `trusted_content_hash` pins the content on first run (trust on first use, baseline in `<config dir>/.hook-trust/`).
- Plugins with lifecycle hooks are not eligible for the public plugin directory.

**Part of:** [[which-hook-output-field-reaches-the-model-and-which-reaches]]

## Closed

Archived 2026-12-14 at the operator's word. An install or trust check of 2026-11-09 and 2026-11-10 against Codex 0.167.0 and the plugin state of that day (for example hook approvals marked modified); it describes one machine state, not the channel mapping. The mapping stays in which-hook-output-field-result-same-in-both-harnesses.
