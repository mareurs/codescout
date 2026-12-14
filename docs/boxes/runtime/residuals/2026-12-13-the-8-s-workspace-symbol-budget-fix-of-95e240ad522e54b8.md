---
kind: entry
status: open
title: 'The 8 s workspace/symbol budget fix of 95e240ad522e54b8 leaves the first call after a 300 s gap or a new process paying it: 69% and 53% of those calls against 18%'
created: 2026-12-13
direction: code-mode
entry_kind: measurement
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
source: session 38ed83f7, 2026-12-13, symbols investigation
status_since: 2026-12-13
---

**What is open:** [[95e240ad522e54b8]] (fixed 2026-10-30) gave a language whose `workspace/symbol` used the full 8 s `PER_LANG_BUDGET` a 1.5 s `SHORT_LANG_BUDGET` for `LANG_TIMEOUT_MEMORY` (300 s), in the static `LSP_LEG_HEALTH` of the codescout process (`src/tools/symbol/symbols.rs:998-1073`). Its own `unverified` line: "The 5 min memory window and 1.5 s short budget are chosen, not derived. The first call after a server start still pays the full 8 s when the server does not answer." This entry measures that.

**Measurement (2026-12-13):** `.codescout/usage.db` read-only, client `claude-code`, 30 days to 2026-12-13 12:22 UTC, `symbols` name searches with no `path` (the project-wide branch), a call counted as paying the budget when `latency_ms` is in [7900, 9500):

| call | n | at the 8 s budget |
|---|---:|---:|
| first of its Claude Code session | 221 | 118 (53%) |
| within 300 s of the session's previous one | 444 | 79 (18%) |
| more than 300 s after the session's previous one | 292 | 202 (69%) |

By ten-day period the share fell: 47% (2026-11-11..20, n 375), 41% (..30, n 401), 35% (2026-12-01..10, n 173), 0% (2026-12-11..13, n 9, too few to read).

**Live, 2026-12-13 12:21-12:22 UTC, instance 4ff5:** every server answered `workspace/symbol` within 100 ms but one, which answered `[]` after 2.7 s and, a minute later, after 0.67 s; rust-analyzer answered with the match. The tree-sitter pass then took about 0.4 s. No budget-exceeded warning in the log. Which server was slow is not known: the `lsp response` line of `request_with_timeout` (`src/lsp/client.rs:1113-1174`) names no language, and `html` and `css` answer `-32601 Unhandled method workspace/symbol` on every call.

**Blind spots:** a session is not a process (a codescout restart inside a session empties the memory and is counted as "within 300 s"); the [7900, 9500) window is a proxy for a budget timeout, not its log line.

**Next:** (1) put the language in the `request_with_timeout` span, so a slow leg names its server; (2) with that, decide whether the memory should outlive 300 s or the process (the servers are shared per workspace, the memory is not); (3) stop asking `workspace/symbol` of a server that answered `-32601` once.

## Now

Step 1 done: c20edbc9c logs one `workspace/symbol leg` line per language (language, elapsed_ms, budget_ms, outcome); 7e85cfc66 puts `lsp_language` on every LSP request's log lines. Released 2026-12-13, `/mcp` run.

**Measured 2026-12-13 16:06, `.codescout/debug.log`:** three no-path `symbols` searches (`relevance_rank`, `leg_key`, `dedup_key`), run in parallel on a fresh server, 28 leg lines:

| language | elapsed_ms | outcome |
|---|---|---|
| kotlin | 2882, 4032, 4471 | start failed |
| java | 1807, 2200, 2661 | answered |
| rust | 791, 488, 61 | answered |
| python, bash, typescript, javascript | 1 to 487 | answered |
| html, css | 0 to 503 | error |
| markdown | 0 | start failed |

The two slow legs are `kotlin` and `java`. Both come only from `tests/fixtures/kotlin-library` (8 files) and `tests/fixtures/java-library` (6 files).
- `kotlin`: the mux stderr says `This build of kotlin-server has expired.` The installed package is `kotlin-lsp 271.2085.0-1`, installed 2026-11-16, the build that closed [[2026-11-22-an-expired-kotlin-lsp-build-is-retried-58-times-in-one]] as mitigated. Each start pays a JVM start of 2.9 to 4.5 s and then fails. The three parallel calls each paid it: the second and third connected to the dying mux ("mux already running for kotlin, connecting").
- `java`: jdtls answers, in 1.8 to 2.7 s. This matches the 0.67 to 2.7 s server of the earlier live log; not proven to be the same server.

