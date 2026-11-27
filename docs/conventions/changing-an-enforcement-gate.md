---
id: ec26c313227cbf30
kind: convention
status: active
title: Changing an enforcement gate — the procedure
owners:
- marius
tags:
- gate
- procedure
- testing
- shared-checkout
- mutation
topic: how to change a hook, a gate or a refusal
---

# Changing an enforcement gate — the procedure

**Audience:** anyone about to add, tighten, loosen or reword a hook, a pre-commit check, a CI test
that refuses something, or a refusal message. The principle behind it is the next section. The
rest of this page is the order of work.
Each step carries the failure that earned it, from the 2026-10-16 attempt to tighten `CHECK 3` of
`scripts/pre-commit-ledger-counts.py`.

## The principle: a rule lives where the agent already acts

A rule changes what an agent does only if the agent meets it at the moment it acts. So a rule
lives in the channel the agent already reads at that moment. Choose the channel from the table,
and use prose last.

| Channel | Fires | Context cost | Enforces | Use it for |
|---|---|---|---|---|
| A refusal in the write path, inside an existing tool, with the remedy | at the write | none unless violated | yes | an invariant of one artifact |
| The template the agent fills | at authoring | none | no, but followed | the structure |
| Project config read by the write path | at the write | none | — | the policy, so the mechanism stays generic |
| A one-file CI test | at push | none | yes, and `--no-verify` cannot skip it | doors the write path cannot see: a native `Write`, a `cp` |
| A commit hook | at commit | none | bypassable | an invariant across two artifacts, and only until it is restructured into one |
| Prose in `CLAUDE.md` or a guide | never | every session | no | the reason, never the rule |

- An invariant of **one** artifact is checked at the write path, and again in a one-file CI test.
- A rule about **two** artifacts, such as a count and its member, is a design smell. Restructure so
  the fact lives in one artifact, and use a hook only until then.
- Every refusal prints the remedy and the valid values. The text costs context only when the
  mistake is made. Step 5 makes the text and the check one thing.
- Prose may explain why. It never carries the rule.
- The policy is data. The server holds only the generic mechanism, so a project that uses codescout
  is not given this repository's conventions.

**Why:** a new tool or parameter adds its description to the context of every session of every
project; a refusal adds text only to the session that makes the mistake. And each channel has a
measurement behind it:

- **Prose with no trigger is not followed.** At `9045c56a` (2026-09-14), the prose mandate to ship
  a derivation had 0 uptake across 77 dated claims. The population re-derives:
  `git grep -c -E 'measured [0-9]{4}-[0-9]{2}-[0-9]{2}' 9045c56a -- 'src/*.rs' 'tests/*.rs'`
  sums to 77 lines in 43 files (a pathspec `*` also matches `/`). The 0 (none of them tells the
  reader how to re-derive it) is carried from the 2026-09-14 reading recorded in the decision entry
  `docs/boxes/knowledge/adr/2026-11-23-codescout-builds-no-claim-checker-no-re-derive-annotation-no.md`.
- **A rule stated only in a refusal drifts.** The `**Members:**` refusal named one shape and the
  check tested a substring: a bare stem and one trailing space were accepted
  (`docs/issues/archive/2026-10-16-the-growth-gate-accepts-a-bare-stem-while-its-refusal-demands-the-plus-one-shape.md`,
  reproduced at `fa7f9439`). The replay over history is § 3 below: on 443 firing events, a strict
  version of the stated shape refused 29 that the shipped gate had accepted, in four repeated
  shapes. It is not re-derived here.
- **A rule inside the file the agent fills is followed.** At `a16f7d42b` (2026-10-16), of the
  1,131 bug files under `docs/issues/` and `docs/issues/archive/` (the template left out),
  counting `## ` headings outside code fences: `## Summary` in 1,084 (96%), `## References` in
  1,004 (89%), `## Resume` in 947 (84%).

The first use is `.codescout/requirements.toml`: the policy, read at `doc(create)` by the generic
mechanism in `src/librarian/requirements.rs`, and mirrored for the files that bypass that door by
CHECK 3 of `scripts/pre-commit-ledger-counts.py`.

## 0. Look for the instrument before you measure

Open the probes first (`codescout box quality/probes list`, and `docs/PROBES.md` for the laws on reading a number). Each entry is an instrument and its blind spot. Three
matter for a gate change:

| Question | Instrument |
|---|---|
| Would a proposed check have refused real past commits? | `python3 docs/boxes/quality/probes/files/2026-11-26-would-a-changed-commit-hook-have-refused-real-past-commits/probe-hook-replay.py --script <hook> --paths <dirs> --since <date> --jobs 16`. The older `python3 docs/boxes/quality/probes/files/2026-11-26-would-a-check-on-backticked-counts-in-the-clusters-ledger/probe-backticked-count.py --replay` is the ledger-specific worked example |
| Does the guard detect the defect it names? | `./scripts/mutation-probe.sh --file <p> --find '<literal>' --replace '<literal>' -- <test cmd>` |
| How often does a gate refuse, and what would unblock it? | `python3 docs/boxes/quality/probes/files/2026-11-26-which-guard-change-would-unblock-each-command-the-il-3-gate/probe_il3_refusals.py` |

**Why:** the 2026-10-16 attempt wrote about ten one-off scripts for questions these already answer.
A one-off script has no denominator guard and no recorded blind spot.

## 1. Work in an isolated worktree, never in the shared tree

The hook executes the copy of the script in the **working tree**
(`tests/pre-commit-ledger-divergence.sh` explains the divergence). A gate edit that is not yet
committed is therefore **live for every other session in the checkout** from the moment you save it.

