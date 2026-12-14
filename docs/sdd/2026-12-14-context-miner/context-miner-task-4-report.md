# Task 4 report: context-miner agent definition

Status: DONE_WITH_CONCERNS

Worktree: /home/marius/work/claude/claude-plugins-context-miner (branch context-miner)
Commit: 6f8e94ca feat(companion): context-miner agent on haiku

## Files
- codescout-companion/agents/context-miner.md (new; description and body verbatim from the brief, model haiku, tools as a YAML block list)
- codescout-companion/hooks/miner-agent.test.mjs (new; 3 tests)

## RED
`node --test codescout-companion/hooks/miner-agent.test.mjs` before the agent file existed: all 3 tests failed with
`ENOENT: no such file or directory, open '.../codescout-companion/agents/context-miner.md'`.

## GREEN
Same command after the file: `tests 3, pass 3, fail 0`. Body is 213 bytes (limit 600).

## Findings
- Manifest: `codescout-companion/.claude-plugin/plugin.json` has no `skills`, `commands` or `agents` key; the plugin already ships `skills/` and `commands/` by directory convention. The reference plugin hiway-kit (cache, 5.5.1) ships `agents/*.md` with no `agents` key in its manifest (the word appears only in `keywords`). So the manifest does not have to name `agents/`; I did not change it. Not verified by loading the plugin in a fresh Claude Code session.
- Frontmatter shape copied from hiway-kit agents/fix-bugs.md: `name`, `description`, `model`, `tools` as a YAML block list. The description is double-quoted because it contains `: ` (a brief: the answer...), which is invalid in a plain YAML scalar.
- Tool prefix seam: the companion does not hard-code one prefix. hooks/core/post-tool.mjs:39 matches `^(?:mcp__.*__|codescout[-/_])(symbols|...)$`, and hooks.json matchers use `mcp__.*__(symbols|run_command|...)|mcp__codescout__.*|codescout-.*`. This shows the server prefix can vary (a plugin-bundled or renamed server would appear as `mcp__plugin_<plugin>_<server>__<tool>`). Test fixtures and the edit-guards use `mcp__codescout__<tool>`, the form for a user-level `codescout` MCP server, which is what this machine uses. I kept the brief's names. On an install where codescout is registered under another server name, the `tools` allowlist would not match and the miner would lose its codescout tools (the agent's `tools` field takes no wildcard I could verify). Only `ToolSearch` would remain.

## Self-review
- Tools list holds exactly ToolSearch plus the 9 read-only codescout tools; no edit_code/edit_file/create_file. Note `run_command` can still write via the shell; that is the brief's list.
- Test parser is a small flat YAML reader (key: value, block lists); it would not parse folded or multi-line descriptions, which this file does not use.
- Committed by path; the worktree status is clean afterwards.

## Concerns
1. Prefix variance above (profile or install with a differently named codescout server). Task 5 or the spec may want a decision.
2. Manifest need not list agents, based on one reference plugin and the plugin's own use of directory convention; unverified in a live session.
