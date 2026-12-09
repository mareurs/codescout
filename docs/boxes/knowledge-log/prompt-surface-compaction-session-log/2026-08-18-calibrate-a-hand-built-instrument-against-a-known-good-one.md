---
kind: entry
status: done
title: Calibrate a hand-built instrument against a known-good one before believing any number it produces
closed: 2026-08-19
created: 2026-08-18
entry_kind: win
status_since: 2026-08-18
archived: 2026-12-01
---

## W-4 — Calibrate a hand-built instrument against a known-good one before believing any number it produces

**Observed:** 2026-08-19, sizing the payoff of the content-addressed-identity proposal
([[capability-proposals:CAP-8]]) across 10 repos in 2 umbrellas.

**Pattern:** When you build an ad-hoc measuring instrument (a script, a regex, a walk) and
a **known-good** instrument already covers part of the same population, run both on the
overlap and compare *before* extending yours to the part it does not cover. A ratio near 1
licenses the extension; a large ratio localises what you got wrong.

**Counterfactual:** My scan reported codescout at 7261 ambiguous citations against
`link_scan`'s 423 — **17×**. Every intermediate number I had produced up to that point was
wrong, and none of them looked wrong. Six distinct instrument defects, each found only by
checking:

1. `.claude/worktrees/` not excluded — **80% of codescout's 6858 markdown files were 5–6
   copies of the same content**. This alone accounted for most of the gap.
2. The noise-prefix regex included single-letter prefixes (`T-`, `M-`, `N-`), which ate
   *genuine* ledger tokens. "9% noise" was really **1%**.
3. Self-references counted as breakage — **35% of all mentions**. `link_scan` has a test
   named `self_citation_wins_even_with_other_definers`; a file citing its own entry
   resolves fine.
4. Fenced code blocks not stripped, so quoted examples counted as citations.
5. The archived-loses-to-active tie-break unmodelled, overstating ambiguity.
6. In the *fix* for a stale count, I nearly wrote 16 where recounting gave **17** — and the
   recount also revealed my checking regex had false negatives (`S-NN` and `HY-10` do not
   match a `PREFIX-N` pattern).

After the fixes: self-cites 1.27×, dangling 1.19×, ambiguous 1.73×. **Two of three
converging is what licensed reporting the third** — a uniform 5× gap would have meant a
population mismatch, but two matching while one stays high localises the residual to
something specific (link_scan's dangling is prefix-gated to declared ledgers, and it scans
1072 catalogued artifacts rather than the filesystem).

**Confirming data points:**

1. This session — six defects, zero found by re-reading the script, all six by comparing
   its output to something independent.
2. The `git patch-id` rebase-invariance test: the first run silently did nothing because
   `git cherry-pick` has no `-q` flag, and `exit_code` was **0** because the last command in
   the chain succeeded. The result — "patch-id ALSO CHANGED" — was a broken instrument, not
   a finding, and would have killed a correct design.

**Impact:** high — every one of these produced a *number*, never an error. A wrong number
is publishable, citable, and compounds: it becomes the denominator of the next decision.

**Promote-when:** a third work stream where a hand-built measurement diverged from a
known-good instrument on the overlap. At 3, promote to `CLAUDE.md` next to the
mutation-apply discipline — the three are one rule: **a green bar, a measurement, and a
tool's output all need an independent check before they carry weight.** Pairs with
`prompt-surface-compaction-session-log:W-3` (name the substrate before quoting the verdict);
that one is about *which world* was measured, this one about *whether the ruler is straight*.

3. **Recurrence the same day, 2026-08-19 — and the important one, because knowing the rule
   did not prevent it.** Investigating the rendezvous defect, the slot directory was listed
   with `ls -la … | head -10` and the **cap was reported as the population**: "7 slots, 3
   repos". There are 9, and one of the two the cap hid carried the very `hook_at` stamp
   whose universal absence the finding asserted. The claim "every slot is unstamped" was
   published on truncated output, and only the operator asking *"but the rendezvous is
   present here, right?"* falsified it.

   That error was committed **while writing the bug file that cites this entry**. So the
   datapoint is not another instance of the failure — it is evidence about the *remedy*:
   holding the rule in mind is not the control. The control is a habit at the call site,
   because `head`/`limit`/`take` is where the instrument gets shortened, and nothing about
   that line looks like a measurement decision. Codescout's own tools already model the fix
   — `grep` says "a floor, not a count" when it caps — which is exactly the discipline a
   hand-rolled `| head` skips.

