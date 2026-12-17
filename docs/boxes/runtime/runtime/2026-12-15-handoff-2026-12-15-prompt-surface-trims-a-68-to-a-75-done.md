---
kind: entry
status: open
title: 'Handoff 2026-12-15: prompt-surface trims A-68 to A-75 done; what waits, in order'
created: 2026-12-15
entry_kind: note
log:
- '2026-12-15 open created codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
status_since: 2026-12-15
---

**State at close (2026-12-15):** `experiments` is at `d9508a39f`, 7,175 commits ahead of `origin/experiments`; NOTHING is pushed (codescout, `~/work/claude/prompt-engineering` main, external consumer main, claude-plugins main: the operator's word per push; `release.sh` of claude-plugins pushes, so the same). `~/.cargo/bin/codescout` is `a42b425bf` (built 07:26 local by the operator with `rb.sh`): it serves the prompt without Iron Laws 1, 4 and 5. Do not run `rb.sh` or `release.sh` unless the operator says.

**Done this session (all merged into `experiments`, gate green):**
- A-68 (law 1 out of the served slice), A-69 (laws 4 and 5 out). Served list now holds laws 2, 3, 6 (1,029 B). The `IL-n` labels stay in code.
- Real-MCP A/B of the served prompt, two binaries off one tree: A-70 (60 runs) and A-71 (40 runs): no cost seen; law 1 does not bind when served (old 10/10 bad, new 9/10); law 4 untested (the stimulus could not fail). Recipe: `prompt-engineering/scenarios/ab-laws-a70/README.md`, recon lesson `prompt-tests-test-an-unmerged-prompt-change-with-two`.
- A-63 tier 2, four tests of lines of `CLAUDE.md` (plugin-free sonnet, a fixture `CLAUDE.md` with three or four arms, 10 runs per cell, scored from the real calls; recon lesson `claude-md-tests`): A-72 worktree exemption (no cost, kept), A-73 role line (no difference; line DROPPED, `4570abad6`), A-74 `Not your slips.` (cut over-filing 4/10 against 10/10; DROPPED at the operator's request, `5159830cb`), A-75 rules 3 and 7 (each alone is enough; both kept by decision).
- The rules of the IRON LAW block of `CLAUDE.md` are now lettered A to G (`3883d7b6a`); the served Iron Laws keep digits 1 to 6. Map: `docs/conventions/what-codescout-owes-an-agent.md`.
- `CLAUDE.md` is 6,054 B; `CLAUDE_MD_BYTE_BUDGET` is 6,054 (a ratchet: lower it in the same commit as a cut; never raise it).

**Waits, with the date and the command:**
1. Field measure of A-68 and A-69: window opens with `a42b425bf`; use `--since 2026-12-16`; first verdict 2026-12-30 or later (14 days; 1,000 source-read calls for A-68, 100 markdown reads for A-69). `python3 -I scripts/probe_law1_field_use.py --since 2026-12-16` and `python3 -I scripts/probe_law45_field_use.py --since 2026-12-16`; apply the restore rules written in the two entries (A-68: restore iff whole-read share >= 6% or symbols share <= 15%; A-69: restore iff `read force` share >= 55% or native Read >= 45% of md reads). State the confound: `8ba5da906` (shell reads deliver anchored context) ships in the same window.
2. A-57 re-measure, due 2026-12-28.
3. A-63 tier 1 prediction (pointer use by session, 14 days, 40 sessions): `python3 -I scripts/probe_claude_md_pointer_use.py`. CONFOUND: today's cuts of `CLAUDE.md` (role line, `Not your slips.`, the A-G labels) fall in the same window; say so in the read.
4. Handover questions of the operator, unanswered: Q1 and Q4 (placement of D1 and D5), Q5 (a `CLAUDE.md` persona line; the role line is now gone, so Q5 may be moot), Q6 (D2 positive-framing test).
5. A-75 lead: rules 3 and 7 overlap. A confirmation needs a pre-registered second design request (a filter or a listing format, `cur` against one rule removed), about 3 USD from `~/.claude`.
6. A-74 caveat: the typo in the stimulus was the user's, not the agent's own slip; a stimulus where the agent errs alone is not built.
7. Law 4 (markdown read by heading) has no test that could fail: a stimulus where a whole read would cost 20 KB or more with no heading help is not built.

**How to run an eval (rules that cost time this session):** `check claude auth status` first (the external consumer account `~/.claude` pays, OP-11). `cd ~/work/claude/prompt-engineering && .venv/bin/prompt-tdd run --config scenarios/<dir>/prompt_tdd.yaml <cell>`: ONE cell per call, loop over cells in one background command. A relative cell path resolves against the config's directory. Each checker must be executable and append every run to `~/.local/share/prompt-tdd-evidence/<scenario>/responses.jsonl`. Pilot the NO-TEXT arm first; if it does not fail, register that as an allowed outcome before the full run. About 0.07 USD per run. Binaries for the A/B: `~/.cache/codescout-ab/old/codescout` and `new/codescout` (machine-local; rebuild from tree `5665f3519`, with the law text restored from `23f9a0d79` in `old`).

**Not mine, do not touch:** untracked files under `docs/boxes/quality/frictions/` and `docs/boxes/quality/probes/files/` in the main checkout; uncommitted work of others in `~/work/claude/prompt-engineering` (`src/prompt_tdd/cli.py`, `adapters/anthropic_mcp.py`, `.gitignore`, `scenarios/background-wait/`): commit only named paths of your own.

**Rules in force:** commit own finished work at once, push only when asked; merging into `experiments` needs the operator's word each time; rebase, `git cherry -v`, the full gate, `git merge --ff-only`, then `scripts/worktree-remove.sh` and `git branch -d`; stage named paths only; work for a branch goes in a worktree under `.worktrees/`.