**Next:** (a) done by the operator: `kotlin-lsp 271.3588.0-1` installed 2026-12-13 18:24:58 EET; the next start succeeded (lsp_events id 19345, 16:54:30 UTC) and the `kotlin` leg answered in 2958 ms; (b) done in 4c2b9b0ef (released) and 933d56fa9 (both released), which finds the expiry behind a parallel caller's secondary error (the newest row at 16:06:32 was "the mux lock for kotlin changed hands"). The refusal was never seen live: the build was replaced before a new process could read the memory: a mux start whose newest failure, less than a day old, found an expired build is refused at once while the server binary is unchanged (ctime older than the failure); the memory is `lsp_events`, so it holds across processes. Parallel calls of one process still each wait on the first start; not measured live; (c) done in f6a85e4a5 (released; live 2026-12-13 20:09 UTC: two `skipped ... tests/fixtures` lines, no `java` or `kotlin` leg): a language found only under `tests/fixtures` gets no `workspace/symbol` leg while the project has a language of its own; tree-sitter still reads its files; a fixtures-only project and a language tree-sitter cannot extract keep their legs; (d) old step 2 (timeout memory): NOT changed, no evidence for it. 6af3b2605 (released, live: `lsp_language=rust`) closed the empty `lsp_language` on the mux path. Measured 2026-12-13 20:54 UTC, after the release: since 2026-12-11, 0 of 26 no-path `symbols` calls reached the 8 s budget (2026-12-08: 16 of 27); 24 of the 26 are from 2026-12-13, many of them this session's own test searches. Two sequential calls with the servers up took 1063 and 1314 ms (`python` leg 421 and 685 ms). Two parallel calls took 3456 and 4156 ms, with the `python` leg at 2800 and 3431 ms; the cause is not found. The first call after a restart took 2450 ms: the legs ended after 1.03 s, then the per-file pass started the `css` server (217 ms) and the `html` server one after the other, about 1.4 s in all (the `html`/`css` legs used to start them in parallel with `rust`). Fixed in 0a8b64a80 (released; live 2026-12-13 21:21 UTC, one cold call: the `css` and `html` servers started together at 30.539 and were ready at 30.766 and 30.948, before the `rust` leg ended at 31.694; the call took 1997 ms against 2450 ms before, n 1 each): a language whose server lacks `workspace/symbol` gets its server asked for next to the legs; the test records the order (`asked css` before `ready rust`, RED was `asked rust, ready rust, asked css, ready css`). After the start the call still waits for the `rust` leg (1155 ms) and then the per-file pass. Re-measure on 2026-12-27 (and release dd021dfc4 before that) with the `tool_calls` query of this entry (`symbols`, no `path`, `latency_ms` in [7900, 9500)); close this entry when the share at the budget is under 10% over at least 100 calls, else decide the memory then. The slow `python` leg, probed 2026-12-13 21:3x UTC: in codescout it takes 421 and 685 ms for one search and 2819 and 3277 ms (21:24) and 2800 and 3431 ms (20:54) for two parallel ones (2 pairs). A bare `pyright-langserver --stdio` on this checkout (3977 `.py` files, a script that answers server requests with `[]` once and with `null` once, 5 s after `initialized`) answers `workspace/symbol` in 1 ms with 0 symbols, alone and two at once, 3 rounds each. So the delay is not the search itself, and `LspClient::request_with_timeout` adds no wait (it writes and awaits the reply). Cause not isolated. Tracing done in dd021dfc4 (committed 2026-12-13 23:36 local time, gate lanes FMT and CLIPPY green, NOT RELEASED: the gate was red or the src tree dirty from other sessions on every attempt, see below; the lsp:: tests, 291, pass): the client now logs `lsp request sent`, `lsp notify` with the file URI, and the text of `window/logMessage` at DEBUG. After the next release, read the python server messages around a slow leg with two parallel `symbols` calls. Release blocker is the shared tree, not this change: need a clean `git status --porcelain -- src` and a green `./scripts/gate.sh` on one HEAD. Next: capture the LSP traffic of the codescout pyright around a slow leg, and compare which files it has open (`didOpen`) with the bare server. Old step 3 became 17ccb8a4e (released; verified live after `/mcp`: no-path `symbols(name="card-grid")` gives 2 matches, `dashboard.css` and `index.html`): `html` and `css` were still asked `workspace/symbol` then (since 58c4803d8, released, live: no `html` or `css` leg, `card-grid` still found in 2 files; `html`, `css`, `scss` and `less` are not asked: 8 of 8 legs in the log of 2026-12-13 were errors, and `scss` and `less` run the `css` binary, which is not measured live); a language whose leg did not answer and that tree-sitter cannot extract is now searched per file with `documentSymbol`; before, a no-path search answered `0 matches` for `.card-grid`, which a path search found.
