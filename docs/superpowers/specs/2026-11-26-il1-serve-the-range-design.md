---
status: done
---

# IL-1 stops refusing: a source range read returns the range it was asked for

Date: 2026-11-26. Size: a small change. Status: approved in conversation (revised the same day:
the first version served the range and added a note; this version adds nothing).

## Intent

An agent that asks `read_file` for a line range of source gets the range. Today the IL-1 gate
refuses a range that overlaps a named symbol and tells the agent to call `symbols` or to resend
with `force=true`. The user's priority: the least friction. A wasted turn costs more than a few
hundred kilobytes of extra reading, and the agent that wants a few lines after `symbols` should be
free to ask for them. This follows the IRON LAW in `CLAUDE.md` (lenient; few turns; one method).

## Measured basis (scratch scripts attached to T-36, 2026-11-26, `.codescout/usage.db`)

- Over 2026-11-10 to 2026-11-26: 16,259 source range reads, 92.2% already carry `force`, and 874
  were refused (5.4%). The gate stops few reads: agents have already chosen the free route.
- After a refusal (1,078 in all history), the next three calls were: forced re-read of the same
  path 36.1%, `symbols` on the same file 26.4%, another range of the same file 15.8%, other 21.7%.
- Where the asked range is known (197 cases), `symbols` returned fewer bytes than the range in 69%
  (median ratio 0.60): 530 KB against about 821 KB estimated at 40 bytes per line. This saving is
  what the change gives up, at most 290 KB over the history. The cases are biased: the refusal
  hint already recommends `force` when the symbol is much larger, so those who chose `symbols` were
  mostly in the cheap case.
- A refusal answer is 240 bytes. The loss the gate causes is turns, not bytes.
- Not measured: the price of one turn; what the agents that chose `symbols` do when the range is
  already served.

## Goals

- A range read of a source file returns the range, whatever symbol it overlaps. No refusal, no
  note, no extra key in the answer.
- `force=true` stays an accepted parameter and does not change the outcome for source files.
- The effect is measured afterwards on the per-day figures of `il1_baseline.py`.

## Non-goals and anti-goals

- No change to markdown, JSON or TOML reads, or to `force=true` on a markdown path (it still means
  "raw lines, skip the heading route").
- Do not re-add an overlap clause to the always-loaded IL-1 text. Prompt-hamsa [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]] measured that
  and refuted it (comment above `HEAD_END_MAX` in `src/tools/read_file.rs`).
- Iron Law 1 stays in the prompt as advice. This change does not enforce it and does not measure
  whether agents follow it without the gate.
- No marker for "this read overlapped a symbol". It would be a key the agent reads for the sake of
  our measurement. The comparison uses population figures instead.

## Approaches

1. **Leave the gate, accept the reflex.** No risk, no gain: it costs a turn in 36% of refusals and
   keeps text in the prompt for a gate that 92% of reads already pass. Rejected.
2. **Serve the range and add one line when `symbols` would return less.** Keeps the nudge where it
   saves bytes (the 69% case) and keeps a marker for the probe. Rejected by the user: it tells the
   agent what to do, spends bytes on every such read, and lets the agent that wants more lines pay
   for our advice.
3. **Serve the range and nothing else.** Chosen. The least friction and one fewer mechanism.
   It gives up the redirect (at most 290 KB over the history, a biased figure) and the overlap
   marker, so the comparison afterwards is by population figures.

## Design

In `read_with_line_range` (`src/tools/read_file.rs`) the branch that returns the refusal
(`source range overlaps named symbol(s)`), the head-read exemption that only exists for it
(`HEAD_END_MAX`, `is_head_read`) and the hint code are removed. A range read of source takes the
path of any other range read. `find_symbols_for_range` and the hint helpers go if nothing else uses
them (the builder checks with `references`).

`force` stays in the schema, because a client that sends it must not fail. Its text says what is
true after the change: it applies to markdown (raw lines). The tool description and the text near
line 1650 of the same file stop naming a source refusal.

Usage record: the classifier arm for `il1_read_overlaps_symbol` in `src/usage/db.rs` (line 1095)
stays, so history keeps its family. The family drops to zero after the change, and the probe
(`docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/probe_ack_gates.py`) keeps the gate `il1-read-symbol` in its registry for the same reason.

## Surfaces that name the old behavior (change in one commit)

- `src/tools/read_file.rs`: the tool description (line 28), the `force` parameter text (line 52),
  the text near line 1650, and the tests that expect the refusal (`overlaps named symbol`), which
  become tests that the range is served.
- `src/prompts/guides/iron-laws-detail.md` (lines 19-25): the section that describes the refusal.
- `src/prompts/mod.rs` (line 743, the family text; lines 4427-4438, the [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]] test that reads the
  IL-1 text): the builder reads what the test asserts before changing it.
- Prompt surfaces follow `src/prompts/README.md`: bump `ONBOARDING_VERSION` if the
  `onboarding_prompt` slice or `builders.rs` changes. Agent-facing text states the current
  behavior only, with no history.

## Constraints

- Gate: `./scripts/gate.sh`; a linked worktree runs targeted tests and the gate once at integration.
- The prompt text and the code change in one commit, so no surface describes a refusal that no
  longer exists.

## Left to the builder

- The exact wording of the shortened texts.
- Whether any caller other than `read_with_line_range` uses the removed helpers.
- The test names and fixtures, as long as each case has a test: a range that overlaps a symbol is
  served (with and without `force`), a head read is served, a range outside any symbol is served,
  markdown with `force=true` returns raw lines.

## Evaluation after the change

Run `il1_baseline.py` (attached to T-36) on the same database for the 14 full days after the merge
day, and compare with the baseline of 2026-11-10 to 2026-11-26 (17 days, in the same attachment).
Read these figures: source range reads per day, bytes per source range read, `symbols` calls per
session, calls per session. The daily spread of calls per session in the baseline is large (83 to
471), so it only counts as a signal when the median moves outside that range. Review the change if
the median daily bytes per source range read after the merge is above the highest day of the
baseline (4.8 KB, 2026-11-16), or if `symbols` calls per session fall by half. `il1_baseline.py` and
the other scripts need `output_bytes`, which is empty before 2026-11-11.
