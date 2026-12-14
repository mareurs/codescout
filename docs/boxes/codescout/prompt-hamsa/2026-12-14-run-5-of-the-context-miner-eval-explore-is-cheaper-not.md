---
kind: entry
status: open
title: 'Run 5 of the context-miner eval: Explore is cheaper, not better; H3 is a question gap'
created: 2026-12-14
entry_kind: audit
log:
- '2026-12-14 open created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
status_since: 2026-12-14
---

**Symptom:** Run 5 of the context-miner eval (probe `2026-12-14-how-does-the-context-miner-do-on-hard-questions-superseded`, 12 sealed questions, 4 arms, one run each) was read as "Explore on Haiku did better". Corrected grade: answers right H0 10, H 11, S 10, E 9 of 12. E is not better on answers. E is cheaper: 14.6 calls per run against 18.4 to 23.0, and 3.62 M tokens against 3.76 to 4.47 M (cache reads included, no price).

**Prompt under audit:** the context-miner agent description (claude-plugins `codescout-companion/agents/context-miner.md`), the guide `src/prompts/guides/context-miner.md`, and the `Explore` prompt of arm E (answer-shape text plus the size line, in the user message).

**Read-as-stranger gap:**
- H3 was missed by all four arms in the same way. All four read "what happens to a server still importing" as the client and breaker timers in `src/lsp`; the sealed truth wants the `references` tool's plain warning. This is a gap in the question, not in a prompt: one reading was available to every arm.
- M3 was missed by H0 and E and found by H and S (the ADR key was named in Known). `box find` was used in 7 of 12 H0 runs, 10 of 12 E runs, 7 of 12 H runs and 9 of 12 S runs, so the use of `box find` does not explain it. One item: no mechanism was found.
- T3 (scope) was missed by E and S, not by H and H0. The scope sentence `This project only` is in the miner description; E has no such sentence. S had it and still named the file: one run, no explanation.

**Decoration to cut:** none shown by this run. The recon line (arms H, S) did not lower the answer rate (H 11 against H0 10) and cost one call and the skill body per run. Its effect is not separable from noise at N = 12.

**Contract missing:** E and the miner share the same output shape. The miner has an escape hatch (`Not searched / empty`) and a scope rule; E has no scope rule.

**Placement defects:** none observed. 7 of the 48 first dispatches (H0 at deep) carried a size line the registered prompt does not have; this was a dispatch defect, not a prompt defect, and was re-run.

**Eval status:** present (n = 12 per arm, one run per item, human grade against a sealed truth; no repeats, so run-to-run noise is unknown). One truth (H3) is too narrow for the question as asked.

**Recommended next move:** repeat run 5 with 3 runs per item and arm (H0, H, E) after rewording H3 so the question names the tool (`references`), then compare answers and cost. Do not change the agent description or the guide before that.

**Prediction:** with 3 repeats, the answer totals of H0, H and E stay within 2 of one another per 12 and E stays the cheapest arm by calls. If E ends 2 or more above the miner arms on answers, the miner's added context (hook payload, guide) costs accuracy and the next move is a cut of that payload.

**Confidence:** low for any ranking of arms (N = 12, one run each); medium that E is not better on answers.

**Outcome:**
