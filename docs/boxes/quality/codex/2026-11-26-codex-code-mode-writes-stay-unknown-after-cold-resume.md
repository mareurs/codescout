---
kind: entry
status: inbox
title: Codex code-mode writes stay UNKNOWN after cold resume
created: 2026-11-26
entry_kind: friction
friction_kind: missing-capability
log:
- '2026-11-26 inbox created codescout:anonymous'
severity: med
status_since: 2026-11-26
tool: file-provenance.py
---

## Observation

In stock Codex 0.172.0 on 2026-11-26, a real `functions.exec` turn called `codescout edit_file` and changed one tracked Markdown fixture in a disposable Git checkout. The local Responses endpoint scripted the tool calls. Codex and Codescout executed them normally. Before resume, provenance found the writer for the same native root but returned `UNKNOWN` (exit 1) with `opaque Codex custom-tool wrapper; inner execution is not recoverable`.

## Recovery and impact

`codex exec resume` reopened the original thread in a new CLI process. An MCP read in the resumed turn reported the original native `CODEX_SESSION_ID`. Provenance still named the original writer and returned `UNKNOWN`; resume did not lose the recorded write or make the enclosing execution inventory complete. The normal ownership gate treats that verdict conservatively.

A direct MCP comparison hit a separate gap for namespace `mcp__codescout`. Replaying copies of both transcripts with the relevant function call/result representations omitted, while retaining the native successful MCP completions, yielded `MINE` for both. The real transcripts were unchanged. The opaque wrapper limitation is described in [the provenance conventions](../../../conventions/harness-neutral-session-context.md); the direct-call failure is tracked in [[2026-11-26-codex-provenance-marks-direct-namespaced-codescout-mcp]].

## Mixed-tool follow-up

A stock Codex 0.172.0 cell wrote separate tracked files through Codescout MCP and through `exec_command`. Both writes changed the expected bytes. The native history had a completed MCP item and a completed `CommandExecution` item. The original reader recovered only the MCP writer. After `2962e0655`, a stock 0.172.0 replay recovered both writers before and after cold resume. Both verdicts remained `UNKNOWN` because the wrapper inventory was incomplete. The shell event includes the actual command and its working-directory URI. A direct shell control matched the response call ID with the native completion ID, including a percent-encoded working directory. See [[2026-11-26-codex-provenance-drops-native-shell-write-evidence-inside]].

The installed stock CLI rejected `native_execution_provenance` as an unknown feature. Enabling `executed_tool_call_metadata` in a separate disposable profile did not surface matching checkpoint or execution-inventory field names in the scripted endpoint's captured requests. Both file verdicts stayed `UNKNOWN`. These are local replay observations. The versioned native producer and ownership fence are a separate path in the experimental Codex source, not enabled in the stock CLI probe.

## Experimental native checkpoint

