---
kind: bug
status: fixed
tags:
- cluster/selector-narrower-than-its-population
- box
- cli
closed: 2026-11-21
opened: 2026-11-21
owner: marius
related: []
severity: low
unverified: 'CLEARED 2026-11-21. Was: the wrong-section result is traced through the four tiers of resolve_section_range, not run; no test pins it yet.'
---

# BUG: `codescout box <key> show` can print the wrong section as an entry's Now when the Now heading is spelled in another case

## Summary

`show` asks the markdown section reader for the heading that `entry_section` spells (`## Now`). When the entry's own heading is `## now`, `### NOW` or `### **Now**`, the two exact tiers of the reader miss, and its prefix tier takes the first heading in the entry that starts with `now`, which can be an earlier `## Nowhere`. `show` then prints that section under the label Now. The defect is latent: no file under `docs/` or `.codescout/` has such a heading today.

## Class fit

The selector that `show` builds (`### Now`, one spelling) is narrower than the population of headings that `entry_section` itself accepts as the Now section: any case, any inline formatting, any level from `##` down. The selector runs to completion and returns a well-formed answer. It differs from the class's other members in one way: the answer is not an empty or partial result but a neighbouring member, because the fuzzy prefix tier fills the gap with a heading the caller never meant.

## Symptom (Effect)

Not observed at runtime. The trace below comes from the code. For an entry whose body is:

```
## Nowhere

elsewhere

## now

real
```

`show` is expected to print `real`. By the trace it prints `elsewhere`, and strips that section's heading line, so the reader cannot see that the wrong section was taken.

## Reproduction

Not yet reproducible by a run, best lead: add a test to the tests of `src/cli/boxes/read.rs` with the body above in a box entry, call `show` on it and compare the printed text with `real`. Read on branch `feat/box-core-part-1-20261121`, rebased on `experiments` at `4b27398d5`.

## Environment

Linux, Rust, `cargo nextest` with `--no-default-features`. Branch `feat/box-core-part-1-20261121`.

## Root cause

Mechanism, from the code (inferred, not measured):

- `entry_section` (`src/memory/intent/boxes.rs:361`) finds the Now heading with a case-insensitive predicate over the heading text after inline formatting is stripped, and returns the canonical spelling `## Now` (or `### Now`), not the heading the entry has.
- `show` (`src/cli/boxes/read.rs:364`) passes that string with occurrence 1 to `extract_markdown_section`, only when it starts with `#`.
- `resolve_section_range` tries four tiers in order: raw equality (`src/tools/file_summary/file_summary.rs:391`), stripped equality, which is case-sensitive (`file_summary.rs:402`), case-insensitive prefix (`file_summary.rs:421`) and case-insensitive substring (`file_summary.rs:439`).
- A heading spelled `## now` misses tiers 1 and 2. Tier 3 matches every heading that starts with `now`; with occurrence 1 it takes the first in document order, here `## Nowhere`.
- The writer takes another path: `now` replaces the section through `replace_section`, and the test `entry_section_names_the_section_replace_section_finds` (`src/memory/intent/boxes.rs:1026`) pins that both agree on the names. `show` does not use that locator, so `show` and `now` can pick different sections in one entry.

Measured 2026-11-21: `git grep -nE "^#{2,6} +[^A-Za-z]*[Nn][Oo][Ww][^A-Za-z]*$" -- docs .codescout`, with the canonical `## Now` and `### Now` lines removed, gives no line; two files hold a canonical Now heading.

## Evidence

The guard in `show` already keeps the bare name `Now` away from the reader (`src/cli/boxes/read.rs:361`, comment on `## Nowhere`). It does not help here, because `entry_section` returns a `#`-spelled subject whenever the entry has any Now heading, whatever its case.

Found by the whole-branch review of `feat/box-core-part-1-20261121`, by tracing the tiers, not by a run.

## Hypotheses tried

1. **Hypothesis:** the `starts_with('#')` guard stops the fuzzy tiers from taking a wrong heading. **Test:** read the guard and the four tiers. **Verdict:** rejected for non-canonical spellings; it covers only the entry that has no Now heading at all. **Evidence link:** Evidence, first paragraph.

## Fix

`show` no longer builds the heading from `entry_section`'s canonical spelling. The new `entry_section_heading` (`src/memory/intent/boxes.rs`, next to `entry_section`, which now calls it) picks the Now heading with `entry_section`'s own predicate and returns the heading the entry has. `show` (`src/cli/boxes/read.rs`) passes the reader that heading's raw text and its number among the headings with the same raw text, so tier 1 of `resolve_section_range` (raw equality) matches it. The writer `now` finds the section with `locate` in the same way. The guard for an entry with no Now heading is kept: the bare name is not asked of the reader.

One difference stays: an entry with two Now headings at one level. `show` takes the first; `now` refuses ("found 2 times"). It was so before this fix.

## Tests added

- `show_takes_the_now_heading_the_entry_has_not_the_first_that_starts_with_now` (`src/cli/boxes/read.rs`): the body of this file's Symptom prints `real`.
- `show_of_a_now_heading_in_capitals_takes_the_top_level_section_over_its_child`: a `## NOW` heading over a child `### Now` prints the top-level section.

Both were red on the old code and green after the fix (implementer's RED and GREEN output; the whole-branch reviewer traced both through the four tiers). The merged commit passes `./scripts/gate.sh`: Python 2253 passed, fmt, clippy, lean and default lanes exit 0.

## Workarounds

`codescout box <key> show <entry> --full` prints the whole entry. `--section` goes through the same fuzzy reader and has the same hazard.

## Resume

None. Fixed; archive this file once the fix is verified on `experiments`.


## Fix provenance

- **SHA:** `725cc06a0` (`experiments`)
- **patch-id:** `905627db92888e4f211b2a57d3f9465a0dc17529`

## References

- `src/cli/boxes/read.rs`, `src/memory/intent/boxes.rs`, `src/tools/file_summary/file_summary.rs`
- `docs/superpowers/plans/2026-11-21-box-core-part-1-reads-and-card.md`, Task 3
