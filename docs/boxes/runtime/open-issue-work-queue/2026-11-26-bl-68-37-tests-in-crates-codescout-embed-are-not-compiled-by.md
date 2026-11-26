---
kind: entry
status: done
title: 'BL-68: 37 tests in `crates/codescout-embed/` are not compiled by either gate test command'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-68
**Task:** 37 tests in `crates/codescout-embed/` are not compiled by either gate test command; 33 of them would execute
**Status:** done
**Status note:** **done** — swapped `cargo test` → `cargo test --workspace` in `CLAUDE.md`; gate stays **four** commands, **+2.6s** warm, subsumption verified by `-- --list` set-difference (0 tests present in bare and absent from workspace). Measured: `-p codescout-embed --features remote-embed` → **56 compiled, 52 executing** (4 `ollama_*` are `#[ignore]`d), `--no-default-features` → **19**. Bare `cargo test` builds only the ROOT package (0 of them); `cargo test --workspace --no-default-features` builds the member with `remote-embed` off. Not a `tests/`-directory issue — `remote::tests` inline `#[cfg(test)]` is 32 of the 33, including the regression guards for three bugs fixed the same day. **CI does cover them** via its `default` matrix lane (`cargo test --workspace`, `flags: ""`), so this is `W-81`'s feedback-latency axis rather than missing coverage. Candidate remedy is a fifth gate command; adding one is the operator's call, surfaced with the measurement rather than applied
**Phase:** 3

### BL-68 — 37 tests in `crates/codescout-embed/` are not compiled by either gate test command

**Status:** done — closed by the 2026-08-30 gate swap to `cargo test --workspace`, confirmed by re-measurement 2026-08-31 rather than inferred: that lane runs **56** `codescout-embed` tests (55 lib + the 1 integration binary, `ollama_probe_installs_its_own_crypto_provider`), **52 executing**, 4 `#[ignore]`d — identical to the `-p codescout-embed --features remote-embed` column below. The 37-test hole is closed.

Note which way it closed, because the condition below did not fire: no fifth gate command was adopted and the crate's features did not change. `--workspace` was *swapped in* for the bare form, a route the condition did not name — so this entry would have stayed open indefinitely on its own trigger.

**Valid:** dated 2026-08-31

Measured 2026-08-30, both numbers from a clean run:

| command | tests run in `codescout-embed` |
|---|---|
| `cargo test` (gate cmd 3) | **0** — builds only the root package's targets |
| `cargo test --workspace --no-default-features` (gate cmd 4) | **19** — member built with `remote-embed` **off** |
| `cargo test -p codescout-embed --features remote-embed` | **56 compiled** (55 lib + 1 integration), **52 executing** |

**37 compiled tests are invisible to the documented gate, and 33 of them are live guards** — the
other 4 are `remote::tests::ollama_*`, `#[ignore]`d pending a running Ollama, so they are not
coverage either way. Both numbers are recorded because they answer different questions, and
because a peer and I independently produced one each: they measured 56 and I measured 52, and
the comfortable explanation on offer was "the tree gained tests between the two runs". It had
not — a re-run an hour later returned byte-identical counts. The gap was passed-vs-total, and
accepting the timestamp story would have retired the discrepancy without either of us noticing
that an `#[ignore]`d test was padding a coverage number. **It is not a `tests/`-directory
property** — that was the first hypothesis and it is wrong: `remote::tests`, an inline
`#[cfg(test)]` module, is 32 of the 33. The property is *a workspace member's feature-gated
tests*, whatever form they take.

The 33 include regression guards for three bugs fixed on 2026-08-30 —
`a_short_response_errors_instead_of_panicking`,
`a_peer_that_accepts_and_never_answers_errors_instead_of_waiting_forever`,
`an_oversize_batch_is_split_into_batch_size_requests`.

**CI is not affected.** Its `default` matrix lane runs `cargo test --workspace ${{ matrix.config.flags }}`
with `flags: ""`, which covers all 52. So this is `W-81`'s axis — *how long until the check tells
someone* — not an absence of coverage. A locally-green gate is silent about 33 tests and the
signal arrives at push time.

**A near-miss worth recording with it.** The first version of this finding was going to be
"no gate lane runs it at all", which is strictly worse and was stated confidently. It came
from grepping `ci.yml` for lines containing `--features` / `--no-default-features`, which
returned the two matrix configs that have them and silently dropped the third, whose `flags`
is the **empty string**. A filter is a hypothesis about where the thing lives, and an empty
value is exactly what a pattern-based filter cannot see. Third instance that day of a search's
**scope**, not its pattern, being the thing that was wrong.

**Not applied, deliberately.** The remedy is probably a fifth gate command — `cargo test
--workspace`, which subsumes bare `cargo test` and would keep the gate at four. But the gate
is a ~20s contract in `CLAUDE.md` that every session pays on every task, and changing it is
the operator's call, not a session's. Surfaced with the measurement attached.

**Found independently by two sessions the same day**, which is the argument that it is
structural rather than one person's oversight. One commit message (`236f31a4`) cited a gate
that did not run its own new test — accurate about what was run, misleading about what it
proved.

**Resolved 2026-08-30 — the operator took the swap.** `cargo test` → `cargo test --workspace`
in `CLAUDE.md` § *Development Commands*. A swap, not a fifth command, so the gate is still four.

The safety argument is a **set difference, not a count**: `cargo test -- --list` and
`cargo test --workspace -- --list`, sorted, with `comm -23` — **0** tests present in bare and
absent from workspace (4924 → 4980 listed). Counting alone would have been the weaker check,
and this entry exists partly because a count was mistaken for a measurement twice already.

Cost **+2.6s** warm: 23.5s → 26.1s, two runs of each, stable to ~60ms. The **first**
measurement read bare at 48.0s and workspace at 25.9s — i.e. workspace apparently *faster* —
which was a compile-order artifact: the first command paid the build. Discarded and re-run
warm rather than reported. Worth recording next to the `#[ignore]` and empty-flag cases as a
third way a timing number can be confidently wrong.

Live prescriptive surfaces updated in the same commit so the gate does not drift across them:
`CONTRIBUTING.md` § *Before Submitting a PR*, `docs/RELEASE.md` § *Release Cycle* and
§ *Sequence*, and the shipped prompt guide `src/prompts/guides/tracker-conventions.md` — whose
archive-trigger gate list was independently stale on clippy, and which now **points at
CLAUDE.md** instead of restating a list that can rot on its own. Archived bug files recording
which gate *they* ran were left alone: historical records, per `get_guide("tracker-conventions")`.
