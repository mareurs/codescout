---
kind: entry
status: open
title: A multi-line `old_string` failed as "not found" on text that was verbatim present, and the error cannot tell a bad needle from a bad haystack
created: 2026-08-17
entry_kind: friction
status_since: 2026-08-17
---

### U-40 — A multi-line `old_string` failed as "not found" on text that was verbatim present, and the error cannot tell a bad needle from a bad haystack

**Valid:** dated 2026-10-01

**Observed:** 2026-08-17, adding a paragraph to `src/prompts/guides/iron-laws-detail.md`
after the "Bounded LHS is allowed" block.

**Call:** `edit_markdown(action="edit", heading="## Iron Law 3: …", old_string=<three
lines copied out of the file>, new_string=<the same three lines plus a new paragraph>)`.

**Got:**

```
old_string not found in section '## Iron Law 3: `run_command` output → buffer, not pipe'.
The text must match exactly (whitespace-sensitive).
scoped_miss_tier: "no_close"
```

Those three lines had just been read twice — once by `grep` against the file, once by
`get_guide("iron-laws-detail")` off the wire. They were verbatim present.

**Cause — mine, not the tool's, and that is the point.** The `old_string` reached the
server carrying literal `\n` two-character sequences instead of newlines, so it genuinely
was not in the file. A **single-line** anchor succeeded on the next call.

**Why it is still a friction.** The message and the remedy point in opposite directions.
*"not found … must match exactly (whitespace-sensitive)"* describes a haystack that moved,
so the reflex is to re-read the file — which I did, twice, and both reads *confirmed* the
text was there, which made the tool look wrong rather than the query. Nothing in the
response separates "your needle is malformed" from "the file changed".
`scoped_miss_tier: "no_close"` is the one field that does separate them, and it is
undocumented: a near-miss means the file drifted; `no_close` on text you just read means
your string is corrupt. The signal exists and says nothing to the reader.

**Verified, not assumed.** Two rival hypotheses: (H1) `edit_markdown` rejects multi-line
`old_string`; (H2) the escaping was mine. Probe — a two-line `old_string` with real
newlines against a scratch `.md` outside the project. It succeeded and replaced both
lines, refuting H1. Filing H1 as a tool bug would have been a false report against a tool
that behaved correctly; the probe cost two calls and one scratch file, deleted after. See
[[reconnaissance-patterns:R-101]] for the general form — name what the rival hypothesis predicts before recording a
verdict.

**Fix idea.** Make `no_close` self-describing instead of a raw tier name: when the miss is
`no_close` **and** the `old_string` spans more than one line, say which of the two causes
is likelier and name both. Exactly the shape of [[codescout-usage-frictions-2026-q2:U-39]] one tool over — the zero was right,
the silence about *why* was the defect.

**Also observed in the same act.** `append_entry`'s `next_step` said the heading must be
`## U-40 — <title>` (H2). This ledger's own augmentation prompt mandates
`### U-N — <title>` (H3), all 36 existing entries use H3, and `docs/TAXONOMY.md` says H3.
The resolver's `def_re` does not anchor on `#`, so both levels resolve — but an agent that
follows the response boilerplate writes a heading inconsistent with every sibling. The
generic hint should defer to the ledger's own convention, or say "match the surrounding
entries".

**The heading half is fixed — `bf485a00` (experiments, patch-id `c38669e53483eae178d772e0ec84a03df2c68792`).** `allocate_entry_id` now returns
the level the ledger's own entries use — the *mode* of `^#{1,6} PREFIX-N` over the body it
already scans for `body_max`, so a stray heading at another depth cannot decide the level
for every future entry — and `append_entry` phrases the hint with it. Where the body heads
nothing there is no level to observe, and the hint now says its suggestion is a DEFAULT
instead of sounding certain. Promoted to a standing rule the same day: Anti-Pattern 5,
*Asserting a Convention the Tool Never Read*, in `docs/PROGRESSIVE_DISCOVERABILITY.md` —
the file `CLAUDE.md` requires reading before adding or modifying any tool.

**Re-checked 2026-10-01 — the `no_close` half is narrower than this status says, and not closed.** `diagnose_scoped_miss` (`src/tools/markdown/edit_markdown.rs`) now gives each cause its own tier and wording: `visible_drift` (a `want`/`have` diff headed *did it change since you read it?*), `whitespace_invisible`, `no_similar_match` (*nothing scored above 0.5 similarity*), `old_string_empty`, `old_string_too_large`, `old_string_longer_than_section`, and the two section caps. Of these, `visible_drift` and `no_similar_match` were observed in a live session the same day. So "a malformed needle and a moved haystack in identical words" is no longer true, and `no_close` is now spelled `no_similar_match`. What is still absent is the case this entry was bitten by: nothing detects literal two-character `\n` sequences in `old_string` (a search of that file for backslash or escaped-newline handling finds none), so that needle lands in `no_similar_match`, whose hint still says to verify the heading or re-read the section. `scoped_miss_tier` remains undocumented to the caller.

**Status:** open — the heading half is fixed. The `no_close` half, which is the primary
friction above, is partly fixed (checked 2026-11-02 by reading the code, not run): `diagnose_scoped_miss` (`src/tools/markdown/edit_markdown.rs`) now gives separate tiers (`old_string_empty`, `old_string_too_large`, `section_too_many_lines`, `old_string_longer_than_section`, `no_similar_match`, `whitespace_invisible`, `visible_drift`), and tests in `src/tools/markdown/tests.rs` pin some of them. Still open: nothing detects an `old_string` that carries a literal backslash-n, which was the actual cause here, so such a needle gets the generic wording that blames the haystack, and `scoped_miss_tier` remains undocumented to the model.
