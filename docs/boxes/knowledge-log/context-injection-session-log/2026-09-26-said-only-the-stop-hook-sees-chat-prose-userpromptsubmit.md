---
kind: entry
status: dropped
title: Said only the Stop hook sees chat prose; UserPromptSubmit already carries transcript_path and a sibling plugin tail-reads it
closed: 2026-12-17
created: 2026-09-26
entry_kind: friction
log:
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-14 — Said only the Stop hook sees chat prose; UserPromptSubmit already carries transcript_path and a sibling plugin tail-reads it

**Observed:** 2026-09-26, assessing the operator-endorsed "System 2 can direct System 1" extension in `docs/research/2026-09-26-codex-three-role-intervention.md` (§ *Agreed extension*, then untracked).

**When:** deciding which surface could observe an agent's chat-prose claim (the extension's own example: *"there are no callers"* after a text search), in order to put a scope question to the operator.

**Expected:** what I told the operator in the preceding turn — chat prose is visible **only** to the companion `Stop` hook, and only at turn end — so the question offered a dichotomy: bring the companion plugin (its Stop hook) into the design, or keep to what the codescout server sees.

**Got:**
- `transcript_path` over the companion's `hooks/*.mjs` in the claude-plugins repo: **0 matches**. Positive control over the same path and glob, `permissionDecision|additionalContext`: 20 matches in 9 files, so the zero is a reading of those files, not an unreachable path. **No companion hook, the Stop hook included, reads the transcript today.**
- Over the whole claude-plugins repo, `transcript_path` appears in 9 files. The session-bridge plugin's SessionStart hook documents its stdin as `session_id, cwd, transcript_path, hook_event_name`. The buddy plugin's scripts/skill_ledger.py (`scan_from_event`) reads `transcript_path` from a **UserPromptSubmit** event and tail-reads the transcript JSONL from a saved byte offset, parsing assistant `tool_use` entries.
- So an in-tree precedent already reads the agent's prior output **at the start of the next turn** — the boundary phase 2 injected at (`docs/evals/rule-injection-timing-preregistration.md` § *Arms*: the boundary before the violating turn, `<system-reminder>` carrier).

**Probable cause:** the hook surface was stated from `docs/architecture/companion-plugin.md` § *Full hook inventory*, whose rows say what each hook **does** and never what its event **carries**; no hook input was read.

**Workaround:** corrected to the operator in the same session. No design document carries the wrong claim.

**Still unverified:** whether PreToolUse input carries `transcript_path` (no in-tree reader of it found), and the latency of a read-then-inject on UserPromptSubmit.

**Severity:** med — no code written, but it mis-framed a scope decision the operator was asked to make, and pointed the design at a turn-end surface instead of the turn-start one that phase 2 actually measured.

**Status:** mitigated

**Valid:** dated 2026-09-26

**Rests on:** a checkable fact that is about to become a recommendation is read at its source in the same session — here, a hook event's input, not an inventory's description of the hook.

**Fix idea / Pointer:** if the design adopts prose observation, the candidate surface is a UserPromptSubmit hook reading the transcript tail (precedent: the buddy plugin's skill ledger), injecting at the next turn's start. That surface is in the claude-plugins repo, so taking it in is the operator's scope decision.

---

**Index row:** | F-14 | 2026-09-26 | med | architectural | mitigated | Said only the Stop hook sees chat prose; UserPromptSubmit already carries transcript_path and a sibling plugin tail-reads it |

## Closed

Swept 2026-12-17 (D16). A same-day correction of a spoken claim; no design carries it and no hook reads transcript_path today. Whether to build the fix idea is a scope decision nobody owns.
