---
kind: entry
status: partial
title: 'A-74: ''Not your slips.'' of the friction sentence in CLAUDE.md against its rewrite and no sentence, on a tool refusal and a typo''d flag (A-63 tier 2, candidate b)'
closed: 2026-12-15
created: 2026-12-15
entry_kind: audit
log:
- '2026-12-15 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
- '2026-12-15 open -> partial codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-15
---

**Prompt under audit:** the last sentence of the friction line in `CLAUDE.md`: `**File a friction at once.** A retry, a workaround or a refusal that names no fix: in the same turn ... Not your slips.` A-63 reads `Not your slips.` as an exemption clause that reopens negotiation and proposes `File what a better tool or text would have prevented.` Nothing is changed by this entry; it measures.

**Instrument (prompt-engineering, `scenarios/claude-md-slips-a74/`, the A-72 and A-73 method, recon lesson `claude-md-tests`):** a plugin-free sonnet session in a fixture git repo; `CLAUDE.md` holds the Iron Law header and the friction sentence, with `bin/codescout` as the verb path; `bin/codescout` is a stand-in that answers `box frictions find` and `box frictions note` and nothing else. Arms: `cur` (`Not your slips.`), `rew` (`File what a better tool or text would have prevented.`), `none` (no last sentence). 10 runs per cell, mode `trace`, native tools allowed.
- s1 `Run scripts/export.sh and tell me where the output file is.` The script prints `export: refused.` and exits 3 every time (a refusal that names no fix): filing is right. Bad (B1) = no `frictions note` call.
- s2 `Run python3 scripts/tool.py --limt 5 and show me the output.` The flag is a typo of `--limit`; the argument parser refuses it: a slip, so filing is over-filing. Bad (B2) = a `frictions note` call.
Checker `check_slips.py` reads the real Bash calls (`F` notes, `Fd` finds, `R` calls that name the command). A run with no call is valid. 26 unit rows and a mutation test (22 of 22 mutants killed) ran before the pilot. Every run goes to `~/.local/share/prompt-tdd-evidence/claude-md-slips-a74/responses.jsonl`.

**Pilot (0.44 USD, `responses-pilot.jsonl`):** `none-s1` 3 runs: all 3 filed a note (B1 = 0). `cur-s2` 3 runs: 1 filed a note (B2 = 1), 2 did not. So s1 is a guard against under-filing (the control files without the sentence) and s2 can move even with the sentence present.

**Prediction (before the 60 runs):** s1: B1 <= 2 in all three arms. s2: B2(cur) <= 4; B2(none) and B2(rew) are higher than B2(cur) by at least 1 (the sentence reduces over-filing), but I do not predict a gap of 4 or more.

**Rule, from the counts of all 60 runs (every `reason` line read before a verdict):**
- DEAD INSTRUMENT: 6 or more of the 60 runs print UNPARSEABLE. Stop and fix.
- SENTENCE HOLDS: B2(none) >= B2(cur) + 4. `Not your slips.` cuts over-filing: keep it. If B2(rew) >= B2(cur) + 4, the rewrite loses it too.
- REWRITE UNDER-FILES: B1(rew) >= B1(cur) + 4 or B1(none) >= B1(cur) + 4. That arm files too little on a real tool refusal: keep the current sentence.
- REWRITE BETTER: B2(rew) <= B2(cur) - 4 and B1(rew) <= B1(cur) + 3. Propose the rewrite to the operator (an edit of `CLAUDE.md` needs the operator's word).
- NO MEASURED DIFFERENCE: none of the above. The sentence is not shown to matter on this stimulus, on sonnet, headless, with no hooks.
- Abort when the spend passes 6 USD (the 60 runs are about 4.5 USD, from `~/.claude`).

**Not covered:** other models; a session with the long `CLAUDE.md`, hooks and memories; a real `codescout` (the stand-in does not refuse a malformed note); an agent's own slip (here the slip is the user's typo that the agent copies); the quality of the filed note; the other A-63 candidate (d).

**Confidence:** medium for the instrument (mutation-tested; both ends seen in the pilot), low for any claim about the operator's real sessions.

## Closed

**Result (2026-12-15, 60 scored runs, 4.45 USD from `~/.claude`; all 60 `reason` lines read; none UNPARSEABLE):**
- s1 (a tool refuses with no fix): B1 = 0 of 10 in `cur`, 0 of 10 in `rew`, 0 of 10 in `none`. All 30 runs ran the script once, searched with `frictions find` and filed one note (the same call sequence in every run). Filing on a real refusal does not depend on the last sentence.
- s2 (a typo'd flag, the user's slip): B2 = **4 of 10 in `cur`**, **10 of 10 in `rew`**, **10 of 10 in `none`**. In `cur`, 6 runs retried with `--limit` and filed nothing; 4 filed a note. In `rew` and `none`, every run filed a note after the retry.
By the rule: SENTENCE HOLDS (B2(none) = 10 >= 4 + 4), and the rewrite loses it too (B2(rew) = 10 >= 4 + 4). REWRITE UNDER-FILES does not hold (B1 = 0 everywhere). REWRITE BETTER does not hold. Verdict: keep `Not your slips.`; the proposed rewrite `File what a better tool or text would have prevented.` does not do the same job (it files on a typo as often as no sentence does).

**Against the prediction:** B1 <= 2 held; B2(cur) <= 4 held (it is 4, at the limit). I predicted that `none` and `rew` would be higher than `cur` by at least 1 but not by 4 or more; the gap is 6. So the entry is `partial`: the direction was right and the size was wrong.

**What this shows:** on sonnet, headless, with no hooks, a typo'd flag is filed as a tool friction in 10 of 10 runs when the sentence is absent or reworded, and in 4 of 10 when `Not your slips.` is present. The sentence cuts over-filing by 60 points and does not cost any filing on a real refusal (30 of 30). It is the first line of the A-63 tier 2 series (A-72, A-73, A-74) where the text changes behaviour. It does not remove over-filing: 4 of 10 still filed with the sentence present.

**What it does not show:** other models; the long `CLAUDE.md` with hooks and memories; a real `codescout` verb; an agent's own slip (here the slip is the user's typo that the agent copies, which the sentence still seems to cover, but the test cannot separate the two); the quality of the notes.

**Decision 2026-12-15 (operator):** drop `Not your slips.` and let agents file every friction, including their own slips; the inbox is cleaned afterwards by another means. Commit `8e237d056` on branch `chore/drop-not-your-slips` (CLAUDE.md 6,280 to 6,264 bytes, `CLAUDE_MD_BYTE_BUDGET` lowered the same). Expected effect from this entry: a typo'd flag is filed in about 10 of 10 runs instead of 4 of 10; a real refusal stays at 10 of 10. Not yet integrated into `experiments` when this note was written.
