---
id: d1a83b696e0aaffe
kind: bug
status: fixed
title: 'BUG: artifact(get) reports a doubly-defined heading as `heading_missing`, in a response whose own heading map lists it twice'
tags:
- librarian
- artifact-get
- error-diagnosis
- headings
closed: 2026-08-27
opened: 2026-08-27
owner: marius
related:
- docs/issues/2026-08-27-identical-headings-make-a-section-permanently-unaddressable.md
severity: medium
---

# BUG: artifact(get) reports a doubly-defined heading as `heading_missing`, in a response whose own heading map lists it twice

## Summary

`artifact(action="get", heading=X)` returns `body_meta.heading_missing: true` when `X`
matches **several** headings. "Missing" is the opposite diagnosis: it sends the caller
looking for a heading that is present more than once. The same response's
`preview.headings` array lists both occurrences, so the payload contradicts itself. The
read surface also never received the `occurrence` selector that `164c8bd6` added to the
write surfaces, so there is no way to ask for one of them.

## Symptom (Effect)

```
artifact(action="get", id="01291679a5ee4707", heading="### The ask")

  preview.headings:  … {"level":3,"text":"The ask","line":642} …
                     … {"level":3,"text":"The ask","line":797} …
  body:              ""
  body_meta:         {"line_count":0, "bytes":0,
                      "heading":"### The ask", "heading_missing": true}
```

The call succeeds (`isError: false`, no `error` key). Nothing in the response says
"ambiguous".

## Reproduction

`git rev-parse HEAD` → `550b6bb5` (branch `experiments`), against a binary built from it.

```
artifact(action="get", id="01291679a5ee4707", heading="### The ask")
```

`docs/trackers/capability-proposals.md` defines `### The ask` once per CAP entry
([[capability-proposals:CAP-7]], [[capability-proposals:CAP-8]], [[capability-proposals:CAP-10]], [[capability-proposals:CAP-11]]) — correct per-entry template structure, not a defect in
that file. Any artifact with a repeated heading reproduces it.

## Environment

Linux, branch `experiments`, codescout MCP over stdio, project `codescout`.

## Root cause

Three frames, and the information is discarded at the middle one.

1. `resolve_section_range` (`src/tools/file_summary/file_summary.rs`) distinguishes the
   two states correctly: `heading '<X>' found N times (lines …)` for ambiguity, `heading
   '<X>' not found` for a genuine miss. Both are `RecoverableError`.
2. `find_heading_section` (`src/librarian/tools/get.rs:26-30`) calls
   `extract_markdown_section(body, query).ok()`. **`.ok()` collapses every `Err` to
   `None`**, erasing which of the two it was.
3. `get.rs:503-511` maps `None` to `json!({"heading": name, "heading_missing": true})` —
   one label for both states, and it names the one that is false.

The plural form has the same shape: `get.rs:512+` accumulates a `missing` list from the
same `Option`.

This is adjacent to a known, deliberate design choice rather than a violation of one.
`src/usage/db.rs:288-290` already documents that `artifact(get)` "swallows the same miss
into `body_meta.heading_missing` and stays success", unlike `read_markdown` /
`edit_markdown` which raise. Staying success is fine; **labelling ambiguity as absence is
not**, and the two are separable.

## Evidence

### Positive controls — it is duplication, not encoding

The heading contains an em-dash and an apostrophe in the case where it was first noticed
(`### BL-43 — complete BL-41's coverage: …`), so character mismatch was the competing
explanation. Two controls against the same artifact, 2026-08-27:

| query | unique? | em-dash | apostrophe | result |
|---|---|---|---|---|
| `### BL-44 — a params row can drift …` | yes | yes | no | resolves, `bytes` > 0 |
| `### BL-1 — … the overflow hint's own recovery works` | yes | yes | **yes** | resolves, `bytes: 103` |
| `### BL-43 — complete BL-41's coverage: …` | **no, ×2** | yes | yes | `heading_missing: true` |

