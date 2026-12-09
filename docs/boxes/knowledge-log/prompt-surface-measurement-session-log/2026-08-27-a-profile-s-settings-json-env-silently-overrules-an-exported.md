---
kind: entry
status: done
title: A profile's settings.json `env` silently overrules an exported ANTHROPIC_BASE_URL
closed: 2026-08-27
created: 2026-08-27
entry_kind: friction
status_since: 2026-08-27
archived: 2026-12-01
---

## F-39 — A profile's settings.json `env` silently overrules an exported ANTHROPIC_BASE_URL

**Valid:** conditional — Claude Code changes its settings/env precedence

**Observed:** 2026-08-27, trying to route one `claude -p` run through a recording
shim by exporting `ANTHROPIC_BASE_URL=http://localhost:8099`.

**Expected:** the exported variable routes the child process, the way it does for
every other program.

**Got:** both runs exited 0, produced correct output, and reached `:8082` — the shim
logged **zero** requests. Claude Code's precedence is:

    CLI --settings env  >  profile settings.json env  >  inherited shell env

`~/.claude/settings.json` and `~/.claude-sdd/settings.json` both pin
`env.ANTHROPIC_BASE_URL`, so the export was overruled without a word. Adding
`--settings '{"env":{"ANTHROPIC_BASE_URL":"http://localhost:8099"}}'` routed on the
first try.

**Why it is worse than the ambient-inheritance bug it neighbours:** that one fails
when *nobody* sets the variable. This one fails when somebody sets it **explicitly
and correctly**, and is silently overruled. Nothing in the run reports the
disagreement — there is no warning, and the run succeeds.

**What it cost here:** the routing guard I shipped in `prompt-engineering:6d7c664`
the previous session — added specifically to stop eval runs bypassing capture — is
**decorative as a router**. It exports the variable and then health-checks *the value
it just exported*, which the client never reads. It has agreed with reality this whole
time only because `settings.json` happens to name the same URL. A guard that validates
its own input rather than the client's behaviour cannot fail in the direction it was
built to catch.

**Same shape as [[knowledge-log-prompt-surface-measurement-session-log:F-32]] and [[knowledge-log-prompt-surface-measurement-session-log:F-37]]:** verify one side of a two-sided thing, report it as
the whole. Here the export side was verified and the consumption side assumed.

**Fix:** `prompt-engineering:8ac0d63` resolves `env.ANTHROPIC_BASE_URL` from
`$CLAUDE_CONFIG_DIR/settings.json` — the file the child will actually read — falls
back to the exported value, and health-checks that. Recorded in
`llm-proxy:docs/issues/2026-08-27-no-detection-when-traffic-bypasses-the-proxy.md`
§ *Settings `env` overrides the environment*.

**Severity:** high — it silently defeats explicit routing, and the caller-side fix an
open issue prescribed was implemented and did nothing.

**Status:** fixed-verified — `bash -n` clean, resolution returns
`http://localhost:8082` from `~/.claude-sdd/settings.json`, 379 tests pass.

**Index row:** | F-39 | A profile's settings.json `env` silently overrules an exported ANTHROPIC_BASE_URL — the guard I shipped validates its own input, not the client's | fixed-verified |
