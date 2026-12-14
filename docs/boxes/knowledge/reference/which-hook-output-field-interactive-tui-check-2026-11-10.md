---
kind: entry
status: dropped
title: 'Which hook output field: Interactive TUI check (2026-11-10)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

Clean `CODEX_HOME`, GitHub marketplace, `cs-hint-codex` installed, Codex 0.167.0 in a `tmux` pane (`codex --no-alt-screen`), screen read with `capture-pane`.
- At start the TUI shows "Hooks need review. 1 hook is new or changed. Hooks can run outside the sandbox after you trust them." with: 1 Review hooks, 2 Trust all and continue, 3 Continue without trusting (hooks won't run). "Review hooks" opens a Hooks screen by event (`PostToolUse Installed 1 Active 0 Review 1`, "t trust all · enter review · esc close"); `t` makes it `Active 1`. `config.toml` gets `trusted_hash` and `trusted_content_hash`, the form the scripted approval writes.
- A prompt for `head -3 src/main.rs` ran; the session file holds the `developer` message `[cs-hint] Use read_file or symbols …`; nothing about it is on screen. The user does not see the hint in Codex either (like Claude Code before `hint-echo`).
- Not exercised: choices 2 and 3, `/hooks` typed by hand, other versions; one run. The README, spec and CLAUDE.md of claude-plugins were corrected accordingly (`e5f2548`).

**Part of:** [[which-hook-output-field-reaches-the-model-and-which-reaches]]

## Closed

Archived 2026-12-14 at the operator's word. An install or trust check of 2026-11-09 and 2026-11-10 against Codex 0.167.0 and the plugin state of that day (for example hook approvals marked modified); it describes one machine state, not the channel mapping. The mapping stays in which-hook-output-field-result-same-in-both-harnesses.
