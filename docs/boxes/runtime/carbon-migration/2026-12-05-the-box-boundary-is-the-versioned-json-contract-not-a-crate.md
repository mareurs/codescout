---
kind: entry
status: promoted
title: The box boundary is the versioned --json contract, not a crate; cs-box waits for a box user outside codescout
closed: 2026-12-08
created: 2026-12-05
entry_kind: decision
log:
- '2026-12-05 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-08 open -> promoted codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-08
---

**What happened or what I chose:** Accepted by the operator on 2026-12-05.
- Every Box v2 surface (`box context`, `ready --claim`, composite templates, `freeze`) is read through the `--json` read contract and its pinned key sets ([[2026-12-07-codescout-publishes-a-versioned-read-contract-for-box]]).
- A separate `cs-box` crate waits until a repository other than codescout uses the box.

**Context:** The external consumer is the first outside reader, and both repositories now test the contract: codescout pins the key sets (`37ce43b24`), and the external consumer asserts the keys and `schema_version` against the live binary (`consumer:6ec84e2`, `consumer:8802ce1`). Inside codescout, `cli` imports `librarian` 253 times and `tools` imports it 14 times, so a crate today is a large cut with no outside consumer to serve.

**Alternatives considered:**
- A `cs-box` crate now (blueprint §7.1). Rejected: no consumer needs it, and the product decision may change its edges.
- No contract; outside readers parse what they find. Rejected: until 2026-12-05 the consumer's History test read captured fixtures (`tests/history-source.test.ts`), which cannot fail when the real output drifts.

**Consequences:** Easier: the box's inside can change while the contract holds. Harder: the box keeps the code-intel dependencies in its build, and every new read surface must extend the pinned key sets.

**Change scenario absorbed:** a box JSON change that would break the external consumer is caught by the pinned-key test before release.

**Revisit when:** the outside-repository box run shows real use ([[2026-12-04-validation-backlog-stage-4b-hard-task-eval-non-codescout-box]]), or a second outside reader appears.

**Confidence:** high.

**Scope:** Covers how box output reaches readers outside the crate. It does not cover the Box v2 data model (kind traits, leaf boxes), which [[2026-12-07-box-v2-is-deferred-kind-traits-leaf-and-composite-boxes]] holds.

**Unanchored:** a boundary rule; its anchor is the read-contract test, `the_read_json_of_decisions_and_timeline_carries_its_schema_version_and_pinned_keys` in `src/cli/boxes/timeline.rs`.

**Why it matters later:** It keeps Box v2 from adding a read surface without a contract.

## Closed

**Promoted to:** knowledge/adr, entry 2026-12-08-the-box-boundary-is-the-versioned-json-contract-not-a-crate.
