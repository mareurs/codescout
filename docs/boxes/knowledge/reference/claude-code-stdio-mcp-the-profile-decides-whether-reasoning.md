---
kind: entry
status: dropped
title: 'Claude Code → stdio MCP: The PROFILE decides whether reasoning text is observable (measured 2026-08-27)'
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

Claude Code sends `thinking.display` — or omits it — depending on which profile it runs
under, and that decides whether any reasoning text is recoverable downstream.

Same prompt, same `--output-format json`, same `--model`, same `--strict-mcp-config`, same
26 tools; only `CLAUDE_CONFIG_DIR` changed:

| profile | `thinking` sent | thinking text in Langfuse |
|---|---|---|
| `~/.claude-sdd`, `~/.claude` (rich) | `{"type": "adaptive"}` — no `display` | 212–345 chars |
| `~/.prompt-tdd/profiles/*` (`settings.json` = `{}`) | `{"type": "adaptive", "display": "omitted"}` | **0 chars, signature only** |

Why it matters: `ensure_thinking_display_summarized` in llm-proxy sets
`display: "summarized"` **only when the client omitted it** — it never overrides an
explicit value, by design. So a profile that sends `"omitted"` is unobservable, and no
proxy-side default rescues it.

**Which profile key causes it is unidentified.** `effortLevel` was the obvious candidate —
present in both rich profiles (`xhigh`, `medium`), absent from empty ones, and the beta
header carries `effort-2025-11-24`. Re-running under an empty profile with
`--settings '{"effortLevel":"high"}'` still sent `"omitted"`. **Rejected.** Remaining
candidates are the other rich-profile keys (`tui`, `verbose`, `editorMode`, `autoMode`,
`fileCheckpointingEnabled`, …); bisecting costs one paid run each.

Two consequences worth carrying:

- **Any headless eval that generates a fresh profile is blind to reasoning text** until
  either the proxy force-overrides `display` or the profile gains whatever key enables it.
- **Never generalise a thinking-capture result across profiles.** A manual run in your own
  shell is not a sample of a harness run; that substitution refuted a true hypothesis
  (`prompt-surface-measurement-session-log:F-42`).

Also observed in the same capture: each session issues **two** requests, and the non-agent
one (`n_tools: 0`) sends `thinking: {"type": "disabled"}` outright. Only the agent turn
carries `adaptive`.

See `llm-proxy:docs/issues/2026-08-27-harness-driven-claude-p-logs-empty-thinking.md` and
`llm-proxy:docs/reference/observability-instruments.md` for the instruments.

**Part of:** [[claude-code-stdio-mcp-server-environment]]

## Closed

Archived 2026-12-14 at the operator's word. Superseded: llm-proxy now has FORCE_THINKING_DISPLAY and strips the redact-thinking-2026-02-12 beta header, so the cause the entry called unidentified is known and a proxy default does rescue the case. Checked in ~/agents/llm-proxy/src on 2026-12-14.
