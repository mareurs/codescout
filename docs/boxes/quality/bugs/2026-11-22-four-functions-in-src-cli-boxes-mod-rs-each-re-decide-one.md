---
kind: entry
status: fixed
title: four functions in src/cli/boxes/mod.rs each re-decide one call and agree only by hand
closed: 2026-12-20
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-12-20 open -> landed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-20 landed -> fixed codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
severity: low
status_since: 2026-12-20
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
Partly done 2026-12-17 (merged 531cb438d, not pushed): the words that ask for help (`--help`, `-h`) were spelled out in ten places; they now read one `is_help_word` (`src/cli/boxes/mod.rs`). Before that, dropping `-h` from any one of nine of them left the agreement test green, because it runs the sync path only (`migrate` and `mv` are async); `every_decider_reads_both_help_words_in_the_verb_and_among_the_arguments`, `both_help_words_ask_for_the_usage_of_at` and `both_help_words_print_the_usage_and_add_nothing` now fail under each of those mutations, and under a helper that drops `-h` or accepts the bare word `help`. Not done: the rest of the drift (which key is a root view, which command takes `--json`, what the usage row records) is still decided in `asks_for_help`, `wants_json`, `answer_of` and `usage_input` separately, and the three option parsers (`flush`, `migrate`, `mv`) keep their own `"--help" | "-h"` match arms. Done 2026-12-20 (ba6f6f191, merged on experiments, not pushed): `Call::of(args)` in `src/cli/boxes/mod.rs` reads one typed call once and holds the help request (`asks_for_help`), the command whose help is asked (`help_of`: `new`, `migrate`, `mv`, `decisions`, `timeline`, `changes`), the JSON switch and the answer. `asks_for_help`, `wants_json` and `answer_of` are one-line reads of it. The table of which key asks for help in which way stood twice (the dispatch in `show` and `usage_input`, five arms each); it is now `help_of`, read by one early branch in each. No behaviour change: a temporary test dumped the four deciders over 21120 typed forms (15 keys, 16 verbs, 11 argument sets, `help`, `json`, `root_form`) and the dump was byte-identical before and after. Test `the_call_reads_help_json_and_answer_from_one_typed_form` (13 forms) pins the rules of `Call`; with the `mv` arm of `help_of` removed it fails, and with `json` not reading a root command's arguments it fails. Unit tests of `cli::boxes` 1588 passed, `cli_box` 378 passed, clippy green with both feature sets. Not done: the five per-command help predicates (`new_asks_for_help`, `migrate::asks_for_help`, `mv::asks_for_help`, `changes::asks_for_help`, `root_view_asks_for_help`) stay as they are and `Call::of` calls them; `new_asks_for_help` does not read the verb word while the others do, which no test pins either way. The three option parsers (`flush`, `migrate`, `mv`) keep their own `"--help" | "-h"` match arms. The move of `usage_input` and `record_box_run` to `src/cli/boxes/usage.rs` is not done.

## Tests added
Agreement test `the_deciders_of_one_call_agree_on_help_and_json_for_every_typed_form` (9c2683033, 2026-12-12): 19 typed forms × `--json` in each place; no divergence found. Mutation: dropping the `mv` help arm of `usage_input` alone is caught; changing `asks_for_help` is not (all deciders share it). The refactor to one parsed `Call` is not done.

## Workarounds
When a rule of one function changes, search the other three by name and read each.

## Resume
The core of the bug is fixed (see Fix). What is left is optional hardening: read the five per-command help predicates and decide whether `new_asks_for_help` should read the verb word like the others (then one rule `help word in any place of a command` replaces the five); give the three option parsers the shared `is_help_word` arms; move `usage_input` and `record_box_run` to `usage.rs`. The gate's last green run predates this change until the gate runs again.

## References
`src/cli/boxes/mod.rs`; plan `docs/superpowers/plans/2026-11-21-frictions-box-usage-rows.md` (Task 3 ruling: not moved).

## Closed

Fixed by ba6f6f191 (Call::of, src/cli/boxes/mod.rs:781-832) and 531cb438d (is_help_word); the deciders asks_for_help, wants_json and answer_of read Call::of. Pinned by the_call_reads_help_json_and_answer_from_one_typed_form (:2511) and the_deciders_of_one_call_agree_on_help_and_json_for_every_typed_form (:2710, 9c2683033). Residual (listed in the entry): usage_input keeps its own key/verb arms; flush.rs:496, migrate.rs:190, mv.rs:135 still match --help themselves.
