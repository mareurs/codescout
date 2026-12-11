---
kind: entry
status: fixed
title: Companion session-start stays silent when the codescout MCP entry runs a wrapper whose path lacks 'codescout'
closed: 2026-12-11
created: 2026-12-07
entry_kind: bug
log:
- '2026-12-07 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-08 open -> landed codescout:f1253ca4-b7e4-4b78-b7ce-04f6573549b6'
- '2026-12-11 edited:no_fix_commit codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
- '2026-12-11 landed -> fixed codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
no_fix_commit: 'Fixed in another repository: claude-plugins:d716bc52acd6e1b6becc79463de8ab8f7cd2aade (patch-id 1740c6a4e8755c6b52714e22b512fe09bbc8abe9).'
severity: med
status_since: 2026-12-11
---

**What happened:** On 2026-12-07, in a Harbor trial (job `smoke-full-1`, task `HKUDS__nanobot-4129`, Claude Code 2.1.337, codescout-companion at claude-plugins `3361e9ae` loaded with `CLAUDE_CODE_PLUGIN_DIRS`), both `SessionStart:startup` hooks ran and exited 0 with empty stdout, so the session got none of the guidance `session-start.mjs` injects. The MCP entry in `$CLAUDE_CONFIG_DIR/.claude.json` was `{"codescout": {"type": "stdio", "command": "/opt/cs/bin/cs-mcp", "args": ["start"]}}`; `cs-mcp` is a wrapper that sets the environment and then runs `codescout`.

**Why:** `detectFacts` (`codescout-companion/hooks/core/lib-core.mjs`) sets `HAS_CODESCOUT` from `serverNameFromMcpConfig`, which tests `SERVER_NAME_RE = /codescout/` against each entry's `command` and `args` only, never against the entry's key. A key of `codescout` with a wrapper command is not found. The mod in the same session did find the server: its `tool.describe` advice ("IN THIS PROJECT call the codescout tool ...") and a `[cs-verified]` `tool.call` context are in the session log, because it reads the live tool list (`$.tool.list()`). The two detectors disagree.

**Reproduce:** an MCP entry keyed `codescout` whose command and args do not contain the word (any wrapper script); start a session with the companion; `SessionStart` prints nothing. Renaming the command to `/opt/cs/bin/codescout-mcp` (a link to the same wrapper) is the workaround the Harbor kit uses.

**Impact:** a user or harness that starts codescout through a wrapper silently loses the session-start rules and memory hints while the tool guards stay on.

**Fix direction:** match the entry's key as well (a key matching `/codescout/` is a codescout server), or detect from the connected tool list as the mod does.

## Fix provenance

Fixed in the `claude-plugins` repository, not in this one: `claude-plugins:d716bc52` (`codescout-companion/hooks/core/lib-core.mjs`, `hooks/detect.mjs`, `scripts/detect.py`). The three detectors now test the entry's key as well as its command and args. Tests: `detectFacts finds a server by its key when a wrapper hides the word from command and args` (`hooks/core/lib-core.test.mjs`) and the cases `wrapper command, codescout key` in `hooks/detect.test.sh`. Not verified in a live session with a wrapper entry.

## Closed

Verified 2026-12-11. Ran the installed `hooks/session-start.mjs` (companion 1.26.13) with an isolated HOME, state directory and `CLAUDE_CONFIG_DIR`, whose MCP entry runs a wrapper script named `cs-mcp`: with the key `codescout` the hook printed 1902 bytes of SessionStart context; with the key `othertool` (control) it printed nothing. The `detectFacts` wrapper test and the 8 cases of `hooks/detect.test.sh` pass. Not run: a full Claude Code session with that entry.
