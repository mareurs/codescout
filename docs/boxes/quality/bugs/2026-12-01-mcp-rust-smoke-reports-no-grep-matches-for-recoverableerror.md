---
kind: entry
status: fixed
title: MCP Rust smoke reports no grep matches for RecoverableError
closed: 2026-12-11
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-11 open -> landed codescout:anonymous'
- '2026-12-11 landed -> fixed codescout:anonymous'
severity: med
status_since: 2026-12-11
---

## Summary
The Rust MCP smoke script fails its `grep finds RecoverableError` check on a fresh release binary even though the symbol is present in `src/server.rs` and direct workspace grep finds it.

## Symptom (Effect)
`./tests/mcp-smoke-rust.sh` exits 1 twice. It reports:

- `FAIL grep finds RecoverableError — no matches found`
- Final result: `22/23 passed (1 failed) in 26 steps`

A direct `codescout grep` for `RecoverableError` against `src/server.rs` returns 37 matches. Kotlin smoke and 22 other Rust smoke checks pass.

## Reproduction
From the project root:

```bash
./tests/mcp-smoke-rust.sh
```

Repeat once; the same grep failure occurs both runs.

Observed commit:

```text
git rev-parse HEAD
29b24cc4a0e0079e10392a6895902331691843c4
```

## Environment
- OS: Linux 7.2.15-zen1-1-zen x86_64
- codescout: 0.15.0
- rustc: 1.99.1 (58cf8f9c3 2026-10-13)
- MCP transport: stdio through `mcp call`
- Branch/worktree: project root `/home/marius/work/claude/codescout`

## Root cause
Unknown. The smoke script starts a fresh server for each call and performs:

```bash
mcp call grep -p '{"pattern": "RecoverableError"}' ce-test
```

The direct grep tool returns matches, but that exact stdio/MCP smoke call returned an empty or nonmatching `RESULT` on two runs. This may be a server startup/indexing timing issue or smoke harness mismatch; it is not yet verified to be a grep implementation defect.

## Evidence
- `./tests/mcp-smoke-rust.sh`: 22/23 pass on 2026-11-18, repeated twice with the same failure.
- `mcp_smoke_rust.sh` grep step: `tests/mcp-smoke-rust.sh:247-252`.
- Direct grep: `mcp_rmcp_grep RecoverableError src/server.rs` found 37 matches.
- Kotlin smoke: `15/15 passed` on 2026-11-18.
- ECC pilot offline suite: `12 tests`, all passing.

## Hypotheses tried
1. **Hypothesis:** transient index warm-up. **Test:** reran the Rust smoke after the first pass. **Result:** failure reproduced unchanged.
2. **Hypothesis:** symbol absent from the source. **Test:** direct grep scoped to `src/server.rs`. **Result:** 37 matches found.

## Fix
Pending diagnosis. Investigate whether the fresh stdio server call receives the project root/index state the same way the direct tool call does, and whether the smoke script's result parsing omits the grep reply.

## Tests added
No test added by this smoke run. Regression coverage should assert that a fresh-server `grep(pattern="RecoverableError")` call contains a source hit under the same stdio setup.

## Workarounds
Use direct `grep(pattern="RecoverableError", path="src/server.rs")` and the Kotlin MCP smoke as independent checks while diagnosing the Rust smoke failure.

## Resume
Re-run `./tests/mcp-smoke-rust.sh`, inspect the exact `mcp call grep` stdout/stderr, and compare it with `mcp call grep` under an explicit project pin. Then determine whether the fix belongs in the smoke harness or grep server path.

## References
- `tests/mcp-smoke-rust.sh`
- `src/server.rs`
- `src/tools/file.rs`
- `tests/mcp_smoke_scripts_reference_real_tools.rs`

## Now

Reproduced over MCP stdio on 2026-12-11. The repository-wide `grep` call succeeded, but its buffered preview contained no visible `RecoverableError` source line. Long generated documents were among the hits, so the smoke assertion failed on the preview.

The smoke script now pins `grep` to `src/server.rs` and checks for a numbered source hit. The full replay also caught an independent overview assertion with the same mechanism. It now checks inline declarations in the smaller `src/error.rs` module, and the separate `route_tool_error` name lookup still runs.

All 23 checks passed in 26 steps in a disposable copy using the existing release executable and direct stdio calls via `mcp`. The verification used isolated command aliases and omitted a redundant release rebuild.

The full gate passed in an isolated worktree on committed base `c5f1a9c74`. The separate documentation test passed on current `experiments` after its correction.

## Fix provenance

- **SHA:** `4c52047c32d5272f8b469177f400561298132477` (`experiments`)
- **patch-id:** `0d8c8663b80d13ef8ac323c1c6fa48bb89718b63`

## Closed

All 23 Rust MCP smoke checks passed against the release executable in a disposable checkout. The full development gate passed in an isolated worktree containing the same smoke patch.