Encoding is ruled out; duplication is the discriminator.

### Cost, observed

This cost a real detour. Diagnosing the duplicate `### BL-43` in
`docs/trackers/open-issue-work-queue.md` began by trying to read it; `heading_missing`
read as "the heading was renamed or I mistyped it", and the next several calls went
looking for a string that was sitting there twice. The heading map in the *same*
response would have answered it immediately, had anything pointed at it.

## Hypotheses tried

1. **Hypothesis:** the heading string is mistyped, or its em-dash/apostrophe differ from
   the file's. **Test:** two unique-heading controls from the same artifact, one carrying
   an apostrophe. **Verdict:** rejected — both resolve.
2. **Hypothesis:** `artifact(get)` uses `resolve_section_range` and the ambiguity error is
   propagated. **Test:** read `find_heading_section` and the call site.
   **Verdict:** partly — it *does* reach `resolve_section_range` via
   `extract_markdown_section`, but `.ok()` at `get.rs:27` discards the error before the
   caller can distinguish it.

## Fix

**Shipped 2026-08-27** — `25fe3fb5` (`experiments`), patch-id
`95e0f2047c6e29cbee2b38ebb3a9f8041af6268e`. All three steps landed.

The discriminant rides on the **error**, not on its message text: `dup_error` attaches
`heading_ambiguous` + `occurrences` through `RecoverableError::with_extra`, which already
existed and is chainable. `find_heading_section` returns the error instead of an `Option`,
and a new `heading_miss_meta` helper reads the extras back. Parsing the message would have
worked and would have been wrong — the message is prose and its wording is not a contract.

One thing the plan under-specified: the plural `headings` selector takes **bare strings**,
so there is nowhere to put a per-member `occurrence`. Resolved by reporting an ambiguous
member under `headings_ambiguous` (with its line numbers) rather than folding it in with
the absent ones, and pointing the caller at the singular `heading` + `occurrence` to
actually read one. The distinction is what the test pins; the reach is what the singular
form provides.

**A budget gate fired, and paying it improved the change.** `tool_surface_under_budget`
refused the commit at +193 chars over 56266, with "Do NOT raise the budget — find the
bytes." The bytes came from this change's own two additions to `artifact`, already the
largest of the 26 tools at 13249 chars. The principle that settled *which* bytes: a tool
schema is advertised on **every** request — a fixed tax paid by all callers — while an
error hint is paid only by the caller who hits the case. So the teaching sentence
("identical headings admit no distinguishing query") stays in the runtime hint, where it
already lived, and the schema only names the parameter and its observable effect. It had
been duplicated into both. Headroom afterwards: **28 chars** — the next schema addition
hits this gate immediately.

1. Stop discarding the distinction. Have `find_heading_section` return the
   `RecoverableError` (or a small enum) rather than `Option`, so `get.rs:503-511` can tell
   the two apart.
2. Emit `heading_ambiguous: true` alongside the occurrence count and their line numbers —
   the data is already in `resolve_section_range`'s error. Keep `heading_missing` for the
   genuine miss. Staying `isError: false` is correct and should not change.
3. Accept `occurrence` on `artifact(get)`'s `heading` (and per-entry in `headings`),
   mirroring what `164c8bd6` added to `edit_markdown` and `body_edits`. The resolver
   already supports it; only this entry point does not pass it. Without step 3 a caller
   can be *told* the heading is ambiguous and still have no way to read either section.

Steps 1–2 fix the false statement; step 3 makes the surface usable. Step 3 without 1–2
would leave a caller guessing that `occurrence` is even relevant.

## Tests added

Four, in `src/librarian/tools/get.rs`, each with its mutation control named before the
run:

