---
kind: entry
status: done
title: A differential test for chunk-budget wiring surfaced an unrelated silent-fallback bug in project.toml parse-error handling
closed: 2026-09-18
created: 2026-09-18
entry_kind: win
status_since: 2026-09-18
archived: 2026-11-30
---

## W-6 — A differential test for chunk-budget wiring surfaced an unrelated silent-fallback bug in project.toml parse-error handling

**Valid:** dated 2026-09-18

**Observed:** Writing a differential test for `resolved_chunk_budget` (Task 8,
2026-09-18), the first fixture — `[embeddings]\nmodel = "..."\n` with no `[project]`
table — produced the SAME budget (652) for two roots configured with two
DIFFERENT models. The assertion `assert_ne!` **caught it** (red, not a silent
false-pass), but the cause was one layer removed from what the assertion named:
`ProjectSection.name` is required, so `ProjectConfig::load_or_default` returned
`Err("missing field project")` for both fixtures, and
`resolve_embed_fields_with`'s `root.and_then(|r| ...load_or_default(r).ok())`
turned that into `None` → both roots silently fell through to the built-in
default model.

**Cost:** one probe cycle (a throwaway `cargo run --example` reading
`ProjectConfig::load_or_default` and `RetrievalConfig::from_env_and_project`
directly) to separate "my test fixture is wrong" from "the function under test
is wrong" — resolved in favour of the fixture, but only after checking, not by
assuming. Filed the masking defect itself as `bcb1d662862dbfc9` (archived; scoped out of
Task 8, fixed independently 2026-09-19 in `e635d4dab44a4b`) rather than fixing
it inline, since it's a separate, pre-existing
call site from the sibling bug `f73130523241a666` already fixed for the
workspace-pin memory-read path.

**Why this is a WIN, not just a friction:** the differential-assertion
discipline (two configured values, one `assert_ne!`, established this session
for the hardware-ranking work) is what surfaced a REAL, previously-unfiled bug
as a side effect of testing something else entirely. A single-value assertion
("budget == 1305") would have needed the SAME fix to the fixture but would have
just read as "test passed" once corrected — nothing would have pointed at the
`.ok()` swallow at all.

**Rests on:** `src/tools/memory/tests.rs::resolved_chunk_budget_reflects_the_projects_configured_model`;
bug `bcb1d662862dbfc9` (fixed); the archived sibling `f73130523241a666`.

**Index row:** | W-6 | 2026-09-18 | — | test-design | validated | A differential assertion for one function surfaced an unrelated, previously-unfiled bug (a malformed project.toml silently resolving the default model) as a side effect |
