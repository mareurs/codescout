# Native tools deliver the box — Phase 2 (removal), design

Status: draft, 2026-12-14. Phase 2 of [`2026-12-08-native-tools-deliver-the-box-design.md`](2026-12-08-native-tools-deliver-the-box-design.md) (D7). Phase 1 is released: native `Read`, `Edit` and `Write` that run already deliver through `codescout box at` (companion hook `nativeDeliveryContext`).

## Intent

Let an agent use native `Read`, `Edit` and `Write` on project files without a refusal or a redirect, and still receive the box entries anchored to the file. This follows the 2026-12-08 direction: the MCP tool surface shrinks, and the box (decisions, external consumer) stays.

## Goals

1. With the new key on, the Claude Code mod stops redirecting native `Read`, and stops answering native `Write` and `Edit` through codescout.
2. With the key on, the guard stops refusing native `Read`, `Edit` and `Write`.
3. A native call that runs delivers through the Phase 1 hook, unchanged.
4. A project that has not set the key sees no change.
5. `s2_live_measure.py` reads the native edit rows, from the day the default flips.

## Non-goals and anti-goals

- `Bash`, `Grep` and `Glob` keep their refusals. Spec D7 names only `Read`, `Edit` and `Write`.
- The MCP calls (`read_file`, `edit_file`, `create_file`) stay. Phase 2 removes no tool and no codescout test.
- No second way that stays: the key is temporary. After the S2 window it goes, and the behaviour becomes the default (see Rollout).
- Anti-goal: a Phase 2 release that changes what S2 counts while the S2 window is open.

## Facts this design rests on (read 2026-12-14)

- The mod redirects every gated `Read` to `read_file` (`register.ts`, handler `tool.call` for `Read`). It redirects `Edit` and `Write` only inside `claude-plugins/redirect-probe-sandbox/` and for REPL scripts (`SANDBOX_RE`, `isRepl`).
- The guard (`preToolGuard`, `pre-tool.mjs`) denies `Bash`, `Grep`, `Glob`, `Read`, `Edit` and `Write` except what `exemptReason` (`guard-rules.mjs`) lets through: for `Read` images, skill payloads, harness output and config dirs; for `Edit` and `Write` only images.
- `block_reads: false` in `.claude/codescout-companion.json` already stands the guard and the mod aside for the main agent, but for all six tools, so it is too wide.
- No Codex hook routes `Read`, `Edit` or `Write` to `postTool` (comment at `hot-path.test.mjs:99`). Without the guard Codex would run those calls with no delivery.
- The S2 pass rule of the ADR amendment of 2026-12-08 (`2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a`) has a window that started 2026-12-08 16:00 UTC. It needs at least 14 days, so the earliest ruling is 2026-12-22 16:00 UTC. At 2026-12-14 the ADR records 5.3 days, 40 delivered and 56 not delivered combinations, a lift of +2.5 points.
- The ADR says the read of an entry file by a native tool is not seen, so both shares of the rule are floors. A native `Read` of an entry file after Phase 2 is the same kind of read the rule does not count.

## Precondition (ii) of D7, applied

The S2 window is open until the ruling read is recorded (2026-12-22 16:00 UTC at the earliest). Phase 2 moves edits from MCP rows to `native:` rows, so a release that reaches a project the ruling reads would change that project's data inside the window. Therefore the release changes no project by default.

## Design

**D1 — one key, per checkout, default off.** `native_tools` in `.claude/codescout-companion.json`, read where `block_reads` is read (`detectFacts`, `findRoutingConfig`). Those readers look only at `<cwd>/.claude/codescout-companion.json`, so the key belongs to the working directory of the call: the calling agent's own folder when the host reports one (a subagent in a worktree), else the session's. It does not belong to the project of the file a call touches *(builder-check answer; the designer's call, verified 2026-12-14; refined in the build: the handlers, the describe advice and the guard read one resolved folder, because a worktree has no copy of a git-ignored key file and two readers of two folders left a worktree subagent refused)*. It applies to the main agent and to a subagent alike. Off: today's behaviour, byte for byte.
  - The file is git-ignored here (`/.claude/*`), so a linked worktree has no key and stays off. That is the safe direction; the operator copies the file to opt a worktree in.
  - Limit: a session that opted in and edits a file of another repository moves that edit from an MCP row to a native row in the other repository's `usage.db` (D5a). Until D5 ships, `s2_live_measure.py` does not count `native:Edit` and `native:Write`, so a ruling root reads low for such edits. The operator opts in only a checkout whose sessions do not edit the ruling root.

**D2 — mod, key on.** The `Read` handler returns `next(e)` for a gated path. The `Edit` and `Write` sandbox and REPL branches also stand aside. Whether the REPL branches (`readViaShell`, `isRepl`) stay for an opted-in project is the builder's call; they only matter where the guard still refuses.

**D3 — guard, key on.** `exemptReason` gains one reason, `native-tools`, for `Read`, `Edit` and `Write` on any path. `Bash`, `Grep` and `Glob` are untouched. The key is read by the guard from `facts`, as `BLOCK_READS` is, so `guard-rules.mjs` stays pure.

**D4 — Claude Code only.** The key has effect only through the Claude Code mod, which runs `nativeDeliveryContext`. The guard honours the key only when `facts.TOOLS_LISTED === 'true'`. Two code paths set it: the Claude Code mod (`register.ts`, `factsOf`) and the Antigravity bridge (`agy-bridge.mjs`, `detectFactsForAgy`). The bridge forces `NATIVE_TOOLS: 'false'`, so only the mod carries the key. `codex-hooks.json` routes the same `preToolGuard` with the same `detectFacts` output and no `TOOLS_LISTED`, so a project key does not lift the refusals under Codex, where nothing delivers. Codex and OpenCode keep today's refusals; the builder confirms that the OpenCode adapter sets no `TOOLS_LISTED` *(builder-check answer; the designer's call)*.

