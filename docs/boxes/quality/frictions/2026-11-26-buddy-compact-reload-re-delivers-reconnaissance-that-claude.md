---
kind: entry
status: inbox
title: buddy compact reload re-delivers reconnaissance that Claude Code already re-attached in invoked_skills
tags:
- buddy
- compaction
- context-pollution
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: low
status_since: 2026-11-26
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

**Unverified:** that the ledger of the current sid is complete at the moment the hook runs; whether Claude Code sends transcript_path on SessionStart (no raw event is captured in the repo; buddy reads only timestamp, session_id, source, agent_id, cwd).

**Worth keeping:** a plugin hook that copies a skill body duplicates Claude Code's own carry-forward; check the carrier before adding a reload.