- `duplicate_heading_reports_ambiguous_not_missing` — asserts `heading_ambiguous`, asserts
  `heading_missing` is **absent**, and asserts both line numbers arrive in document order.
  The occurrences are checked structurally (length 2, strictly increasing) rather than by
  literal line number, because the frontmatter-stripping frame is exactly what this bug's
  sibling is about and hard-coding it would couple the test to the thing still in dispute.
- `absent_heading_still_reports_missing_not_ambiguous` — the over-correction guard.
- `heading_with_occurrence_returns_the_named_match` — the reach, not just the report.
- `multi_heading_selector_separates_ambiguous_from_missing` — the plural path.

The pre-existing `heading_missing_sets_meta_flag` (`get.rs`) still passes unchanged, which
is the guard that the genuine-miss contract did not move.

**Mutation verification — blast radius predicted before each run, and matched exactly:**

1. Rename the `occurrences` extra at its source (modelling the pre-fix world where the
   resolver carries no discriminant): the singular and plural ambiguity tests fail; the
   absent-heading and occurrence tests correctly stay green. The plural failure prints the
   pre-fix behaviour verbatim — `headings_missing: ["## A", "## Nowhere"]`, the ambiguous
   member filed as absent.
2. Pass `None` instead of `a.occurrence`: **only** the occurrence test fails — and the
   compiler independently flags `field occurrence is never read`, a second signal that the
   threading is load-bearing rather than decorative.

Gate: `cargo fmt` clean, `cargo clippy --all-targets -- -D warnings` clean, `cargo test`
4628 passed / 0 failed / 46 ignored.
## Workarounds

- Read the `preview.headings` array in the same response — it lists every occurrence with
  its line number, and is populated even when `body` comes back empty.
- Read the section by line slice instead: `artifact(action="get", start_line=N,
  end_line=M)`. Note the frame — those line numbers are **body-relative** while
  `grep -n` on the file is file-relative, differing by the frontmatter length.
- To *edit* rather than read, `body_edits` already accepts `occurrence` as of `164c8bd6`.

## Resume

**Live-verified 2026-08-27, 18:48 EEST** — nothing outstanding.

Freshness on three axes before trusting the probes: build (`target/release/codescout`
18:47:04, after `60df0d76` at 18:46:02), distribution (`~/.cargo/bin/codescout` is a
symlink to that path; `heading_ambiguous` present when grepped *through* the link, the
superseded `edit_file with start_line` hint at **0**), process (serving pid 485246 started
18:47:41, identified by walking the parent chain rather than guessing among the live
`codescout` processes).

The probe named above, on the wire:

```
artifact(get, id="01291679a5ee4707", heading="### The ask")
→ body_meta: { heading_ambiguous: true,
               occurrences: [642, 797, 1148, 1214],
               heading_hint: "Pass occurrence=N to target one (1-indexed, here 1..=4) …" }
```

Was `heading_missing: true`. Two things beyond the fix as specified:

- It reports **four** occurrences where the response's own `preview.headings` shows only
  two — that array truncates at 40 of this file's 51 headings (`headings_truncated:
  true`). The error is now *more* complete than the preview that made the original
  diagnosis confusing.
- `occurrence=2` returns [[capability-proposals:CAP-8]]'s section (648 bytes, 13 lines, no ambiguity flag),
  confirming the selector reaches a specific match rather than merely reporting that
  several exist.
## References

- `src/librarian/tools/get.rs:26-30` — `find_heading_section`, the `.ok()` that erases the distinction
- `src/librarian/tools/get.rs:503-511` — the `None` arm that names it `heading_missing`
- `src/librarian/tools/get.rs:815` — `heading_missing_sets_meta_flag`, the genuine-miss test
- `src/usage/db.rs:288-290` — the comment documenting that `artifact(get)` swallows the miss and stays success
- `docs/issues/2026-08-27-identical-headings-make-a-section-permanently-unaddressable.md` — the write-surface half, fixed in `164c8bd6`; this is the read surface it did not reach