**Why:** the tightened `CHECK 3` sat live in the shared tree for part of a session. It would have
refused 6.5% of real past filings that the old gate accepted. Nothing visible broke, but that was luck.
`./scripts/mutation-probe.sh` isolates by default for the same reason. Use the `using-git-worktrees`
skill, and see `docs/conventions/shared-checkout-commit-sequence.md` for the commit.

## 2. Write the cases from real inputs, and watch them fail

- One case per rule. Before you write it, name the production change that would make it fail.
- Take **accept cases from the live corpus**, not from your idea of it. An over-tight rule fails
  these. The 2026-10-16 accept cases came from 428 real entries.
- Take **refuse cases from the bug**, one per reproduced input.
- Run them against the unchanged code. **A case that passes now tests nothing about your change.**
  One case in the 2026-10-16 suite was written as a refusal and passed: the rule it assumed was
  stricter than the shipped one (per class, "one of", not per member), and the refusal text said so.
  That is a finding about the existing gate. Do not hide it: record it and leave the rule alone.

## 3. Replay the rule over history, with the gate's own firing condition

Count the real events the **old** rule accepted and your rule would refuse. That is the false-refusal
population. Use `docs/boxes/quality/probes/files/2026-11-26-would-a-changed-commit-hook-have-refused-real-past-commits/probe-hook-replay.py`: it runs the hook itself over each commit, so the firing
condition is the hook's own and not yours.

- **Derive "the gate would have fired" the way the gate derives it.** The ledger gate fires when a
  bug file gains a cluster tag, not whenever a line changes. The first replay counted every changed
  line and reported 55 refusals. Replayed on firing events (443 of them), it refused 42, and 29 of
  those were events the old gate had accepted.
- **Subtract the baseline.** Events the old rule also refused are commits made without the hook
  enforcing, **or states that predate a rule the hook has today**. Replaying the ledger hook over
  2026-09-03 to 2026-10-16, the `1,1` cell held 501 of 1,135 commits, and 496 of them were one rule
  (`the Index table stores mechanism status again`) that was introduced after those commits: 494 of 648
  in early September, 0 of 127 from 2026-09-16. Replay only the window in which the rules under test
  existed, and read `1,1` by first refusal line before you read `0,1`.
- **Split by period.** A shape that decays is a different decision from one that recurs. Of the 4
  October events in the false-refusal set, 3 came from two consecutive `fix(memory)` commits on
  2026-10-14 (one event in the first, two in the second), which `docs/boxes/quality/probes/files/2026-11-26-would-a-changed-commit-hook-have-refused-real-past-commits/probe-hook-replay.py` showed
  at commit grain; an earlier draft of this page said one commit.
- **Read the refused text.** The aggregate hides the finding: the refused entries were four real,
  repeated shapes, not noise.
- **Report the number and its reasons to the owner before you ship.** A rule that refuses real
  practice at 6% is a decision. It is not an implementation detail.

## 4. Mutate each rule on its own

Arm one mutation per rule with `./scripts/mutation-probe.sh` and run the suite. Read the result
carefully.

- **A mutant killed only by unrelated cases is not killed.** Removing the backtick requirement also
  broke the marker-adjacency check, so it failed the accept cases and left the two cases meant for it
  passing for another reason. Both cases lacked a marker as well as backticks, so the marker rule alone
  refused them and nothing pinned the backticks. Repair the mutant to remove one rule only, then add
  the case that was missing.
- **A case that is refused by two rules pins neither.** Give each case exactly one defect.
- A survivor has three readings (untested, unreachable, inert); see the `mutation-probe.sh` entry of `quality/probes`
  (`codescout box quality/probes show 2026-11-26-does-a-guard-detect-the-defect-it-names`).

## 5. Make the text and the check one thing

If the refusal says what a valid entry looks like, a test must prove that shape is accepted, and a
test must prove each shape the text calls invalid is refused. The 2026-10-16 bug exists because the
text said `+1: <slug>` followed by a derivation, and the code tested a substring.

Every refusal prints the exact remedy and the valid values.

## 6. Ship it whole

- The rule, its cases, its fixture changes and the documentation change go in **one commit**. A gate
  and the change that falsifies it are a pair (see the sequence page, step 3).
- Wire a toolchain-free suite into CI beside `tests/pre-commit-ledger-divergence.sh`, so that
  `--no-verify` is not the end of the check.
- If an existing fixture used an input your rule now refuses, update the fixture in the same commit.
  `tests/commit-mine.sh` used an 8-character derivation as a coupling fixture.

## Anti-patterns, each seen

- Tightening at commit time only: fires late, spans two files, can be skipped, and is not run in CI.
- A rule whose shape lives only in a refusal message.
- Measuring with a scratch script when a probe entry has an instrument (`codescout box quality/probes list`).
- A fixture helper copied into another test file. The corpus writers and their three traps (the hook
  refuses on `len(index_rows) <= 10`, a slug with a digit is silently not a slug, and the roster and the
  class files are separate surfaces) live once, in `tests/lib/ledger-corpus.sh`. `source` it. It was
  copied twice before it was extracted, and the third suite written on 2026-10-16 would have been the
  third copy.
- Leaving a gate edit uncommitted in the shared tree.
- Hardening a path enumerator with `-z` where its consumer splits on lines. `-z` and NUL-splitting travel together or neither travels: `git ls-files --others -z` counts 1 line for 2 files, and `.splitlines()` returns the right count with the wrong rows.
