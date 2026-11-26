# IL-1 serves the range it was asked for, and says when `symbols` would return less

Date: 2026-11-26. Size: a small change. Status: approved in conversation, short design.

## Intent

An agent that asks `read_file` for a line range of source gets the range. Today the IL-1 gate
refuses a range that overlaps a named symbol and tells the agent to call `symbols` or resend with
`force=true`. The refusal costs a turn in 36% of cases (389 of 1,078 refusals) and changes the
route in 26% (285 went to `symbols`). Agents also send `force=true` up front: 7,119 non-markdown
range reads since 2026-11-22 in one database, against 434 refusals in all databases.
The gate should do what the agent meant and say in one line what it understood. This follows the
IRON LAW in `CLAUDE.md` (lenient; few turns; one method per job).

## Measured basis (scratch scripts, 2026-11-26, `.codescout/usage.db`, refusals since the start)

- Next three calls after a refusal: forced re-read 36.1%, `symbols` on the same file 26.4%,
  another range of the same file 15.8%, other 21.7%.
- Of 197 `symbols` follow-ups with a known asked range, `symbols` returned fewer bytes than the
  range in 69% (median ratio 0.60): 530 KB against about 821 KB estimated at 40 bytes per line.
- A refusal answer is 240 bytes on average, so the loss is turns, not bytes.
- Not measured: the price of one turn, and what the agents that chose `symbols` would do when the
  range is already served.

## Goals

- A source range read that overlaps a symbol returns the range, with no refusal and no `force`.
- When the overlapping symbol is smaller than the range asked, the answer carries one line that
  names the symbol and says `symbols(name=..., include_body=true)` returns less.
- The evaluation can still count the event after the change.

## Non-goals and anti-goals

- No change to the head-read exemption (`start == 1`, `end <= 60`, `HEAD_END_MAX`).
- No change to markdown, JSON or TOML reads, or to `force=true` on a markdown path (it still means
  "raw lines, skip the heading route").
- Do not re-add an overlap clause to the always-loaded IL-1 text. Prompt-hamsa A-25 measured that
  and refuted it (comment above `HEAD_END_MAX` in `src/tools/read_file.rs`).
- Not a ban on whole-file source reads: Iron Law 1 stays in the prompt as advice. This change does
  not measure whether it is followed without the gate.

## Approaches

1. **Leave the gate, accept the reflex.** No risk, no gain: the gate stays inert for agents that
   send `force` and costs a turn for the rest. Rejected: it keeps the wasted turns.
2. **Remove the gate.** Loses the redirect that saved bytes in 69% of the 197 measured cases, and
   leaves Iron Law 1 with no enforcement. Rejected.
3. **Serve the range and add a note only when `symbols` would return less.** Chosen by the user.
   It removes the retry turn and keeps the nudge where it pays. The note reuses the size test the
   code already makes for the refusal hint.

## Design

In `read_with_line_range` (`src/tools/read_file.rs`), the branch that returns the refusal
(`source range overlaps named symbol(s)`) returns the range instead. The answer is the same shape
as a normal range read, plus these keys when the first matching symbol spans fewer lines than the
range asked:

- `overlaps_symbol`: the name path of that symbol (a stable key the probe can count);
- `hint`: one line, `range overlaps '<name>' (<n> lines); symbols(name='<name>', include_body=true)
  returns less`.

When the symbol spans as many lines as the range or more, the answer carries `overlaps_symbol` and
no `hint`. The key still marks the event, and the agent reads no extra text.
`force=true` stays an accepted parameter and no longer changes the outcome for source files.

Usage record: `err_family` `il1_read_overlaps_symbol` stops being produced. The probe
(`scripts/probe_ack_gates.py`) gains the event `il1-served`, counted from `overlaps_symbol` in a
successful `read_file` answer, so before and after compare on one measure.

## Surfaces that name the old behavior (all must change in one commit)

- `src/tools/read_file.rs`: the tool description (line 28), the `force` parameter text, the text
  near line 1650, and the tests that expect the refusal (`overlaps named symbol`).
- `src/prompts/guides/iron-laws-detail.md` (lines 19-25): the section that describes the refusal.
- `src/prompts/mod.rs` (line 743, the `il1_read_overlaps_symbol` family text; lines 4427-4438, the
  A-25 test) and `src/usage/db.rs` (line 1095, the classifier and its tests).
- Prompt surfaces follow `src/prompts/README.md`: bump `ONBOARDING_VERSION` if the
  `onboarding_prompt` slice or `builders.rs` changes. Agent-facing text states the current
  behavior only, with no history.

## Constraints

- Gate: `./scripts/gate.sh`; a linked worktree runs targeted tests and the gate once at integration.
- A negative result names its scope (ADR 2026-11-23); this change returns no negative result.

## Left to the builder

- The exact wording of the note, within one line and the key names above.
- Whether `overlaps_symbol` is a string or a list when several symbols overlap (the refusal named up
  to three; one name path is enough for the probe).
- The Rust-side test names and fixtures, as long as each of these cases has a test: overlap with a
  smaller symbol (note), overlap with a larger symbol (key only), head read (no key), `force=true`
  (no change for source), markdown with `force=true` (raw lines).

## Evaluation after the change

Run `scripts/probe_ack_gates.py --all --since <merge date>` and the two scratch measures
(`il1_next.py`, `il1_lenient.py` in the session scratchpad of 2026-11-26, to be folded into the
probe). Compare turns per overlapping read and bytes returned, before and after. If the share of
reads that go on to `symbols` falls below the 26% measured here and bytes rise, review the choice.
