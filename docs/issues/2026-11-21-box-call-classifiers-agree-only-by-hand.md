---
id: ba9a4d99e927b78d
kind: bug
status: open
title: four functions in src/cli/boxes/mod.rs each re-decide one call and agree only by hand
tags:
- cluster/unclassified
opened: 2026-11-21
owner: marius
severity: low
unverified: No divergence between the four is demonstrated; the risk is read from the code and from the final review of box core part 1.
---

# BUG: four functions in src/cli/boxes/mod.rs each re-decide one call and agree only by hand

## Summary
`asks_for_help`, `wants_json`, `answer_of` and `usage_input` in `src/cli/boxes/mod.rs` each classify one `BoxArgs` value. Each re-derives whether the verb is a core verb, whether `--help` or `--json` belongs to the binary, and what the call prints. No type or test links them. A change to one rule must be copied by hand into the others. This is a latent defect: no divergence is demonstrated.

## Class fit
Classes checked: `cluster/selector-narrower-than-its-population` fails because no selector is shown to miss a member. `cluster/guard-narrower-than-its-name` fails because none of the four is a guard. `cluster/declared-not-wired` fails because all four are called. Candidate class for a second instance: a new class, "one decision is re-derived by several functions that agree only by hand" (the peer's review of box core part 1 found every fix round of its Tasks 4 to 6 was drift between these functions).

## Symptom (Effect)
None observed. The peer's final review (`codescout-3e`, 2026-11-21) reported that each fix round in box core part 1 was drift among the four.

## Reproduction
Not yet reproducible — best lead: change the set of core verbs (`core::is_core`) or the `--help` rule in one function and run `cargo test -p codescout boxes::` and `cargo test --test cli_box`; look for a pair of functions that now disagree and no test that says so.

## Environment
experiments at `ac236872e`.

## Root cause
Read from `src/cli/boxes/mod.rs:204` (`asks_for_help`), `:213` (`wants_json`), `:232` (`answer_of`), `:410` (`usage_input`) — not measured. `usage_input` calls `asks_for_help` and `core::is_core` and also filters `--help`/`-h` with its own `rest()` closure; `wants_json` has its own `binarys_own` rule.

## Evidence
Peer notice of 2026-11-21 14:02 UTC: "four functions in src/cli/boxes/mod.rs each re-classify one call (asks_for_help, wants_json, answer_of, usage_input); every fix round of Tasks 4-6 was drift between them."

## Hypotheses tried
1. **Hypothesis:** one parsed value in `evaluate_run` would remove the drift. **Test:** none yet. **Verdict:** deferred.

## Fix
Not started. Option: parse one `Call` value (key, verb, form, wants-json) once in `evaluate_run` and pass it to the four consumers; the peer also suggested moving `usage_input` and `record_box_run` to `src/cli/boxes/usage.rs`.

## Tests added
N/A — not fixed.

## Workarounds
When a rule of one function changes, search the other three by name and read each.

## Resume
Add a table-driven test over the forms a user can type (`box`, `box help`, `box <key> show --help`, `box <key> script --help`, each with `--json`) that asserts `asks_for_help`, `wants_json`, `answer_of` and `usage_input` agree; then refactor to one parsed value.

## References
`src/cli/boxes/mod.rs`; plan `docs/superpowers/plans/2026-11-21-frictions-box-usage-rows.md` (Task 3 ruling: not moved).
