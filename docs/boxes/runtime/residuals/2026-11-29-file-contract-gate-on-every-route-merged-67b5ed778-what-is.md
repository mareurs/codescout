---
kind: entry
status: open
title: 'File contract gate on every route merged 67b5ed778: what is open and the review findings deferred'
created: 2026-11-29
direction: box
entry_kind: residual
log:
- '2026-11-29 open created codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
- '2026-11-30 edited:claimed_by codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
source: file contract MCP gate gap, SDD run 2026-11-28/29
status_since: 2026-11-29
---

The `files:` contract now gates every status write on every route: CLI `add`, `edit --status` and `close`; the MCP tool `memory(box=...)`; `promote` (its target add and its source close). The gate lives in `librarian::lifecycle::file_contract` and runs inside `box_set`, `box_close_with` and `file_entry_in`. Merged on experiments as 67b5ed778 (16 commits, not pushed). Plan: docs/superpowers/plans/2026-11-28-file-contract-the-mcp-gate-gap.md. It closes the gate-gap item of [[2026-11-28-file-contract-part-2-merged-14b04e19a-what-is-open-and-the]].

Verified: full gate on the tree 2 commits before the merge (only four failures, all of which also fail on the main checkout, see below); on the merged tree clippy over all targets and 1880 lib tests (boxes::, lifecycle::, read_door) pass. Not covered: the three heavy Python suites, server-stack, the local ONNX tests (CI).

**Triage 2026-11-30 (verified at the bytes).** Done on experiments by another session: the promote target remedy (56ce6f65a, `attach_via`, test `promote_refused_by_a_target_contract_names_the_attach_on_the_source_entry`), the stale hash line text (370edcae8), the `supersede` help now says the old-decision close is not gated, a documented decision (6f378178e), and the `doc(create)` rel_path bypass (bug fixed in quality/bugs). Fixed on branch fix/box-contract-residuals-20261130 (not merged): check no longer judges a `promoted` entry against the contract (the first bullet below). Still open: the `supersede` successor refusal still says "add `--attach X` to this call", and `supersede` takes no `--attach` (read, not reproduced; no test pins it). Not done, parked: `close_command` of promote, the edge cases and test gaps below.

**Open, in order of cost**
- A promoted source whose contract binds `promoted` and requires a file fails `check` afterwards: the gate counts the moved files at the close, `check` judges terminal entries with no planned files. Likely end state: `binds()` treats `promoted` as unbound for gate and check (the promote status constant moves into `lifecycle`).
- `supersede` closes each old decision as `superseded` with no gate (its new decision is gated). Also ungated: a raw `codescout call doc update` and a hand edit; `check` reports them.
- Split entries: the add gate asks only for the index entry; children are filed with no gate.
- A refusal for a door-refused file is about 450 characters with the door's agent hint and an absolute path; `scan::portable_reason` is the one-line precedent. The read door is built per call (up to 2 + schemas deny-list resolutions per entry in `check`, estimated, not measured): build it once in `evaluate`.
- `promote` refuses a moved hidden file whose source hash line differs (R11). A stale source line for a name the source contract no longer hashes cannot be cleared by `--attach`: remove the line by hand (`check` reports it); the remedy text should say so.
- Remedy wording: the `supersede` refusal and the promote linked-worktree refusal name `--attach` and `add` forms those verbs do not take. `close_command` of promote prints a close that the gate refuses when the source contract binds `promoted`. `help promote` omits the source-close pre-flight.
- Edge cases: the `--kind memory` early gate judges another status than the seam; the `ANY_KEY` stand-in misses a key-pattern ignore rule (`files/2026-*/hidden.sha256`); a non-UTF-8 hash file and a directory at a held path give new refusal texts; no test covers a refused hidden held file or the `rm --` hint on a door refusal.
- Test gaps: the test of a hash-only entry is labelled for a mutant it does not kill; `if status != entry.status` in `box_close_with` is always true after `already_closed`.

**Rulings** (R1-R15): the gate sits at the three seams, not in the CLI; `promote` pre-flights source and target and applies a plan computed before it files (R5-R8); the target hash file is rewritten from the target contract (R6); `supersede`'s add is gated (R7); a failure that also fails on the main checkout does not block a merge (R15).

**Triage 2026-12-08 (verified at the bytes).** Done in HEAD: `check` no longer judges a `promoted` entry against the contract (73f1b7976; `src/cli/boxes/files.rs`, the loop over live entries skips `promote::PROMOTED`). The branch `fix/box-contract-residuals-20261130` no longer exists. That settles the first bullet of "Open, in order of cost". Still open and unchanged: `supersede`'s successor is filed through `write.rs` `file` with `attach_via: None`, so its refusal still says "add `--attach X` to this call" (read, not reproduced); the other bullets were not re-read.
