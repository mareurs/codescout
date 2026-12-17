---
kind: entry
status: open
title: four functions in src/cli/boxes/mod.rs each re-decide one call and agree only by hand
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
unverified: No divergence between the four is demonstrated; the risk is read from the code and from the final review of box core part 1.
---

## Summary
`asks_for_help`, `wants_json`, `answer_of` and `usage_input` in `src/cli/boxes/mod.rs` each classify one `BoxArgs` value. Each re-derives whether the verb is a core verb, whether `--help` or `--json` belongs to the binary, and what the call prints. No type or test links them. A change to one rule must be copied by hand into the others. This is a latent defect: no divergence is demonstrated.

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
Partly done 2026-12-17 (merged 531cb438d, not pushed): the words that ask for help (`--help`, `-h`) were spelled out in ten places; they now read one `is_help_word` (`src/cli/boxes/mod.rs`). Before that, dropping `-h` from any one of nine of them left the agreement test green, because it runs the sync path only (`migrate` and `mv` are async); `every_decider_reads_both_help_words_in_the_verb_and_among_the_arguments`, `both_help_words_ask_for_the_usage_of_at` and `both_help_words_print_the_usage_and_add_nothing` now fail under each of those mutations, and under a helper that drops `-h` or accepts the bare word `help`. Not done: the rest of the drift (which key is a root view, which command takes `--json`, what the usage row records) is still decided in `asks_for_help`, `wants_json`, `answer_of` and `usage_input` separately, and the three option parsers (`flush`, `migrate`, `mv`) keep their own `"--help" | "-h"` match arms. Open: parse one `Call` value `Call` value (key, verb, form, wants-json) once in `evaluate_run` and pass it to the four consumers; the peer also suggested moving `usage_input` and `record_box_run` to `src/cli/boxes/usage.rs`.

## Tests added
Agreement test `the_deciders_of_one_call_agree_on_help_and_json_for_every_typed_form` (9c2683033, 2026-12-12): 19 typed forms × `--json` in each place; no divergence found. Mutation: dropping the `mv` help arm of `usage_input` alone is caught; changing `asks_for_help` is not (all deciders share it). The refactor to one parsed `Call` is not done.

## Workarounds
When a rule of one function changes, search the other three by name and read each.

## Resume
Add a table-driven test over the forms a user can type (`box`, `box help`, `box <key> show --help`, `box <key> script --help`, each with `--json`) that asserts `asks_for_help`, `wants_json`, `answer_of` and `usage_input` agree; then refactor to one parsed value.

## References
`src/cli/boxes/mod.rs`; plan `docs/superpowers/plans/2026-11-21-frictions-box-usage-rows.md` (Task 3 ruling: not moved).