Built Codex CLI and `codex-code-mode-host` from local Codex commit `c4d58a767b91b49058fc2e85b664b75209e25f6e`. The build used the sandbox archive and generated binding from the [official Codex V8 release](https://github.com/openai/codex/releases/tag/rusty-v8-v150.4.0), verified against the source commit's checksums. The replay used a local scripted Responses endpoint, a disposable checkout and profile, a private mount of the coordination directory, and a Codescout binary embedding the current formatter scripts.

**Formatter command mismatch.** Codex `codex-rs/core/src/tools/native_provenance_host.rs` matches the old `scripts/fmt-mine.sh` path. The Codescout entry point moved to `bundled/fmt-mine.sh` in `361ca1c55`. The unmodified experimental runtime wrote native checkpoints and returned `UNKNOWN` for `./bundled/fmt-mine.sh`. With the new path spellings in the disposable Codex source, the formatter could use the checkpoint for an MCP edit in an earlier code-mode cell of the same process. It returned exit 0 and normalized the checked Rust file. The foreground command fix landed in the local Codex repository as `codex:8cee8a9f184bfc6ef94c5d12205a600246a32985` (patch-id `261e0cdb8658e2e995e10d3451595bcf40acb42d`). The rebuilt CLI and host completed the formatter with both `./bundled/fmt-mine.sh` and `bash bundled/fmt-mine.sh`. Regression tests pin both foreground forms and reject the old path, extra shell syntax, background and interactive invocations.

**Cold resume uses a new journal.** In a separate run with the corrected path, the Rust fixture was left unformatted after the original edit. The rollout retained the thread and both wrapper calls. The two journals held disjoint wrapper receipts, and the resumed checkpoint covered only the new journal. The formatter exited 1, reported `native journal does not cover every history wrapper`, attributed the edit to the session, and left the bytes unchanged.

A resumed proof needs to establish coverage of earlier wrapper receipts as well as the current invocation.

## Why joining journals is insufficient

The two real journals from the cold-only replay each recorded their first cell with ID `1`. Both envelope hash chains validated independently. The resumed checkpoint passed integrity verification and then failed lifecycle certification because it covered only the second wrapper. Feeding the previous process's events and the current prefix into the lifecycle policy out of band failed with `cell or wrapper binding was reused`.

In a diagnostic replay, using the epoch together with the cell ID for cell lifecycle events and code-mode receipts let the existing policy cover both wrappers and recover the one `edit_file` operation. The same diagnostic still refused an earlier cell with its close removed and still refused duplicate native call IDs. This replay exercised lifecycle rules in memory. Live native checkpoint selection and formatting were exercised by the original cold probe, which kept the refusal.

The first journal's final event was `cell_retired`. That event concerns a cell. It does not attest that the process finished recording every effect. Codex's writer can disable further checkpoints after a persistence failure while the prior on-disk bytes remain readable. A reader therefore needs an explicit producer attestation of the closed journal frontier before it can include an earlier epoch.

## Cold-resume proof requirements

- Codex seals an epoch only after clean shutdown and after draining code-mode callbacks. Pending or uncertain effects, a failed transport shutdown, and a poisoned recorder prevent a seal.
- A resumed checkpoint binds each accepted earlier epoch to the same root, thread and exact rollout prefix, including the sealed sequence and hash. Missing, modified, unsealed, ambiguous or foreign epochs preserve `UNKNOWN`. Existing single-epoch checkpoints keep their current meaning.
- Codescout keys cell and callback lifecycle by verified epoch and cell ID. Native call and wrapper IDs remain globally unique. The existing rollout coverage check and live ownership fence still apply.
- Acceptance leaves a Rust file unformatted after an MCP edit in code mode, cold-resumes the same thread, and requires the formatter to exit 0 and normalize that file. It repeats through a second cold resume and verifies refusal with unchanged bytes when an earlier seal or callback outcome is missing.

## Source fixes and live verification

- Codex `codex:019180abbbf15aef36a7c2f0293bf1f9f228c3e9` (patch-id `3d9280695e6d0a8375665c106dbb853a8acf6fa6`) seals a completed epoch after runtime shutdown. A new epoch records the digests of the prior journals alongside the same rollout. A sealed writer refuses further appends.
- Codescout `448477282db6b791597bdf0cde2487bc03b35461` (patch-id `a4c3c561132bcec525b037c2bbd112b581f2226f`) verifies the ordered chain, rollout binding, digest, file ownership and closure of every declared epoch before applying lifecycle rules. It scopes cell IDs by epoch, then verifies global call uniqueness, exact wrapper coverage and the live formatter lease.

The paired local binaries formatted a tracked Rust file after one cold resume. They also formatted a second MCP edit after two cold resumes, with both preceding epochs contributing to the proof. A separate live run removed the prior seal before resume. The formatter returned exit 1 with `prior journal is not sealed` and preserved the unformatted file byte for byte. Targeted suites passed in both repositories (28 Rust tests in Codex and 176 Python tests in Codescout).

The proof uses the opt-in native Codex implementation. The stock Codex 0.172.0 result at the top of this entry still applies to histories without that protocol. The reader bounds a live proof to 16 prior epochs and their existing journal byte limit.

## Consecutive formatter follow-up

A live replay using the paired local builds formatted the first MCP edit, accepted a second edit, and then refused to format it both in the original process and after cold resume. The resumed checkpoint verified both sealed journals. The first formatter's historical `run_command` lacked a formatter-specific attestation. Codescout `483e0d22b` now emits and verifies that evidence. With the rebuilt server, the second edit was formatted in both the same-process and cold-resume replays. The second edit remained byte for byte in both runs. See [[2026-11-26-a-completed-trusted-formatter-makes-the-next-codex-fmt-mine]].

## Discovery and buffer follow-up

Live single-process controls did format after a Codescout edit, including runs that first used workspace activation or status and symbol lookup. A longer cold-resume discovery replay surfaced the out-of-order producer event in [[2026-11-26-codex-journals-a-tool-callback-before-its-cell-start]]. In a separate single-process replay, a missing output buffer poisoned the coordination directory before any shell spawn, as tracked in [[2026-11-26-a-failed-output-buffer-lookup-blocks-native-codex-formatting]].

Codex commit `fa2ac4d34c` records each cell binding before callbacks. Eight live cold-resume replays with the fixed producer recovered the original edit and formatted the expected bytes. The specific producer defect is verified in [[2026-11-26-codex-journals-a-tool-callback-before-its-cell-start]].

## Expected



Report recovered authorship separately from completeness, and preserve both across resume. A positive ownership verdict for code mode requires a supported complete execution history.
