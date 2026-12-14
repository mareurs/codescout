---
kind: entry
status: dropped
title: 'Which hook output field: New-user install checks (2026-11-09, last)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- README/CLAUDE.md said `@claude-plugins`; the marketplace registers as `sdd-misc-plugins` (the `name` in `marketplace.json`). On a clean `CLAUDE_CONFIG_DIR` `claude plugin install buddy@claude-plugins` fails ("Plugin buddy not found in marketplace claude-plugins"). Fixed and pushed: claude-plugins `fb78597` (README, with Codex install steps) and `f6f5c60` (CLAUDE.md).
- Codex, clean `CODEX_HOME` (auth.json symlink), source GitHub (`codex plugin marketplace add mareurs/claude-plugins`, HTTPS clone): `plugin add cs-hint-codex@sdd-misc-plugins`, `codex mcp add codescout -- codescout start`, approval written from `hooks/list` (simulated, not `/hooks`): 2 MCP calls, 2 hook runs, one `[cs-hint]` `context` entry for the concept-shaped grep, turn completed in 13 s. An earlier run on a local-path marketplace did not emit `turn/completed` within 300 s although the agent had answered DONE (seen twice, cause not found, not hook related).
- Claude Code, clean profile, source GitHub (`claude plugin marketplace add mareurs/claude-plugins`, clones over SSH): `sdd`, `codescout-companion`, `buddy` installed with `@sdd-misc-plugins`, no approval step. `head -3 src/main.rs`: 13 hook runs, the tool ran (companion did not block, reason not checked), buddy's PostToolUse emitted `[cs-hint]` naming `symbols`. The clean profile has no codescout MCP server, so only the Bash hint could fire.
- Not tested: a user without an SSH key for GitHub on Claude Code, `/hooks` typed by hand in Codex (the start prompt and the Hooks screen were tested on 2026-11-10, see below), the project-level `extraKnownMarketplaces` block of claude-plugins CLAUDE.md, one run and one model per harness.

**Part of:** [[which-hook-output-field-reaches-the-model-and-which-reaches]]

## Closed

Archived 2026-12-14 at the operator's word. An install or trust check of 2026-11-09 and 2026-11-10 against Codex 0.167.0 and the plugin state of that day (for example hook approvals marked modified); it describes one machine state, not the channel mapping. The mapping stays in which-hook-output-field-result-same-in-both-harnesses.
