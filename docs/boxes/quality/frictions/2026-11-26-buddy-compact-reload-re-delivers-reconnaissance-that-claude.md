---
kind: entry
status: wontfix
title: buddy compact reload re-delivers reconnaissance that Claude Code already re-attached in invoked_skills
tags:
- buddy
- compaction
- context-pollution
closed: 2026-11-28
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
- '2026-11-28 inbox -> wontfix codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: low
status_since: 2026-11-28
tool: SessionStart:compact hook
---

**What happened:** After a compaction, Claude Code attaches an `invoked_skills` record that holds the full body of recent Skill-tool skills (here `codescout-companion:reconnaissance`, 12,534 chars). The buddy SessionStart:compact hook then writes the same body (12,443 or 12,561 bytes) to `.buddy/<sid>/reload-payload-compact.md` and tells the model to `Read` it before an arrival line.

**Measured (compactions since 2026-11-24, transcripts of the four profiles):**
- `~/.claude`: 47 compactions; 24 carry reconnaissance in invoked_skills; 20 of those also get the buddy reload; 23 get the buddy reload only (no invoked_skills copy).
- `~/.claude-kat` + `~/.claude-stef`: 24 rows (19 distinct events); 17 carry it in invoked_skills; about 10 also get the reload.
- Never truncated: the invoked_skills copy is always complete (12,534 chars; 13,743 in the stef plugin version).
- The model reads the payload file late (47 to 58 rows after the boundary) or never: kat+stef 9 of 24 rows, 6 of them doubled. The pointer text (1 to 4 KB) is paid on every compaction; the 12.5 KB body only when read.
- Claude Code carries invoked skills across successive compactions, oldest dropped first (session e92f6828 kept 8 skills over 6 compactions, then dropped brainstorming). Before about 2026-11-24 the attachment did not exist (session 0bed4486 shows none at its three compactions on 11-23), so the reload was then the only carrier.

**Do not remove the reload unconditionally:** where reconnaissance is absent from invoked_skills the reload is the only copy.

**Candidate rule (tested):** skip the reload when the ledger `.buddy/<current sid>/loaded_skills.json` lists reconnaissance. Agreement with invoked_skills: 35 of 36 events. The one miss is 0bed4486 (invoked before the attachment existed). Do NOT use the previous sid for this (see the prev_sid friction): its ledger agrees in only 19 of 30.

**Verified later in the session (supersedes the candidate rule above):**
- Claude Code 2.1.332 sends `session_id`, `transcript_path`, `cwd`, `hook_event_name` and `source` on SessionStart, for startup, resume and compact (probe: a `claude -p` session with a hook that dumped stdin; on `/compact` the event carried the same session id and a matching transcript_path). Buddy reads none of transcript_path there.
- Ledger at hook time (the ledger is scanned only on UserPromptSubmit): buddy's own scan_transcript run on each transcript cut at the last user prompt before the boundary gives 35 of 36 events in agreement with invoked_skills (auto 24 of 25, manual 11 of 11). The one miss is 0bed4486, whose reconnaissance call predates the attachment.
- The ledger rule is still UNSAFE in principle: Claude Code drops old skills over its cap while the ledger keeps them. Observed: in 7 of 36 events at least one ledger skill is absent from invoked_skills (brainstorming dropped in e92f6828 over 3 events; coordinating-sessions in ef7129b4 over 3 events, cause unknown). Reconnaissance was never dropped in this window, but it can be.
- Safer fix: let the model decide where the truth is visible. Keep the pointer and change its instruction to "Read the file only if the reconnaissance skill body is not already in your context (for example in the invoked skills above)". No ledger, no transcript parsing; the 12.5 KB body is then paid only when it is really missing.

**Worth keeping:** a plugin hook that copies a skill body duplicates Claude Code's own carry-forward; check the carrier before adding a reload.

**Fix landed (not yet verified live):** claude-plugins:917a815 (patch-id 2cea81f63487) — the spilled pointer now orders the Read only when the skill instructions are not already in context. Verify on the first compaction after the buddy plugin is released: the model should skip the Read when invoked_skills holds reconnaissance, and make it when it does not. Not changed: the arrival-line instruction still treats reconnaissance as a persona (`The Debugging Yeti arrives`); and a payload under INLINE_CAP would still be inlined unconditionally.

## Closed

claude-plugins 917a815 on main: the compact-reload pointer in buddy/scripts/reload.py:330-332 orders the Read only if the skill is not already in context. 2a06a8b makes a reloaded skill get a plain line, not a persona arrival. Live effect not yet observed, and the pointer text is still paid on every compaction.
