---
kind: entry
status: live
title: 'Agentic Harness Engineering: an evolved harness beats Codex CLI on Terminal-Bench 2'
benchmark: Terminal-Bench 2, SWE-bench Verified
created: 2026-12-05
entry_kind: finding
evidence: primary
harnesses:
- AHE
- Codex CLI
log:
- '2026-12-05 live created codescout:2949336f-b74a-4446-860a-29e1bd819b72'
retrieved: 2026-12-05
source: https://arxiv.org/abs/2604.25850
status_since: 2026-12-05
---

**Valid:** dated 2026-11-22

**Claim:** Lin et al., arXiv 2604.25850 (v1 2026-04-28, v5 2026-11-22). A closed loop edits harness components (tools, middleware, long-term memory, system prompt) and checks each edit's stated prediction against the next round.

**Numbers:**
- Terminal-Bench 2 pass@1: 69.7 % (seed) to 77.0 % after ten iterations, against the human-designed Codex CLI at 71.9 %.
- The 2605.23950 paper names the model as GPT-5.4 (high); the AHE abstract does not name it.
- Cross-model transfer on Terminal-Bench 2: +5.1 to +10.1 pp across three other model families.
- SWE-bench Verified with the frozen harness: tops aggregate success at 12 % fewer tokens than the seed. The abstract gives no pass@1 numbers. The 2609.00006 study cites 71.9 % on SWE-bench Verified from a bash-only seed.
- Ablations put the gain in tools, middleware and long-term memory, not in the system prompt.

**Caveats:** Only the abstract page was read; the seed harness is not named there. Read on 2026-12-05 through WebFetch, which summarises the page with a small model; the numbers are single-source and were not re-measured by us.

**For codescout:** The gain sat in tools and middleware, not in prose. That fits a tool server: better tools transfer across models, prompt text did not.