**D5 — measure.** `s2_live_measure.py` adds `native:Edit` and `native:Write` to `EDIT` (spec line 88). The change ships with the release that makes the behaviour the default, after the ruling read. It must not ship earlier, because the pass rule was fixed before its window.

**D6 — texts that go false.** With the key on, these say something untrue and must be conditional or reworded in the same change, under the `src/prompts/README.md` rule: the guard's deny texts and `REDIRECT_TOOL` hints (`pre-tool.mjs`), the subagent guidance (`subagent-guidance.mjs`: "Native calls on source are blocked"), the dispatch warning (`agent-hooks.mjs`), the session-start rules, and any `src/prompts/` text that tells an agent the box arrives at a codescout call. The builder finds them by grep and lists them in the plan. Two cases the builder check named:
  - `describeAdvice` (`register.ts`) prefixes the native `Read`, `Edit` and `Write` tool descriptions with "IN THIS PROJECT call read_file … instead". With the key on it returns null for those three tools only.
  - Text of the codescout server (`src/prompts/`, `.codescout/system-prompt.md`) cannot see a companion key. It is reworded to be true in both modes: a box entry arrives after a codescout call and after a native `Read`, `Edit` or `Write` that runs. The server does not learn the key, and the plugin and the server need no coordinated release *(the designer's call)*.

## Precondition (i) of D7, status

The Phase 1 end-to-end benchmark was accepted by decision (ledger ruling R17): pooled p95 over 150 ms under load. The spec says the cost of a hooked call is judged by the one-working-day measure of real calls. On 2026-12-14 the real `usage.db` of this repository holds 7 `native:Read` rows (3 of them my own test rows; latency 86 to 171 ms). That is not a working day of reads, because the guard still redirects project files. So (i) is not met by that measure. It does not gate Release A, which changes no project. It gates the first opt-in: the operator reads the p50 and p95 of the `native:` rows' `latency_ms` of the opted-in checkout after one working day, and the threshold stays about 150 ms. `latency_ms` is the verb's own time; the mod's process start is not in it.

## Scope of the plan

The plan built from this design covers Release A in full. Release B is one stub task, gated on the recorded ruling read and on the two operator points below: the default flip, D5 (`s2_live_measure.py`, in this repository) and the removal of the key.

## Rollout

1. **Release A (now, after the plan):** the key exists, default off. No project changes. After precondition (i) is read (above), a checkout whose sessions stay outside the ruling root may opt in to test it. The operator names the root the ruling reads; no session that edits that root opts in.
2. **Release B (after the ruling read is recorded, 2026-12-22 16:00 UTC at the earliest):** the key's default flips to on; D5 ships; the key is then removed in a later release once no profile sets it.

## Approaches considered

| Approach | Trade-off | Verdict |
|---|---|---|
| Per-project key, flip later (this design) | Costs one temporary mode, against the Iron Law "one method". Touches no project in the window. | Chosen (operator's external consumer, 2026-12-14, after a check that the window is open). |
| Global switch in one release | Simplest. Breaks precondition (ii) while the window is open. | Rejected now; it is Release B. |
| Wait 8 days, then build | No temporary mode. Delays testing of the removal in production by a week. | Rejected: Release A can be built and tested outside the window. |
| Reuse `block_reads: false` | No new key. Removes all six refusals and the Codex guard, and ignores the main-agent and subagent split. | Rejected: too wide. |

## Open for the operator

1. Which rule governs gate 2: the 80% rule of the entry `cd26f6f20` (2026-12-07) or the lift rule of the ADR amendment (2026-12-08). This design waits for the lift window only because it is the one still open; it does not choose.
2. Which repository root the ruling read names, so that root stays off the key until the read is recorded.

## Left to the builder

- Where in `hooks/` the key is read and its exact name in `detect.mjs`.
- The test layout: the mod handler (`companion-mod.test.ts`), the guard (`pre-tool.test.mjs`, `fixtures/pre-tool.json`), the hot path (`hot-path.test.mjs`). One test per branch of D2 and D3, key on and key off.
- The list in D6.
- Whether Release B also drops the REPL branches.
