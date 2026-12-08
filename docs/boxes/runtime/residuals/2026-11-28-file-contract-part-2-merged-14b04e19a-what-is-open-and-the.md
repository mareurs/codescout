---
kind: entry
status: open
title: 'File contract (part 2) merged 14b04e19a: what is open and the review findings deferred'
created: 2026-11-28
direction: box
entry_kind: residual
log:
- '2026-11-28 open created codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
- '2026-11-28 edited:direction codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
- '2026-11-28 edited:source codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
source: file contract part 2, SDD run 2026-11-28
status_since: 2026-11-28
---

`files:` readme contract, `hidden.sha256`, the `check` rules and the status gate are merged on experiments (14b04e19a, 14 commits, not pushed). Plan: docs/superpowers/plans/2026-11-28-self-contained-box-part-2-the-file-contract.md. Verified before merge: the full gate (all lanes exit 0, Python 2848 passed), and after the last rebase boxes:: lifecycle:: 1775 passed, cli_box 332 passed. Not covered by the gate: the three heavy Python suites, server-stack, the local ONNX tests (CI runs them). The scenarios were run against a built binary by the final reviewer before the fix wave; no run after the wave.

**Open, in order of cost**
- **The MCP route and `promote` are not gated.** `memory(box=...)` (`box_set`, `box_close`, src/tools/memory/intent.rs) and `promote` can move an entry into a contract status without its files; `check` still reports it. A test pins the gap (`the_mcp_route_is_not_gated_in_this_part`). To close it, `evaluate` and the hash-file reader must move to `librarian::lifecycle` beside `FileContract`: `memory::intent::boxes` must import nothing from cli (test `memory_intent_imports_nothing_from_the_cli`).
- A hash line written by an earlier build of the branch for a hidden file outside the contract is reported by `check` ("a line names X, which is not a hidden file of the contract") with no remedy; no verb removes a line. Add "delete that line" to the text, or a verb.
- The remedy for a committed copy of a contract-hidden file does not name the source path; an agent that adds the attach to the refused `--status` call is refused again.
- One `--hidden` flag applies to a whole call: a contract that needs a hidden and a committed file takes two calls (documented in harness.md).
- Task 5 refusals: the gate runs before the door's cheaper refusals (`close e labelled` with a non-terminal status, `edit --status bogus` get the contract refusal first); one line per missing file where one line would do; `add --kind memory` is gated on `initial_status` but a memory starts in the first deferred status (src/cli/boxes/write.rs set_up_memory).
- The hash file write is not atomic (`fs::write` truncates); a torn file is refused with a remedy. In `edit`, `prepare_hidden` (the .gitignore line) runs before `check_destinations`: a refusal for an ignored or corrupt hash file can leave the line (announced).
- `files.rs` and `contract.rs` import each other: move `hash_file_rel` and `read_hash_file` into `hashes.rs`. `PlannedFile` reads each source a second time next to `plan_attach`.
- Tests that cannot fail: `a_hundred_violations_are_one_short_line` (still green with unmasked output: use a `type` rule so the instance would print), `a_hidden_sha256_file_is_not_reported_as_an_unknown_file`. The `sha256sum` test is Linux only. A collection at the repository root is covered by unit tests only, not run end to end.
- Not done in this part: field types (number, date, `ref`) and checks across collections; the peer's other asks (`box new` committing the readme).

**Rulings taken during the work** (ledger lines, now in this entry): the gate covers the CLI route only; `--attach --hidden` writes a hash line only for the hidden names the kind's contract lists, so a box without a contract gets no hash file; a contract-hidden file found committed in `files/<key>/` is a finding; a `schema` path must be under `scripts/`.

**Triage 2026-12-08 (verified at the bytes).** Closed since this entry: the MCP route and `promote` gate gap (merged as 67b5ed778, see [[2026-11-29-file-contract-gate-on-every-route-merged-67b5ed778-what-is]]); the test `the_mcp_route_is_not_gated_in_this_part` no longer exists, and `evaluate`, `hash_file_rel` and `read_hash_file` live in `src/librarian/lifecycle/file_contract.rs`, with the test `memory_intent_imports_nothing_from_the_cli` in place. Still open: the hash file write is not atomic (`std::fs::write` at `src/cli/boxes/files.rs` in `write_hash_lines` and `apply_hash_plan`; `util::fs::atomic_write` exists); `files.rs` keeps its own `read_hash_file` wrapper next to the one in `lifecycle`; the two tests that cannot fail still exist (`a_hundred_violations_are_one_short_line`, `a_hidden_sha256_file_is_not_reported_as_an_unknown_file`). The other bullets were not re-read.
