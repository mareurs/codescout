---
kind: entry
status: fixed
title: Deleted Rust worktree retains ~5.2 GiB swapped LSP state until normal eviction and mux grace
closed: 2026-12-08
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-12-04 open -> landed codescout:5f8d3884-e23f-4ddc-961d-95e530f2e259'
- '2026-12-08 landed -> fixed codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
severity: medium
status_since: 2026-12-08
unverified: Fresh controlled reproduction, exact process exit cause, and the intended deleted-root cleanup contract remain unverified. The observed process exited; no permanent leak is established.
---

## Summary

A live Codescout session retained a rust-analyzer for an already deleted worktree while the machine's approximately 80 GiB swap was effectively full. The analyzer was still present about 12 minutes after the successful worktree-removal command. It subsequently exited without intervention by this observer. This is a deleted-root invalidation / resource-retention report, not evidence of a permanent memory leak or a broken idle reaper.

## Symptom (Effect)

The initial detailed snapshot had seven rust-analyzers, consuming 12.1673 GiB PSS and 22.1637 GiB SwapPss in aggregate. At that sample, SwapFree was 4,224 KiB out of SwapTotal 83,886,068 KiB.

The deleted-root analyzer, PID 2838468, held 0.5038 GiB PSS plus 5.1931 GiB SwapPss. Thirty seconds later it still held 0.4971 GiB PSS plus 5.1998 GiB SwapPss, with zero CPU-tick, rchar and wchar deltas between those samples.

Its cwd was:

```text
/home/marius/work/claude/codescout/.worktrees/box-minors2-20261118 (deleted)
```

## Reproduction

Not yet reproduced from a fresh controlled fixture. Best lead: start a worktree-rooted Rust LSP through a live Codescout MCP session, remove that worktree with Git while keeping the session open, and observe whether the root-specific LSP remains until the normal idle-eviction path. Do not present these candidate steps as an executed reproduction.

The production observation used an existing session; no process was killed, no LSP shutdown was requested, and no worktree was removed by this observer.

## Environment

- Measured 2026-11-19 on Linux ripper, kernel 7.2.15-zen1-1-zen, about 125 GiB RAM.
- Swap: two approximately 32 GiB SSD files, priority 10, plus 16 GiB zram, priority 100.
- Running owning Codescout PID 2441710: version 0.15.0; diagnostic log reports build 830137b4c; running executable SHA-256 is in the evidence environment.json.
- That executable was an older deleted inode, not the current on-disk release binary. The current checkout HEAD must not be reported as its build.
- Source inspected at 1a6721df91830bc88e54287fa90092f9984ee1e4, branch experiments. git diff 830137b4c HEAD -- src/lsp/manager.rs src/lsp/mux/process.rs was empty at inspection.
- Owner chain: Claude PID 4007836 (session codescout-e9) -> Codescout PID 2441710 -> mux PID 2838391 -> rust-analyzer PID 2838468.
- The mux command included --idle-timeout 180 and the deleted worktree root.

## Root cause

**Measured:** the owning session and MCP server were alive; the worktree root was missing; the analyzer retained multiple GiB of swapped state; the manager logged an idle eviction; the analyzer later disappeared. The exit cause was not captured with waitpid, so attribution of that final exit to the mux watchdog remains an inference supported by timing and source.

**Inferred from source, with matching runtime lifecycle log:**

- src/lsp/manager.rs:820 sets DEFAULT_IDLE_TTL to 30 minutes.
- src/lsp/manager.rs:1920 (LspManager::evict_idle) selects keys by last-used age; the inspected selection does not check whether the project root still exists or system swap pressure.
- src/lsp/manager.rs:1954 (LspManager::idle_eviction_loop) runs at ttl / 4, nominally every 7.5 minutes for the default.
- src/lsp/mux/process.rs:829 (handle_client_disconnect) starts the mux idle timer after the last client disconnects.
- src/lsp/mux/process.rs:381 (event_loop) applies the mux idle timeout. The observed command used 180 seconds.

Thus the 180-second mux flag is not a 180-second bound on how long an unused project can keep its analyzer: the manager can retain its client first. Immediate invalidation of a deleted root is not expressed by the inspected age-only eviction predicate. Whether a dedicated removal integration should own that cleanup, and how shared clients must be protected, still needs design and a controlled test.

Measured 2026-11-19: /proc PID identity, cwd and smaps_rollup; /proc I/O and CPU counters; ss -xnp peer ownership before manager eviction; parent diagnostic log and eight 30-second samples. Raw evidence and limitations follow.

## Evidence

All durable files are under [evidence/2026-11-19-rust-lsp-deleted-worktree](evidence/2026-11-19-rust-lsp-deleted-worktree/): samples.jsonl, summary.json, environment.json, lifecycle-log-excerpts.txt, removal-log-excerpts.txt and sha256.json.

### Timeline in UTC

| Event | Time |
|---|---|
| Successful response to the worktree-removal command (response id 309, exit_code 0) | 07:21:17.629757 |
| Manager logged Rust client idle eviction for this worktree | 07:30:20.438889 |
| Analyzer observed alive, missing cwd, zero CPU/I/O change since prior sample | 07:33:13.616750 |
| First sample with analyzer absent | 07:33:43.552360 |

The process therefore remained observable for at least 11 min 55.987 s after the successful removal response, and was absent by 12 min 25.923 s. These are sampling brackets, not an exact exit timestamp. The exact filesystem unlink occurred before the successful response, so its age at exit is not known exactly.

The last-alive / first-absent bracket is 173.178 to 203.113 seconds after the manager's eviction log, consistent with the configured 180-second mux grace.

Exact lifecycle line:

