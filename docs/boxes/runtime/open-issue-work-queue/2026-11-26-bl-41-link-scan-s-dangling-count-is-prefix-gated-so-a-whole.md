---
kind: entry
status: done-archived
title: 'BL-41: link_scan''s dangling count is prefix-gated, so a whole namespace can read as healthy'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-41
**Task:** link_scan's dangling count is prefix-gated, so a namespace with zero definitions reports as healthy while every citation of it resolves to nothing
**Status:** done-archived
**Phase:** 1
**Bug:** [[2026-08-18-link-scan-dangling-count-is-prefix-gated-so-a-whole-namespace-reads-as-healthy]]
**Next:** Wire `declared_entry_prefixes` (`src/util/librarian_guard.rs:181`) into `DefinitionIndex::build` so a declared `entry_prefix` marks the prefix known even with zero definitions. Then `a_declared_prefix_with_no_definitions_still_dangles` plus `an_undeclared_prefix_with_no_definitions_stays_suppressed` — both green simultaneously is what proves the discriminator CHANGED rather than loosened — and `dangling_is_prefix_gated` must keep passing unchanged. **Expect the project dangling total to RISE when this lands; that is the fix working, not a regression.** Do NOT delete the gate: without it every `CI-2`/`PR-10` in prose reports broken, which is the advisory-ignored pattern of U-41/U-44. Measured over four backfills: WIN 621->621 and BL 621->622 (gate closed) versus PV 622->574 and A 574->547 (gate open) — same operation, opposite metric, decided only by whether one definition already existed.

### BL-41 — link_scan's dangling count is prefix-gated, so a whole namespace can read as healthy
<!-- audit-doc-refs:ignore-refs `52269554ea4f51a4` — these ids are the SUBJECT of the prose below, not citations: the sentence records that the id DIED. Repointing one rewrites its own claim into something true and meaningless, and there is no inline escape — `backticks` are scanned by design (extract.rs), so a named suppression is the only way to say "mentioned, not cited". -->

**done** `ff088630` — 129 dead `WIN-N` citations moved the project total by zero. The gate is right in intent (it suppresses `CI-2`-shaped prose) and wrong in discriminator: it cannot tell "not a namespace" from "a namespace that is wholly broken". Fixed by gating on the `entry_prefix` **declaration** as well as on observed definitions.

The wiring is the load-bearing choice and it is not the one the bug file proposed: the declaration rides on `DocExtract.declared_prefixes`, populated inside `extract()`, which already holds the whole file text including frontmatter — so **there is no wire for a caller to forget**. Threading it through `DefinitionIndex::build` would have made an omission a silent no-op and touched 11 test call sites. Pinned by an end-to-end test that runs a real row-only body through the real extractor into the real index, the only one of five that fails if either half drops its end.

**Measured, and this entry's own prediction was WRONG** (recorded in the queue table, moved here 2026-09-13 when the Status column became a projection of `params`). The predicted dangling RISE did not happen: on the wire dangling fell **548 → 471**, and **BL-41's own contribution to that fall is ZERO** — the movement is other work's. `link_scan` runs in the MCP server and has no CLI, so the measurement needed `cargo rb` + `/mcp` first. Pre-fix baseline, taken on the old binary right before the rebuild: dangling **548**, ambiguous 410, 3,649 citations, 1,055 artifacts, `edges_added` 0. Coverage completion → **[[2026-11-26-bl-43-complete-bl-41-s-coverage-an-undeclared-undefined:BL-43]]**. Bug file archived; its id was re-keyed `52269554ea4f51a4` → `e891b7c6a5b1dbe7` by the move.

Worth keeping as a shape rather than a number: the fix was correct and the quantity it was argued from was not. A prediction attached to a fix is a separate claim from the fix, and only one of the two was checked before this entry read as finished.
