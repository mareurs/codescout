---
kind: entry
status: done
title: '`append_entry`''s `anchor_heading` is implemented but not advertised in the `artifact` schema'
closed: 2026-08-18
created: 2026-08-18
entry_kind: friction
status_since: 2026-08-18
archived: 2026-12-01
---

## F-1 — `append_entry`'s `anchor_heading` is implemented but not advertised in the `artifact` schema

**Observed:** 2026-08-18, prompt-surface audit — reserving [[reconnaissance-patterns:R-106]] in `docs/trackers/reconnaissance-patterns.md`.

**When:** Called `artifact(action="append_entry", id=…, id_prefix="R")` to reserve an id, intending to hand-write the `## R-106 — …` section.

**Expected:** The `artifact` tool schema documents `append_entry` thoroughly — `entry`, `entry_collection`, `id_prefix` and `cites` are all described at length (the `entry_collection` description alone is 496 chars and walks through the prose-ledger reservation flow).

**Got:** The response's `next_step` read: *"Next time, pass `title`, `body` and `anchor_heading` to have the server write it and remove that failure mode entirely."* `anchor_heading` is **not a declared property** of the `artifact` input schema — verified against the live `tools/list` dump, which has 51 properties and no `anchor_heading`. `title` and `body` are declared, but described as `"create: artifact title"` / `"create: markdown body"`, with nothing connecting them to `append_entry`.

The parameter is real and load-bearing: `src/librarian/tools/append_entry.rs:34` declares `anchor_heading: Option<String>`; lines 112–132 require all three fields together and refuse a partial set naming what is missing; `src/librarian/catalog/augmentation.rs:836–1088` writes a `def_re`-conformant `## <ID> — <title>` heading at the ledger's own level, validates that the anchor exists verbatim, and writes nothing at all on a bad anchor (pinned by `a_bad_anchor_writes_nothing_at_all_not_even_the_high_water_mark`).

**Probable cause:** The `d3c1e6ed` / `f19d5296` / `758b37dc` line of work made uncitable entries a first-class concern and added the server-side section writer as the structural fix. The tool schema was not updated in the same commit, so the prompt-surface review that `src/prompts/README.md` mandates for "any change to tool behavior or signatures" did not run.

**Why this is the sharp end:** this is the one path that structurally *cannot* produce an uncitable entry, and it is discoverable only by first doing it the fallible way and reading the follow-up hint. Every agent that reserves-then-hand-writes is executing the exact failure mode the feature exists to remove. Measured cost of that mode, from the same work stream: 13 ledgers across five repos carrying entries their body never defines, the largest at 64 of 68, and one namespace resolving to nothing against 117 live citations.

**Workaround:** Use it regardless — it is accepted despite being undeclared. This entry was written with it, which is also the confirmation that the path works end to end.

**Severity:** high — a correctness feature invisible on the only surface an agent reads.

**Status:** fixed-verified — declared in `01194e21`, pinned by `server::tests::artifact_advertises_the_append_entry_section_writer` (mutation-verified: renaming the schema key makes it fail). Gate green, 4,164 passing.

**Fix idea / Pointer:** Declared `anchor_heading` in `Artifact::input_schema()` and re-scoped the `title`/`body` descriptions to name their `append_entry` role. Bug file: `docs/issues/archive/2026-08-18-append-entry-body-writer-undeclared-in-artifact-schema.md` (archived; the earlier pointer here named a slug that was never created). The +808 chars breached `TOOL_SURFACE_CHAR_BUDGET` and were paid by compressing the injected `workspace` description — see the spec, `docs/superpowers/specs/2026-08-18-tool-surface-budget-design.md`.

**Index row:** | F-1 | 2026-08-18 | high | prompt-surface | fixed-verified | `append_entry`'s `anchor_heading` is implemented but not advertised in the `artifact` schema |