```text
2026-11-19T07:30:20.438889Z  INFO codescout::lsp::manager: Idle TTL evicting LSP client: rust@/home/marius/work/claude/codescout/.worktrees/box-minors2-20261118
```

### Longer measurement and controls

Eight end-of-scan samples from 07:32:43.623539 to 07:36:13.484980 UTC span 209.861 seconds. The collector enumerated /proc and selected comm exactly equal to rust-analyzer. Identity was checked by PID plus startTicks. PSS and SwapPss were read directly from smaps_rollup and converted from KiB to GiB using 1,048,576.

| PID | Root | First PSS GiB | First SwapPss GiB | Observed CPU seconds during its sampled presence |
|---|---|---:|---:|---:|
| 149543 | door-usage-20261118 | 2.5424 | 2.0527 | 0.24 |
| 1372602 | callgraph-detail | 0.4589 | 4.3958 | 0.37 |
| 1376819 | wt-doc-update-id | 0.4482 | 4.0087 | 0.45 |
| 1505074 | doc-audit-stamp | 3.2778 | 1.3787 | 1.08 |
| 1548863 | main checkout | 2.9351 | 1.7233 | 14.74 |
| 1567082 | schema-scan | 2.0012 | 3.4114 | 1.84 |
| 2838468 | box-minors2-20261118, deleted | 0.5038 | 5.1931 | 0.00 over its two samples |

All six surviving analyzers had CPU and syscall I/O counter changes over the longer interval. None is proven unused by a brief sleeping/zero-CPU observation. Native ps independently confirmed the final six identities.

The observer used Codescout symbol navigation in the main checkout; this can exercise its shared analyzer. It is not an independent idle control. Other sessions were not quiesced. Per-process I/O counters do not identify individual LSP requests.

System SwapFree increased to 9,426,084 KiB by the final sample, but that global change cannot be attributed solely to this analyzer: other workloads remained live. SwapPss represents logical swapped pages, not physical compressed zram consumption.

### Duplicate / related-record check

- Existing linked-worktree startup-cost bug [[2026-11-22-the-language-server-a-linked-worktree-gets-answers-its-first]] concerns cold-start latency and per-worktree initialization cost, not deleted-root invalidation.
- Existing [[34af2515a4681274]] concerns live MCP sessions retaining their servers. Here the concrete retained resource is an LSP for a root that no longer exists.
- Existing [[34d91e20a6896e28]] concerns external harness inventory metadata; it is not this LSP lifecycle observation.
- Searches over catalog titles for idle eviction, deleted worktrees, LSP clients and memory leaks did not surface an equivalent report. Semantic results were capped and are not claimed to be an exhaustive corpus audit.

## Hypotheses tried

1. **All sleeping analyzers are abandoned.** Test: owner chains and 210-second CPU/I/O deltas. Verdict: rejected; all six survivors showed activity and had live owners.
2. **The deleted-root analyzer leaks forever or the idle reaper never runs.** Test: manager log and PID-identity samples. Verdict: rejected for this instance; eviction was logged and the process disappeared.
3. **The 180-second mux flag immediately bounds retention after a root is deleted.** Test: removal-response timestamp, client socket ownership, manager log and source. Verdict: rejected; retention continued about 12 minutes after the successful removal response.
4. **Root deletion is not an immediate invalidation condition in the ordinary eviction path.** Test: missing cwd at runtime and the inspected age-only predicate. Verdict: supported for this path; a fresh controlled reproduction and removal-path integration audit remain outstanding.

## Fix

Landed d44b3764a: LspManager::evict_idle also evicts a client whose project root is NotFound, whatever its age (test evict_idle_drops_a_client_whose_root_was_deleted; a live sibling is kept). Remaining bound: the sweep runs every ttl/4 (7.5 min for the 30 min default) and the mux then waits its 180 s grace, so a deleted root frees its server within about 10 minutes, not at once. Not done: pressure-aware eviction, a live check against a real deleted worktree. Original plan, kept for context: First reproduce with an injectable short manager TTL and mux grace, then decide the cleanup contract for a root that has disappeared. Preserve shared clients and active projects. Investigate a root-validity eviction condition and separately whether pressure-aware eviction is warranted. Do not globally lower Rust TTL or terminate all analyzers based on this single observation.

## Tests added

None: this task records production measurements and opens an issue; it does not change runtime behavior. No Rust build or full development gate was run for this report. Future regression tests should actually remove a temporary root while the owning session stays alive and verify selective resource release without disturbing an active sibling.

## Workarounds

The observed instance already exited without this observer's intervention. For future cleanup, identify the exact owner/root before requesting targeted shutdown or closing its session; do not bulk-kill rust-analyzer processes by name.

## Resume

Build a controlled deleted-root lifecycle probe around LspManager::evict_idle and the mux disconnect grace. Capture last-used timestamps, root-deletion time, last-client disconnect and child exit. Compare deleted-root and still-existing-root controls with the same workload, and test shared-client safety before changing policy.

## References

- [Raw samples](evidence/2026-11-19-rust-lsp-deleted-worktree/samples.jsonl)
- [Computed summary](evidence/2026-11-19-rust-lsp-deleted-worktree/summary.json)
- [Environment and caveats](evidence/2026-11-19-rust-lsp-deleted-worktree/environment.json)
- [Lifecycle log excerpts](evidence/2026-11-19-rust-lsp-deleted-worktree/lifecycle-log-excerpts.txt)
- [Removal response excerpt](evidence/2026-11-19-rust-lsp-deleted-worktree/removal-log-excerpts.txt)

## Closed

Verified 2026-12-08: d44b3764a is in HEAD and evict_idle_drops_a_client_whose_root_was_deleted passes. A deleted root now frees its server in about 10 minutes (sweep every ttl/4 plus the 180 s mux grace). Pressure-aware eviction and a test that removes a live root are not done.
