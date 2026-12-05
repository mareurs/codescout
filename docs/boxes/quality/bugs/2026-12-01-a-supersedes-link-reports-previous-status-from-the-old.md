---
kind: entry
status: fixed
title: a supersedes link reports previous_status from the old-catalog row, not from the file it rewrote, so a stale row gives a status the document never had
closed: 2026-12-05
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-05 open -> fixed codescout:af8b5f36-00af-4fbe-a91b-9d57902ffc79'
severity: low
status_since: 2026-12-05
unverified: 'Measured in a unit-test fixture (Artifact::call over an in-memory old catalog whose row status was never synced with the file), not through the live MCP server. Not measured: how often a real session links a document whose status was changed outside the catalog (a hand edit, a pull) before the next reindex.'
---

## Summary

`doc(action="link", rel="supersedes")` rewrites the destination file's `status` to `superseded` and answers `superseded.previous_status`. That value is the `status` of the destination's old-catalog row, not the status the file held before the write. When the row is stale (the file's status changed with no reindex), the answer gives a status the file did not have. On the derived path, where `get` and `find` read the status from the file, the link answer can disagree with what the caller just read.

## Symptom (Effect)

The destination `docs/specs/prior-plan.md` holds `status: draft` in its frontmatter. Its old-catalog row holds `status: active` (the test row builder's default, never synced). The link answer, from the G6 sweep fixture (`src/librarian/tools/g6_sweep_tests.rs`, call `link` with `src_id: "new-plan"`, `dst_id: "prior-plan"`, `rel: "supersedes"`), on the derived path:

```
"link": {
  "ok": true,
  "superseded": {
    "rel_path": "docs/specs/prior-plan.md",
    "status": "superseded",
    "previous_status": "active",
    "key": "prior-plan"
  },
  "text_twin": "written",
  "key": "prior-plan",
  "rel_path": "docs/specs/prior-plan.md"
}
```

The file's status before the write was `draft`. The answer says `active`.

## Reproduction

At `12c4c2257` (branch `feat/e4c2-contract-20261120`): in `src/librarian/tools/g6_sweep_tests.rs`, print `outputs["link"]` in `no_derived_path_output_names_a_document_by_hex_or_absolute_path`, or read the failure dump of any red run of that test. Run with `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib g6_sweep -- --nocapture`. The fixture builds the old rows with `TestArtifactRowBuilder` (`src/librarian/catalog/artifact.rs:49`, `status: "active"`) and the files with their own statuses.

## Environment

Linux; the unit-test harness (`derived_ctx`, in-memory old catalog, a plain session in an opted-in checkout). Measured 2026-11-20 during E4c-2 Task 7.

## Root cause

`src/librarian/tools/link.rs:186` reads the destination with `artifact::get(&cat, &dst_write_id)`, a row of the old catalog. `src/librarian/tools/link.rs:192` takes `let previous_status = dst.status.clone();` from that row. `src/librarian/tools/link.rs:328` puts it in the answer as `superseded.previous_status`. The file is read only later, inside `update::write_field_to_frontmatter` (called at `src/librarian/tools/link.rs:223`), which writes `status: superseded` and does not hand the old value back. Afterwards `src/librarian/tools/link.rs:300-303` upserts the same stale row with only `status` and `updated_at` changed. Read from the code on 2026-11-20 and measured in the fixture above (the answer shows the row's `active`, not the file's `draft`).

## Evidence

### The fixture output

Quoted under Symptom. The fixture file's frontmatter is `status: draft` (`spec_text("Prior plan", "draft", ...)` in `src/librarian/tools/g6_sweep_tests.rs`). The row's status is the builder default `active`.

## Hypotheses tried

1. **Hypothesis:** `previous_status` comes from the old-catalog row, not from the file. **Test:** a fixture whose row and file disagree. **Verdict:** confirmed. **Evidence:** "The fixture output".

## Fix

Open; not fixed. Owner: no plan names it; owner unknown. The E-plan scout's E6 section (`docs/research/2026-11-15-artifact-identity-plan-e-scout.md:362-375`) changes `doc(link)` to "write the line only" and stops old-catalog writes, but it does not say where `previous_status` would be read. The E4c-2 plan's R1 "Out" list does not name it. A direct fix: read the status from the destination file's frontmatter before `write_field_to_frontmatter` runs (or have that function return the value it replaced), and report that.

## Fix provenance

None: the bug is open and no commit fixes it.

## Tests added

N/A: not fixed. The G6 sweep fixture reproduces it, but no test asserts `previous_status`.

## Workarounds

Run `librarian(action="reindex")` before a `supersedes` link on a document whose status was changed outside the catalog. Or read the document's status with `doc(action="get")` first and trust that over the link answer.

## Resume

Write a test in `src/librarian/tools/write_result_derived_tests.rs`: an opted-in checkout whose destination file says `status: draft` and whose old row says `active`; link `supersedes`; assert `superseded.previous_status == "draft"`. It fails today. Then decide the owner (E6 or a small fix now).

## References

- Found in E4c-2 Task 7 (the Task 7 report, Concerns item 2, was in the git-ignored SDD workspace, removed after the landing; the facts are restated above).
- Related, different case: `docs/issues/archive/2026-11-20-a-lone-stale-old-catalog-row-resolves-a-key-to-the-stale-id-so-a-write-by-key-reaches-a-dead-row.md` (a stale row chosen as the write target; here the target is right and only a reported value is stale).

## Closed

Gone with the old catalog (E8-5). previous_status is now the status of the derived index row read at resolve time (link_derived.rs, WriteTarget.row), not a catalog row that no reindex had synced.

Evidence: a new test (11ad8fcd0) gives the destination file `status: draft` and the answer says `draft`; a constant `previous_status` makes it red. 28 link_derived tests pass.

Limits: a hand edit of the destination between the resolve and the write is not covered; that window is one call long. Measured in a unit fixture, not through the live MCP server. The full gate was not run for this test-only commit; a peer's uncommitted timing edits sit in doctor.rs.
