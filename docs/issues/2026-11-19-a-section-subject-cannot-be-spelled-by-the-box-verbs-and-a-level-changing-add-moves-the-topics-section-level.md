---
id: '652dfc65fabfbd53'
kind: bug
status: fixed
title: An `add` spelled `## X` on a topic whose sections are `###` moves the topic's section level, and the box verbs `now` and `close` cannot spell the level their refusal asks for
owners:
- marius
tags:
- cluster/addressing-without-an-escape-hatch
closed: 2026-11-20
opened: 2026-11-19
severity: low
unverified: 'Not established after the fix: the text of rulings R8 and R9 was taken from the SDD ledger of step 1 and not re-read in the spec; `memory(action="edit", box=...)` reaching a `Now` at another level was not tried (the fix makes `now` reach it). The heavy Python suites, server-stack and the local ONNX path are outside the local gate (CI covers them).'
---

# BUG: an `add` spelled `## X` on a topic whose sections are `###` moves the topic's section level, and the box verbs `now` and `close` cannot spell the level their refusal asks for

## Summary

A section subject spelled with `#` marks names its level (ruling R8), and a section that does not exist is created at the level the subject spells, or at the topic's level when bare (R9). An `add` with `## X` on a topic whose sections are `###` therefore creates a level-2 heading, which is now the shallowest heading: `topic_level` becomes 2, every bare subject of the existing `###` sections is refused with "spell the level", and the `sections=` filter boundary (`src/memory/filter.rs`) moves with it. Separately, `box_now` and `box_close` pass the fixed subjects `Now` and `Closed`; on an entry whose `Now` exists only at another level, the refusal tells the agent to spell `### Now`, which the agent cannot pass, so that entry can never take `now`.

## Class fit

The scheme that names a section accepts a bare name or a spelled one, and the box verbs fix the subject text, so on an entry whose heading level differs from the topic's the input the refusal asks for (the spelled level) is unrepresentable through that verb. That is the trait of this class: an addressing scheme with no escape for a token it makes unrepresentable. It differs from the class's other members in that the second half is a refusal hint that names a call the caller cannot make, and the first half is a write that moves the namespace it then refuses to address.

## Symptom (Effect)

Measured 2026-11-19 (probe below), on `"# T\n\n### A\n\na body\n\n### B\n\nb body\n"`:

1. `append_to_section(doc, "## X", "x body")` answers ok and gives `"# T\n\n### A\n\na body\n\n### B\n\nb body\n\n## X\n\nx body\n"`.
2. `replace_section` of that content with the bare subject `A`:

```
section "A" exists only as a level-3 heading (line 3), not at this topic's section level 2 — hint: spell the level, e.g. `### A`, or choose another name
```

The same bare subject on the document before the add finds `A`.

3. `filter_sections(content, &["A"]).matched` is `true` before the add and `false` after it.

4. The box case, on an entry body `"# E\n\n## Goal\n\ng\n\n### Now\n\nstate\n"`, `replace_section(doc, "Now", "x")` (what `box_now` calls):

```
section "Now" exists only as a level-3 heading (line 7), not at this topic's section level 2 — hint: spell the level, e.g. `### Now`, or choose another name
```

`memory(action="now", box=...)` has no parameter through which the agent can pass `### Now`.

No data is lost, and the refusals are clear.

## Reproduction

Measured 2026-11-19 on the branch `feat/memory-intent-core-20261119` at `502a45131`, with a scratch test appended to `src/memory/intent/text.rs` (not committed; removed after the run, `git status` clean afterwards):

```
TMPDIR=/var/tmp/sdd-bugs scripts/with-slot.sh cargo nextest run --workspace --no-default-features --no-capture -E 'test(probe_items_1_2_3)'
```

It called `append_to_section`, `replace_section` and `filter_sections` on the documents above and printed the results quoted. The refusal for the box case was measured on the pure function, not through `memory(action="now", box=...)`.

## Environment

Linux, Rust workspace, lean build, pure functions on strings.

## Root cause

Re-read by the filer on 2026-11-19 at `502a45131`:

