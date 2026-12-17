---
kind: entry
status: done
title: A staged CLAUDE.md slim-down was proposed as new work; the file was already cut 70% once and regrew 6.3× because three promotion paths end in it
closed: 2026-12-17
created: 2026-10-02
entry_kind: friction
log:
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-14 — A staged CLAUDE.md slim-down was proposed as new work; the file was already cut 70% once and regrew 6.3× because three promotion paths end in it

**Valid:** dated 2026-10-02

**Observed:** I opened a staged "slim CLAUDE.md" brainstorm (78,918 B / 846 lines) as a first-time exercise. Semantic search for a tracker home surfaced `prompt-hamsa-audit-log:A-2`: the same file was cut 42,175 B → 12,535 B (−70%, 677 → 184 lines) on 2026-06-21 (commit `b603d86f`, an ancestor of HEAD) and measured HELD on 2026-07-07 — 0 dead-name calls in 4,743 post-cut codescout calls, relocated rules still followed. Since that cut, 103 commits touched the file: 93 grew it (+93,133 B gross), 10 shrank it (−26,750 B), net 12,535 → 78,918 B (6.3×). 40 commits of ≥1000 B account for 70,073 B; the five largest jumps are all lessons promoted into the file on 2026-08-31 / 2026-09-01.

Derivation: `git log --reverse b603d86f..HEAD -- CLAUDE.md`, then `git cat-file -s <sha>:CLAUDE.md` per commit, delta against the previous commit's size.

**Mechanism:** `docs/TAXONOMY.md` names CLAUDE.md as the promotion destination in three ledgers — W-N ("CLAUDE.md / ADR / skill SKILL.md after 2+ confirming datapoints"), OB-N ("a CLAUDE.md rule once two or more classes share one mechanism shape"), IC-N ("`CLAUDE.md` for codescout-specific discipline"). That is a sink with no budget, fed by three producers, and the sink is a prompt injected into every session.

**Expected vs reality:** I treated Stages 1–3 (remove noise, relocate history, shrink the gate) as untested design and Stage 4 (stop regrowth) as an afterthought. Reality inverts that: the relocation is a repeat of a cut already shown safe, and the part never solved is regrowth — so the promotion destination and a size budget are the load-bearing stage.

**Cost:** none paid; caught before any edit. Secondary gap from the same scout: my count of tests pinning the file missed `tests/doc_tool_refs.rs`, whose `present_tense_surfaces()` lists CLAUDE.md. I found the other readers by grepping for read calls; this reader goes through a surface list, so a grep for the read call cannot see it. Deletion-only edits are monotone-safe against it; rewrites are not.


**Outcome (2026-10-02) — mitigated, not closed.** Stage 1 `c81bea9c` (patch-id `886f1ff9915998d36b7a4cf1a2ed053b11ca5e7c`) cut the file 78,918 → 75,969 B. The regrowth guard `1568b777` (patch-id `e109033f643f98c727bdb32b7cce0835b971595c`) redirects the three promotion paths to `docs/conventions/<topic>.md`, adds `CLAUDE.md` § *What belongs in this file*, and adds `claude_md_stays_within_its_byte_budget` at 76,800 B. Gate green (FMT/CLIPPY/LEAN/DEFAULT all 0); the new tests ran in both lanes.

The guard was mutation-probed per site. A first design passed a length into the verdict from the live test, and hollowing that call to `0` SURVIVED; moving the measurement inside the verdict fixed it, and the six mutations re-run against the new design are all killed.

**Progress (2026-10-03):** Peer Session `1a44326b` (patch-id `5c40cb41e79cb83eedc1063cf895dbe1fc5bc45b`), Testing Discipline `b0c6d56d` (patch-id `654501753ca91cac0133bdf281d43e8eafaa998a`) and Observer Blindness `93bcb24f` (patch-id `80915db555461c376d41568e7cf7c723d04b3330`) moved their long forms to `docs/conventions/` and left compact stubs, taking `CLAUDE.md` from 75,969 B to 64,083 B with the budget lowered to 64,100 B. Each stub was assembled from selected original sentences, asserted verbatim, and the full text sits unchanged on the new page. Parsers Over a Namespace was assessed and left whole: it is rule text that code cites, and its only history is a 391 B narrative. Docs `0d282a94` (patch-id `91d0d54636f6065b6c687b99492f5bd143a20d5e`) took the file to 63,027 B with the budget at 63,100 B. It dropped index entries that restated their own target pages, and corrected the `.codescout/system-prompt.md` entry, which still called that file ungated three weeks after `prompt_surfaces_reference_only_real_tools` began reading it. The README side of that drift is filed, not fixed, as `docs/issues/archive/2026-10-03-prompts-readme-says-the-tool-name-gate-reads-three-surfaces.md` (`f989d761`). Bug Tracking `17e4fa47` (patch-id `514e37ddfe387cd8acfcccde007a04bcaff4655d`) became a one-line pointer to `docs/issues/_TEMPLATE.md`, which already held the procedure, taking the file to 58,682 B with the budget at 58,700 B; nothing was copied into the template (the `conventions` memory's own stale copy became the same pointer, `a95f047d`). Git Workflow `dabe3105` (patch-id `7136ea8e7db49943afc482e2fb90e0857970a96e`) became a pointer to `docs/RELEASE.md` and the shared-checkout commit sequence, taking the file to 54,236 B with the budget at 54,300 B. Its two rules found nowhere else were dropped by operator decision; one was the recorded mitigation for two bugs, which went back to `open` in the same commit. Session Intelligence Trackers `2edf6486` (patch-id `ea39d47d480c8a44b6343ecb9e6f7f5b5b2788c0`) became a pointer to `docs/TAXONOMY.md` and the tracker guides, taking the file to 48,651 B with the budget at 48,700 B; a live-file test that needed `CLAUDE.md` to contain a `###` heading lost that assertion to the synthetic test already covering it. The gate section `34de16a0` (patch-id `f26664995808a878d54b2419402d07a121c888a7`) became its pinned sentence plus pointers, and what a green gate does not cover is now printed by `scripts/gate.sh` on every run, pinned by `gate_script_prints_what_green_does_not_cover`; that took the file to 33,646 B with the budget at 33,700 B. Every section has now been processed. A second pass under the operator's pointer-only rule, `04cc6f63` (patch-id `d62b8516cf531f7659b349672af90e2cc21dc0fa`), reduced every remaining section to a pointer at the page holding its text, taking the file to 5,589 B / 68 lines with the budget at 5,600 B. **Residual that no test can close:** a raised budget constant passes every check and shows only as a one-line diff.

**Index row:** | F-14 | 2026-10-02 | med | prompt-surface | mitigated | **Staged CLAUDE.md slim proposed as new; it was already cut 70% once (`b603d86f`) and regrew 6.3× because three promotion paths end in it** — the regrowth guard is the load-bearing stage, not the last one |

## Closed

Swept 2026-12-17 (D16). Commits c81bea9c, 1568b777 and 04cc6f63 landed. CLAUDE_MD_BYTE_BUDGET = 6_054 (src/prompts/mod.rs:3655) with the test claude_md_stays_within_its_byte_budget.
