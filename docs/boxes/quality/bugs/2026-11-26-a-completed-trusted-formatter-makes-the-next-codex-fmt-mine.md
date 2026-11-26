---
kind: entry
status: fixed
title: A completed trusted formatter makes the next Codex fmt-mine refuse ownership
anchors:
- bundled/native_provenance_history.py#apply_checkpoint sha256:e0dbe7477b647df3fb09f065623ba62ae777ccd6e92634174568ebcfa65186a8
closed: 2026-11-26
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:anonymous'
- '2026-11-26 open -> landed codescout:anonymous'
- '2026-11-26 landed -> fixed codescout:anonymous'
severity: medium
status_since: 2026-11-26
---

## Summary

With native Codex provenance enabled, a successful fenced `fmt-mine` prevents the next `fmt-mine` from using an otherwise complete history. This affects consecutive runs in one process as well as runs separated by a cold resume.

## Symptom

The first formatter exits 0 and reports `fmt-mine: formatted 1 file(s) written by this session`. A new MCP edit succeeds. The second formatter returns exit 1 and `UNKNOWN`, with `native execution checkpoint refused: prior shell effects are not fully recoverable`. The new edit remains byte for byte.

## Reproduction

Tested with local Codex `codex:019180abbbf15aef36a7c2f0293bf1f9f228c3e9` and Codescout `448477282db6b791597bdf0cde2487bc03b35461` using the isolated profile and coordination mount from [[2026-11-26-codex-code-mode-writes-stay-unknown-after-cold-resume]].

1. In `functions.exec`, edit a tracked Rust fixture through Codescout MCP.
2. Run `./bundled/fmt-mine.sh` through Codescout `run_command` in a separate cell. Verify exit 0 and formatted bytes.
3. Edit the same fixture to make formatting necessary again, then run the same formatter. Repeat from a fresh fixture with a cold resume between steps 2 and 3.

## Root cause

`bundled/native_provenance_history.py` in `apply_checkpoint` refuses every earlier `run_command`. In the cold reproduction, the new checkpoint verified the sealed epochs and lifecycle coverage before that refusal. The policy returned the earlier effects in order as `edit_file`, `run_command`, `edit_file`.

The recorded successful formatter has the generic negotiated `fence_capability: true`, which the recorded `edit_file` also has. Its result contains `content` and `isError`. The journal has no formatter-specific attestation from the server that verified the shipped scripts and supplied the live exclusive lease to the child.

## Evidence

The same-process replay had one journal and four wrapper receipts. The cold replay had two sealed journals and the resumed proof covered the same four wrappers. Both second formatter calls had exit 1 with the same checkpoint refusal and preserved the fresh MCP edit.

A disposable stdio proxy then attached an inert `_meta` marker to the first successful formatter result. The real Codex binary preserved it in the sealed `mcp_outcome` with the same key and payload. The second formatter still refused the prior shell effect. This verifies metadata transport without establishing a formatter attestation.

## Fix

Codescout attaches a versioned `codescout/verifiedFormatter` entry in MCP result metadata when the exact foreground formatter completes successfully after its trusted shell receives the validated native lease. The receipt binds the call ID and the canonical checkout. The provenance reader validates the command, binding and zero exit status before treating the completed formatter as ownership-preserving. It adds no paths or owners. Earlier shell results without a valid receipt still preserve `UNKNOWN`.

## Tests added

`tests/test_native_provenance_history.py` covers preserved ownership and refusal for missing or forged-in-stdout metadata, cross-call or cross-checkout metadata, an unsupported receipt version, an arbitrary shell command and nonzero process exit. The test that covers mismatches also caught each of four changes that removed a guard in memory. `src/tools/provenance_fence_context_tests.rs` exercises receipt eligibility after shell setup and successful exit.

## Resume

Replayed the real opt-in Codex flow against the rebuilt Codescout binary with an isolated coordination directory. Both formatter calls exited 0 in the same-process replay and in the cold-resume replay. The final Rust bytes were normalized in both runs. Each journal contained exactly the expected receipts with the original call IDs and checkout root.

## Fix provenance

- **SHA:** `483e0d22bddcc1e141f2850e586d10f932e0d2ea` (`experiments`)
- **patch-id:** `351870941da0d9aeec8b31a9614fea4834111ce5`

## Closed

A successful exact foreground formatter now records a verified MCP result receipt. A later formatter validates the receipt without adding ownership evidence for shell commands. Confirmed with two successful consecutive passes in both the same-process and cold-resume Codex replays. Python tests cover malformed or missing evidence and the Rust fence tests passed.
