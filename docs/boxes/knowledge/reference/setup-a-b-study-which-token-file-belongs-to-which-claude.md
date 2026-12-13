---
kind: entry
status: in-force
title: Setup A/B study — which token file belongs to which Claude Code profile (no secrets here)
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

**Moved from the topic `research/setup-ab-eval-token-files` on 2026-12-14.**

- `/home/marius/.config/s5/token` (mode 0600) = the long-lived token of the `~/.claude` (main profile) account. Used for Stage 1 (12 dev runs) and the Stage 3 pilot (48 runs). Operator allowed its reuse; it was pasted in a chat earlier, so it is exposed — rotate after the study.
- `/home/marius/.config/s5/token-claude-stef` (mode 0600) = the long-lived token of the `~/.claude-stef` account, supplied by the operator on 2026-10-31 (pasted in a chat — exposed, rotate after the study). Used for the Stage 3 extension.
- The runner reads the token from the file named by the env var `SAB_TOKEN_FILE` (no default path; mode 0600 regular file required) and puts it into each agent container's env file for the run's duration.
- `~/.claude-stef` itself authenticates through a short-lived `.credentials.json` (no long-lived token in settings env), so the runner cannot use that profile directly: it needs a long-lived token string from `claude setup-token` run with `CLAUDE_CONFIG_DIR=~/.claude-stef`.
- The study spans two accounts: disclose it (plan tier, rate limits and the cost basis may differ; model, prompts, arms and cost measurement are identical). See memory `research/setup-ab-eval`.

## Rotation decision (2026-11-05)
- The operator decided that rotating either token is NOT needed: the repository is private and the operator is the only developer. The earlier "exposed, rotate after the study" notes record how the tokens were handled, not an open action. Do not raise rotation again unless the repository or its audience changes. The rule that no token text is ever written into a file, commit or report still stands.