- `topic_level` (`src/memory/intent/text.rs:128-135`) is the shallowest heading level from 2 down, over `parse_all_headings`. Adding a `##` heading to a `###` topic lowers it.
- `append_new_section` (`:360-384`) keeps a spelled subject as the heading (the `heading_level(subject).is_some()` branch) and uses `topic_level` only for a bare one.
- `locate` (`:159`) refuses a bare subject that exists at one level other than `topic` (the refusal at `:209-221`, text "spell the level, e.g. ...").
- `box_now` (`src/memory/intent/boxes.rs:349`) and `box_close` (`:390`) call `replace_section(body, "Now", content)` and `replace_section(body, "Closed", content)` with the subject fixed in the source; the caller supplies only `content`.
- `boundary_level` (`src/memory/filter.rs:50`) is the same shallowest-level rule for the `sections=` filter, so it moves with the add.

Rulings R8 and R9 are those of the spec `docs/superpowers/specs/2026-11-19-memory-intent-core-design.md` as recorded in the SDD ledger; their text was not re-read for this file.

## Evidence

The measurement above.

## Hypotheses tried

None beyond reading the code. Source: Task 1 review and the final review, `.superpowers/sdd/2026-11-19-memory-intent-core-step-1/progress.md` (git-ignored).

## Fix

Fixed 2026-11-20 by the [[capability-proposals:CAP-14]] step-3 branch, merged into `experiments`. Both decisions the first draft of this section left to the operator were settled:

- **R2.** An `add` or `replace` of a missing section whose subject is spelled shallower than the topic's sections is refused, naming the bare form. A subject at the topic's level or deeper is still allowed. So an `add` of `## X` on a `###` topic can no longer move `topic_level`.
- **R3.** `box_now` and `box_close` spell the shallowest level that holds `Now` or `Closed` in the entry (`entry_section` in `src/memory/intent/boxes.rs`), and the bare name when the section is absent. The `text.rs` API did not change.

Cost accepted: an entry that holds the same name at two levels follows the shallowest one, and an agent that meant to restructure a topic through `add` gets a refusal.

## Tests added

In `src/memory/intent/text.rs`: `an_add_spelled_shallower_than_the_topics_sections_is_refused`, `a_level_6_section_offers_no_deeper_heading`. In `src/memory/intent/boxes.rs`: `entry_section_spells_the_shallowest_level_the_entry_has_the_name_at`, `entry_section_names_the_section_replace_section_finds` (pins the spelling to `locate`'s name rule on case, whitespace and inline formatting). Through the MCP tool, in `src/tools/memory/tests/intent.rs`: `now_and_close_reach_sections_at_a_deeper_level_than_the_entrys`.

Verified: the full local gate (`./scripts/gate.sh`) on the merge commit before the fast-forward, 2026-11-20: the FMT, CLIPPY, LEAN and DEFAULT lanes exit 0 and Python passes 2090 tests. Not covered by the local gate: the heavy Python suites, server-stack and the local ONNX path.

## Fix provenance

- **SHA:** `f6a916836` (`experiments`)
- **patch-id:** `ef1bb364328a`
- **SHA:** `97aa731f7` (`experiments`)
- **patch-id:** `8022acb0d2de`
- **SHA:** `d18de76a3` (`experiments`)
- **patch-id:** `4d9bf5cdadfd`

The three commits reached `experiments` through a no-fast-forward merge of the branch `fix/memory-intent-bugs-20261120`. The merge commit's own patch-id is not cited.

## Workarounds

Spell new sections at the topic's own level (`### X` on a `###` topic). For a box entry whose `Now` is at another level, edit the entry file directly (`memory(action="list", box=...)` gives its path). `memory(action="edit", box=...)` may also reach it: not tried.

## Resume

None. The bug is fixed. A related follow-up (box-path line numbers; an entry titled `# Now`) is filed as a separate bug record.

## References

- `src/memory/intent/text.rs`, `src/memory/intent/boxes.rs`, `src/memory/filter.rs`
- `docs/superpowers/specs/2026-11-19-memory-intent-core-design.md` (R8, R9)
- `docs/issues/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (the branch that found it)
- `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`
