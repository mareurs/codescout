---
kind: entry
status: open
title: 'A-74: ''Not your slips.'' of the friction sentence in CLAUDE.md against its rewrite and no sentence, on a tool refusal and a typo''d flag (A-63 tier 2, candidate b)'
created: 2026-12-15
entry_kind: audit
log:
- '2026-12-15 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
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
