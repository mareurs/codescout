---
kind: entry
status: done
title: Spec asserted per-arm tool denial the harness cannot do, and the existing precedent is unenforced
closed: 2026-08-24
created: 2026-08-23
entry_kind: friction
status_since: 2026-08-23
archived: 2026-12-01
---

## F-7 — Spec asserted per-arm tool denial the harness cannot do, and the existing precedent is unenforced

**Valid:** conditional — until a tool-restriction passthrough lands in `SessionConfig`
**Status:** open
**Severity:** high

**When:** 2026-08-23, pre-plan reconnaissance for the hidden-information eval spec
(`556cc34167321863`, committed `f4d3d7b2`), before writing any implementation plan.

**Expected (spec § 2):** the `hidden-cs` arm runs "codescout MCP only; native
`Read`/`Grep`/`Glob` denied". Written as if the harness supports per-arm tool
restriction.

**Got (scouted reality):** it does not. `grep` for
`allowed_tools|disallowed_tools|allowedTools|permission_mode|deny` across
`prompt-engineering/src/**/*.py` and every scenario YAML returns **four** hits, all
`permission_mode` — `src/prompt_tdd/adapters/claude_code.py:51` (default
`"bypassPermissions"`), `:174` and `:361` (the two subprocess arg builders), and
`src/prompt_tdd/cli.py:69` (the loader). `permission_mode` governs *prompting*, not
tool availability. `~/.prompt-tdd/profiles/plugin-free/settings.json` is `{}`, so no
deny rules there either.

**The capability exists one layer down.** Claude Code 2.1.241 offers three flags the
harness never passes:

- `--disallowedTools, --disallowed-tools <tools...>` — deny-list, pattern syntax
  (`"Bash(git *) Edit"`)
- `--allowedTools, --allowed-tools <tools...>` — allow-list, same syntax
- `--tools <tools...>` — "the list of available tools **from the built-in set**;
  `""` disables all tools, `"default"` uses all"

So the fix is a passthrough, not a redesign: a `tools` / `disallowed_tools` field on
`SessionConfig`, read in `cli.py:69`, emitted at `claude_code.py:174` and `:361`.
Four sites, mirroring exactly how `permission_mode` is already threaded.

**Probable cause:** the spec was written from the eval's requirements without
scouting the runtime's capability surface. The arm definition named a behaviour;
nobody checked the harness could produce it.

**Why severity is high, not med.** The likely failure is not a stall. Every existing
arm in `scenarios/surface-budget/` already restricts tools by **prompt instruction**
— the smoke scenario's message reads "Do not use Bash, Read, Grep, Glob, Edit or
Write." An implementer hitting the gap would most plausibly follow that precedent,
and `hidden-cs` would then be enforced only by asking nicely. Any run where the model
reaches for `Read` anyway silently contaminates the arm, and **nothing in the
currently-specified metrics would reveal it** — the spec scores recall, precision and
tokens, none of which notice which tools produced the answer. That is a silent path
from a soft constraint to a wrong headline finding about whether codescout helps.

**Mitigation available today, and it should be in the spec regardless of the
passthrough:** `surface_lib.collect_facts()` already records `tool_names` per run.
A checker veto — fail any `hidden-cs` run that used a native file tool, as its own
class — mirrors the existing `no-mcp-tool-used` veto in `check_nullctl.py` and turns
silent contamination into a loud, countable failure. Enforcement and detection are
independent; ship the detection even after the passthrough lands, because a
passthrough that silently stops working looks exactly like compliance.

**Unverified:** whether `--tools ""` leaves MCP tools intact. The help says "from the
built-in set", which implies MCP tools are out of its scope, but that is read off a
help string, not measured. `--disallowedTools` with an explicit list avoids depending
on the distinction and is the safer choice until someone measures it.

**Fix idea / Pointer:** spec § 2 updated in the same session to name the real
mechanism and add the veto. Harness passthrough is a prerequisite task for the
implementation plan, not part of the eval itself.


**FIXED 2026-08-24.** Shipped as Task 1 of the hidden-information eval plan, in
`prompt-engineering` on `master`. `SessionConfig.disallowed_tools: str` plus a module-level
`_tool_flags(session) -> list[str]`, threaded through **both** `claude -p` arg builders and
the YAML loader.

| commit | patch-id | what |
|---|---|---|
| `772fecd` | `b0838894162ffc1abbc214fc5467c13ed339ea18` | the passthrough |
| `2c607f4` | `107d0992539cf480f1cd38dca08a5eade79d3bab` | regression cover for the three wiring lines |

The second commit is the load-bearing half. The first review found that deleting any one of
the three wiring lines left the entire new test file green — the helper was well tested and
the helper is not what can silently vanish. Cover now asserts flag **and values together**
positionally, across both the single-turn and multi-turn paths, because `_evaluate_handler`
returns via `_run_history_turns` before its own `cmd` reaches `subprocess.run`, so a
history-only test exercises one call site twice and the other not at all.

Probed against the real CLI before relying on it: with `--strict-mcp-config` and
`--permission-mode bypassPermissions`, the deny-list genuinely leaves the model with no
file-reading tool. **Without** `--strict-mcp-config` the model reads the file through a
connected MCP server — `--disallowedTools` denies native tools, not MCP ones, so it is not a
no-file-access switch on its own. That fact is now OP-12 in `prompt-engineering`'s
`docs/trackers/prompt-tdd-operating-guide.md`.

**Index row:** | F-7 | Spec asserted per-arm tool denial the harness cannot do | fixed |