**Fourth datapoint (2026-08-19, evening).** Same failure, sharpest instance yet: spot-checked
**8** of 42 undefined `PV-N` tokens, found 5 with occurrences, and wrote "at least five
undefined entries are cited" into [[knowledge-log-prompt-surface-compaction-session-log:W-11]]. Five is the *sample's* count. The shipped check,
reading the whole corpus, returned **33**. The instance matters because of where it
happened — inside a correction to [[knowledge-log-prompt-surface-compaction-session-log:W-11]], in an entry that already documents the same trap
twice, written by an agent who had just quoted the rule. Holding the rule in mind is
demonstrably not the control; the control is refusing to state a count that a `head`, a
`limit`, or a hand-picked sample produced. Three hand-measurements of one question gave
three different answers before the tool gave the fourth.

**Datapoints 5, 6 and 7 (2026-08-19, evening) — all three AFTER this entry was written,
validated, and quoted.** (5) `grep -c patch-id` reported 7 unanchored records; the
structured predicate found 9, because two files mention patch-ids in prose and one of those
two is the bug file whose SUBJECT is patch-ids. (6) `grep -c 'SHA'` counted the WORD, so the
three heaviest decoy carriers scored zero and were never opened — "three" where the
population held eight. The filter selected *against* the population it was characterising.
(7) `commit_like_hashes` paired backticks across the whole file, and one stray backtick
inside a fenced `grep` pattern voided every hash after it — "7 of 9" where the answer is
8 of 9.

**Promoted 2026-08-19 to all three CLAUDE.md profiles** as *"Measurement — Never State a
Count Your Instrument Did Not Measure"*. The promotion criterion ("at 3, promote to
CLAUDE.md") had fired at datapoint 3 and sat unharvested for a day while the failure
recurred three more times; measured at promotion time, `calibrat|instrument|measurement|sampl`
returned **0 across all three files**. Two of the three profiles were also missing the
Mutation-apply block entirely — this session ran on one of them, and applied mutation
discipline only because codescout's project-instructions path happens to point at the third
profile's copy. All three are now byte-identical (`md5 08f0ef6cb534`).

The promoted wording moves the control from the measurement step to the **publication**
step, because this entry's own evidence is that the measurement step is where it is not
noticed: running a command *feels* like verification, so Conclude Last's "open the artifact
or run the command" never fires — the command ran, it just measured the wrong thing.

**Status:** promoted-to-permanent-docs — 7 datapoints, all 2026-08-18/19, each with the
wrong answer available and plausible. Datapoints 3, 5, 6 and 7 all post-date the entry and
refute the "just remember it" reading of it. See [[F-7]] for the meta-failure the
unharvested criterion belongs to.

**Promoted-to:**
`~/.claude/CLAUDE.md` § Measurement — Never State a Count Your Instrument Did Not Measure
`~/.claude-sdd/CLAUDE.md` § Measurement — Never State a Count Your Instrument Did Not Measure
`~/.claude-kat/CLAUDE.md` § Measurement — Never State a Count Your Instrument Did Not Measure

D11-verified 2026-08-20: the section heading is present in all three, 1 occurrence each, and
the files are byte-identical (`md5 08f0ef6cb5345a3df50a3f4b3b989a96`).

**Anchor notes** — added 2026-08-20. Until then this entry's promotion claim named **no
target at all**, which is exactly the defect
`docs/issues/archive/2026-08-19-no-check-detects-a-fired-unharvested-promote-when.md` describes,
sitting unnoticed on the entry that provoked that bug.

- **Target — all three, named individually:** `~/.claude/CLAUDE.md`,
  `~/.claude-sdd/CLAUDE.md`, `~/.claude-kat/CLAUDE.md`. Named one by one rather than as
  *"the user's global CLAUDE.md"*, because that singular phrasing is precisely what let the
  2026-08-18 promotion land in one file of three and read as done.
- **Section:** `### Measurement — Never State a Count Your Instrument Did Not Measure`
- **Verified 2026-08-20:** all three present and byte-identical,
  `md5 08f0ef6cb5345a3df50a3f4b3b989a96`.
- **Anchor kind:** section-heading match, not a verbatim body quote. A quote is the fragile
  form — [[R-89]]'s promoted text was rewritten this same day, which would have turned a
  quote-based check red on a *correctly* promoted entry. Prefer an anchor that survives the
  rule being reworded: a stable heading, or a back-citation of this entry's id inside the
  target.

**Index row:** | W-4 | 2026-08-19 | high | Calibrate a hand-built instrument against a known-good one on the overlapping population before extending it | Six instrument defects, each producing a plausible number and no error — 80% of scanned files were worktree duplicates, and the first patch-id test silently did nothing while exiting 0 | validated |
