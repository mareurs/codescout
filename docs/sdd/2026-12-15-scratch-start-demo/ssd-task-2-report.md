# Task 2 report: the hook seeds the plan and shows it (plugin)

Status: DONE_WITH_CONCERNS (concerns are environment notes, see the end).
Worktree: /home/marius/work/claude/claude-plugins-scratch-demo, branch feat/scratch-start-demo-text.
Commit: 2b21de09 "feat(codescout-companion): the start hook files a plan entry in the scratch box and shows the commands with their output". No push, no bump, no tag. The main checkout was only read and had tests run in it; no edits.

## What was implemented

- `hooks/lib.mjs`: `codescoutText(binary, args, timeoutMs = 3000, env)` returns stdout or null (same env, `CODESCOUT_CALLER: 'hook'`, same timeout, null on non-zero status or any error). `codescoutJson` now calls it and parses (same behaviour).
- `hooks/scratch-pointer.mjs`:
  - `SCRATCH_SEED_TITLE = 'Plan of this session'`.
  - `scratchOpenCount` counts only entries whose `kind !== 'plan'` (controller ruling); doc comment updated ("0 means no entry, or a plan only").
  - `scratchSeedDue(count, source)`: true only for `count === 0` and `startup`/`clear`.
  - `scratchSeed({root, binary, sessionId, codex, timeoutMs, env})`: `box --project <root> scratch add --kind plan --title Plan of this session`, then `box --project <root> scratch list`, both via `codescoutText` with `scratchChildEnv`; key = first non-empty trimmed line of `add`, row = first non-empty trimmed line of `list`; null on a failed call, empty output, or missing root/binary/session id. The second call is not made when `add` fails.
  - `scratchDemoText({key, row})`; `SCRATCH_SESSION_TEXT` reworded (Prompt Hamsa audit): residual step bound to "before your final answer", names the reader ("the next session reads it"); the empty-box duty, "Files go in the scratchpad dir." and "tell the operator the session can end" are cut; no claim that a plan exists.
  - Header comment updated: the demo's key/row come from the plan the hook itself filed.
- `hooks/session-start.mjs` (scratch block): `count = scratchOpenCount(...)`; when `scratchSeedDue(count, source)` it calls `scratchSeed`; the block is `scratchDemoText(seed)` for a seed, else `scratchSessionText(count, source)`. Runs after the earlier-sessions line, only here (no subagent path).
- Tests: `hooks/scratch-pointer.test.mjs` (+7 tests; `fakeBinary` extended with the `add` and `list` shapes, `add-exit`, `add-slow`, `list-exit`; the two old-text tests updated), `tests/test-session-start.sh` (test 14 `scratchfake` answers `add`/`list`; +10 cases), `tests/test-session-start-payload.sh` (Tests 8, 9 with a fake binary), `CHANGELOG.md` `[Unreleased]` bullet extended (hook files a plan, shows it, falls back, needs the binary with the plan filter first, the count leaves plans out).

## TDD evidence

- RED, node: after writing the tests, `node hooks/scratch-pointer.test.mjs` exited 1: `SyntaxError: The requested module './scratch-pointer.mjs' does not provide an export named 'SCRATCH_SEED_TITLE'`. A first GREEN attempt then failed one test (`fallback_text_...`: `assert.ok(t.includes('before your final answer'))`, capital B in the text), fixed by rewording the fallback.
- GREEN, node: 24 PASS lines (17 before), exit 0.
- RED, shell: with `session-start.mjs` stashed to the base, `bash tests/test-session-start.sh` gave `30 passed, 5 failed` (demo at startup, clear seeds, add refused, seed env under Claude Code, seed env under Codex). GREEN with the change: `35 passed, 0 failed`.
- GREEN payload: `bash tests/test-session-start-payload.sh`: `9 passed, 0 failed`.

## Byte counts (Buffer.byteLength)

- Demo text, 31 B key + 62 B row: 737 B (limit 770).
- Fallback prose text: 628 B (limit 770; the former text was 770 B).
- Payload (fixture, pin 2400 B, not raised): former 2399 B; with the real installed binary now 2363 B (demo with the real 59 B row); fake-binary demo 2366 B; fake-binary prose 2257 B. Recon pointer is inside the first 2 KB in all (Test 2, 8, 9).
- A real row is 59 B (`<key>  open  Plan of this session`); the 62 B figure is the test's `... #1`.

## Test results

- `node hooks/scratch-pointer.test.mjs`: 24 PASS.
- `bash tests/test-session-start.sh`: 35 passed, 0 failed.
- `bash tests/test-session-start-payload.sh`: 9 passed, 0 failed.
- `bash scripts/check-versions.sh`: all consistent (one pre-existing WARN: compact-skill-filter missing from the README table).
- `bash tests/run-all.sh`: red suites in the worktree: `miner-guidance.test.mjs`, `test-background-wake-package.sh`, and 9 suites that import `ws` (`codex-*.test.mjs`) because `codescout-companion/node_modules/ws` is missing in the worktree. Checks:
  - `miner-guidance.test.mjs` (1 of 15 fails, "miner payload must not hold scratch" ... `shared main`) fails identically with my changes stashed (base fa5ad12a) in the worktree and passes 15/15 on the main checkout: environment, not my change. Its fake `scratch list --json` answers `entries:[{key:'a'}]`, count 1, so no seed is involved.
  - With `node_modules` temporarily symlinked to main's, all `codex-*` suites pass; the symlink is removed again. `test-background-wake-package.sh` still fails in the worktree with the symlink, also with my changes stashed (base), and passes on the main checkout: environment (it asserts on a copied package with its own `ws`), not my change.
  - So beyond `miner-guidance`, the brief's "only miner-guidance may be red" does not hold in this worktree because of the missing `node_modules`: those suites are red for that reason only.

## Self-review

- The real binary (0.15.0, installed) prints the `note: made the scratch box ...` line on stdout, not stderr, in my run (`add` stdout was the key line then the note). Taking the first non-empty line handles both; the shell test and the payload fake print the note after the key.
- In the payload test the real binary is on PATH and seeds into `$T/_home/.cache/codescout-resident` (temp). Test 1 therefore measures the demo (2363 B) with a binary that supports `plan`, the fallback otherwise; both are under the pin. Tests 8 and 9 are deterministic.
- Worst-case hook time on the startup path: gate + add + list at 3000 ms each, after the root view call (spec "Constraints" accepted this).
- A box holding only the seeded plan counts 0, so a compaction or resume shows the prose text and no count line, and the subagent line (`scratchSubagentLine`) stays empty (test: `plan_entries_are_not_counted_as_open`, shell plan-only compact case).
- `[{},{}]` (no kind) still counts 2 (shell test 14 relies on it).
- Wording uses present tense only. `before your final answer` is lowercase mid-sentence in both texts because the tests (brief) pin that string.

## Concerns

1. Release order: the plugin must ship after the binary with the plan filter; the CHANGELOG says so.
2. The environment notes above (missing `ws` in the worktree; `test-background-wake-package.sh` red there at base).
