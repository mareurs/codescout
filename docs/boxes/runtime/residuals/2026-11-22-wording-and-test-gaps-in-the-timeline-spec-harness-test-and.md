---
kind: entry
status: done
title: Wording and test gaps in the timeline spec, harness test and readme test
closed: 2026-11-27
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: final review of the box timeline, 2026-11-22
status_since: 2026-11-27
---

**Open.** Documentation and test polish:

- Spec Goals line 62 says a suspect mark is cleared only by a reaffirmation or a supersession; D4 now says any status change clears reason 2. Reword the goal.
- Spec D5: the text-line shape sits right after the `--at` sentence, but `--at` lines read `- [[key]] created <date>: <title>`. Separate the sentences.
- The doc comment of `timeline` (`src/cli/boxes/timeline.rs`, about line 858) and the `core.rs` summary describe a `created` line only for an empty log; a log with no creation item also yields one.
- Lifetimes spec D2 still says terminal in exactly three ways while a fourth is added for decisions.
- `the_harness_and_the_system_prompt_name_every_core_verb_and_the_count` (`src/cli/boxes/core.rs`) checks the section, not the list: removing a name from the list stays green, and "the thirteen of the card" is not checked. Build the list string from `CORE` as the prompt half does.
- `the_decision_boxes_of_this_repository_declare_superseded` (`tests/cli_box.rs`) looks for `- decision` on any line and uses its own frontmatter splitter; load each box through the real loader instead.
- `core_reaffirm_rehashes...` asserts `, fresh:` where it could pin `open since <today>, fresh:`.
- The `as_root_verb` doc comment (`src/cli/boxes/mod.rs`) names `help` and `new` only; `decisions` and `timeline` are excluded through the core-name clause.

## Closed

Fixed 2026-11-27: the eight items are done, including the core-verb list built from CORE and the 'fifteen of the card' phrase in harness.md. One nit stays: the reaffirm test pins the line shape but a same-day decision cannot show that reaffirm moved status_since; unit tests in src/memory/intent/decisions.rs cover it.
