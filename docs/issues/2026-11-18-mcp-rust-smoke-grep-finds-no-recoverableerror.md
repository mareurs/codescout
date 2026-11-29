---
kind: bug
status: open
title: MCP Rust smoke reports no grep matches for RecoverableError
tags:
- cluster/unclassified
- mcp-smoke
- grep
opened: 2026-11-18
owner: marius
---
# BUG: MCP Rust smoke reports no grep matches for RecoverableError

## Summary
The Rust MCP smoke script fails its `grep finds RecoverableError` check on a fresh release binary even though the symbol is present in `src/server.rs` and direct workspace grep finds it.

## Class fit
A reproducible tool-behavior regression or smoke harness issue: the server or MCP CLI returns no usable grep result for a known source pattern.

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
