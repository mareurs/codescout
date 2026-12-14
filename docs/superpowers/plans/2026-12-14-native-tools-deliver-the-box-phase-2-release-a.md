# Native tools deliver the box, Phase 2, Release A — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A project that sets `native_tools` in `.claude/codescout-companion.json` lets native `Read`, `Edit` and `Write` run unrefused and unredirected under the Claude Code mod, where the Phase 1 hook delivers the box. A project that does not set it changes in no way.

**Architecture:** One pure reader of the key (`pin.mjs`), one new fact `NATIVE_TOOLS` from `detectFacts` (`lib-core.mjs`), one new reason in the guard's pure rules (`guard-rules.mjs`), honoured only when the mod sets `TOOLS_LISTED`, and an early stand-aside in the three mod handlers (`register.ts`). Hedged wording replaces three texts that would be false with the key on.

**Tech Stack:** Node ESM (`node:test`) in `claude-plugins/codescout-companion/hooks/`; the mod in TypeScript (`register.ts`, tests via `tests/test-companion-mod.sh`).

**Spec:** `docs/superpowers/specs/2026-12-14-native-tools-deliver-the-box-phase-2-design.md` (commit `1e213381d`, approved 2026-12-14). Phase 1 spec: `docs/superpowers/specs/2026-12-08-native-tools-deliver-the-box-design.md`.

**Where the work happens:** the repository `/home/marius/work/claude/claude-plugins`, in a linked worktree `.worktrees/native-phase-2` on branch `native-phase-2` made from `main`. Test commands below run from that worktree root. Commit with `git add <explicit path>` only; the Co-Authored-By trailer ends each message.

## Global Constraints

- Default off: with the key absent, `false` or unparsable, every hook behaves byte for byte as today.
- `Bash`, `Grep` and `Glob` keep their refusals. The key touches `Read`, `Edit` and `Write` only.
- The guard honours the key only when `facts.TOOLS_LISTED === 'true'` (set only by the Claude Code mod). Codex and OpenCode keep today's refusals.
- The key is read from `<cwd>/.claude/codescout-companion.json`, the first existing file of `ROUTING_FILES` deciding, as `block_reads` is. It applies to the main agent and to a subagent alike.
- `guard-rules.mjs` and `pin.mjs` stay pure: no `node:` import (`tests/test-core-purity.sh`).
- No MCP tool and no codescout test is removed. No version bump and no release inside a task (Task 5 is the controller's, at the operator's word).
- Repository text is English. Agent-facing text states the current situation only.

## Review Focus

1. `{"native_tools": true}` with `TOOLS_LISTED` unset (Codex) must still deny native `Read`. Pinned in Task 2.
2. `{"native_tools": true}` must not lift `Grep`, `Glob` or `Bash`. Pinned in Tasks 2 and 3.
3. A key that is `"true"` (string) is on; `false`, `"false"`, `null`, `1`, a missing file and unparsable JSON are off. Pinned in Task 1.
4. A subagent call (`agentId` set) follows the key like the main agent. Pinned in Task 3.
5. A REPL script's native `Read`, `Edit` and `Write` (`tool_use_id` starting `repl_`) run natively with the key on and keep today's path with it off. Pinned in Task 3.

---

### Task 1: Read the key

**Files:**
- Modify: `codescout-companion/hooks/core/pin.mjs`, `codescout-companion/hooks/core/lib-core.mjs`
- Test: `codescout-companion/hooks/core/pin.test.mjs`, `codescout-companion/hooks/core/lib-core.test.mjs`

**Interfaces:**
- Produces: `export function nativeToolsOnOf(text: string | null): boolean` in `pin.mjs`. `detectFacts(cwd, io)` also returns `NATIVE_TOOLS: 'true' | 'false'`; its failure branch returns `'false'`.

- [ ] **Step 1: Write the failing tests.** In `pin.test.mjs`, a test `nativeToolsOnOf: only true or "true" in the deciding file turns native tools on` with these cases: `null` → `false`; `'{"native_tools": true}'` → `true`; `'{"native_tools": "true"}'` → `true`; `'{"native_tools": false}'`, `'{"native_tools": 1}'`, `'{}'`, `'not json'` → `false`. In `lib-core.test.mjs`, in the style of its existing `BLOCK_READS` cases: `detectFacts` returns `NATIVE_TOOLS: 'true'` for a `codescout-companion.json` holding `{"native_tools": true}`, `'false'` with no file, and `'false'` when `CS_COMPANION_IGNORE_PROJECT_CONFIG` is set. Update every existing exact-equality assertion on `detectFacts` output to include `NATIVE_TOOLS: 'false'`.
- [ ] **Step 2: Run** `node --test codescout-companion/hooks/core/pin.test.mjs codescout-companion/hooks/core/lib-core.test.mjs`. Expected: the new tests FAIL.
- [ ] **Step 3: Implement** `nativeToolsOnOf` beside `blockReadsOffOf` (same shape, `JSON.parse(text).native_tools`). In `detectFacts`, set `NATIVE_TOOLS` from `routingCfg.native_tools` with the same rule (`true` or `'true'`), computed only when `Object.keys(routingCfg).length`; return it in both the success and the `catch` branch.
- [ ] **Step 4: Run** the same command and `bash tests/test-core-purity.sh`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(companion): detectFacts reads native_tools`.

### Task 2: The guard honours the key

**Files:**
- Modify: `codescout-companion/hooks/core/guard-rules.mjs`, `codescout-companion/hooks/core/pre-tool.mjs`
- Test: `codescout-companion/hooks/core/guard-rules.test.mjs`, `codescout-companion/hooks/core/pre-tool.test.mjs`

**Interfaces:**
- Consumes: `facts.NATIVE_TOOLS` (Task 1).
- Produces: `exemptReason(tool, target, env)` where `env` gains `nativeTools?: boolean`. For `Read`, `Edit` and `Write`, after the existing reasons, it returns `'native-tools'` when `env.nativeTools` is true. `Bash`, `Grep` and `Glob` never consult it.

- [ ] **Step 1: Write the failing tests.** `guard-rules.test.mjs`: `exemptReason('Read', '/p/src/a.rs', {home, configDir:'', nativeTools:true})` is `'native-tools'`; the same for `Edit` and `Write`; with `nativeTools` false or absent it is `null`; `Grep`, `Glob` and `Bash` stay `null`/unchanged with `nativeTools:true`; an image path still returns `'image'` first. `pre-tool.test.mjs`, in the style of its existing guard cases: with facts `{HAS_CODESCOUT:'true', BLOCK_READS:'true', NATIVE_TOOLS:'true', TOOLS_LISTED:'true'}`, native `Read` of a `.rs` file, `Edit` and `Write` return `{}`; with `TOOLS_LISTED` missing the same calls still deny; with `NATIVE_TOOLS:'false'` they deny; native `Grep` still denies with the key on.
- [ ] **Step 2: Run** `node --test codescout-companion/hooks/core/guard-rules.test.mjs codescout-companion/hooks/core/pre-tool.test.mjs`. Expected: the new tests FAIL.
- [ ] **Step 3: Implement.** In `exemptReason`, add the `native-tools` return for the three tools. In `preToolGuard`, set `nativeTools: d.NATIVE_TOOLS === 'true' && d.TOOLS_LISTED === 'true'` on the `env` object it already builds. Update the doc comment above `preToolGuard` (`facts` shape) and the header comment of `guard-rules.mjs`.
- [ ] **Step 4: Run** the same command. Expected: PASS.
- [ ] **Step 5: Commit** `feat(companion): the guard lets native Read, Edit and Write through when native_tools is on`.

### Task 3: The mod stands aside

**Files:**
- Modify: `codescout-companion/hooks/register.ts`
- Test: `codescout-companion/tests/companion-mod.test.ts` (fixtures through `scripts/gen-companion-mod-fixtures.mjs` only if the suite says so)

**Interfaces:**
- Consumes: `nativeToolsOnOf`, `ROUTING_FILES` (Task 1); the guard (Task 2).
- Produces: `async function nativeToolsOn($: any, cwd: string): Promise<boolean>` in `register.ts`, shaped like `blockReadsOff`. `type Facts` gains `NATIVE_TOOLS?: string`. `factsOf` returns `NATIVE_TOOLS: d.NATIVE_TOOLS` (and `'false'` in the no-codescout branch).

- [ ] **Step 1: Write the failing tests** in the existing harness (`setup(on, {config})`, `FALLTHROUGH`). With `config: '{"native_tools": true}'`: native `Read` of `/x/notes.txt` returns `FALLTHROUGH` and makes no `mcp.call`; `Write` and `Edit` of a path under `/x/claude-plugins/redirect-probe-sandbox/` return `FALLTHROUGH`; the same calls with `agentId` set do too (Review Focus 4); a REPL call (`tool_use_id: 'repl_1'`) for `Read`, `Write` and `Edit` returns `FALLTHROUGH` (Review Focus 5); native `Grep` is still redirected (Review Focus 2); `tool.describe` for `Read`, `Edit` and `Write` adds no "IN THIS PROJECT" prefix, and for `Grep` still adds it. With the key absent, every existing test is unchanged (the suite already pins that).
- [ ] **Step 2: Run** `bash tests/test-companion-mod.sh`. Expected: the new tests FAIL.
- [ ] **Step 3: Implement** `nativeToolsOn` (first existing `ROUTING_FILES` file decides, `nativeToolsOnOf`, any read error → `false`). In the three handlers (`Read`, `Write`, `Edit`), the first statement inside the `try` is `if (await nativeToolsOn($, await $.session.cwd())) return next(e)`. In `describeAdvice`, return `null` for `Read`, `Edit` and `Write` when `nativeToolsOn` is true. Pass `NATIVE_TOOLS` through `factsOf`. Update the header comment of `register.ts` (the list of what the mod answers).
- [ ] **Step 4: Run** `bash tests/test-companion-mod.sh` and `bash tests/test-core-purity.sh`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(companion): the mod stands aside for native Read, Edit and Write when native_tools is on`.

### Task 4: Texts that would be false

**Files:**
- Modify: `codescout-companion/hooks/subagent-guidance.mjs` (lines near 131 and 182), `codescout-companion/hooks/core/agent-hooks.mjs` (line near 23), and the companion's session-start text if the grep below finds one; the document that lists `block_reads` for users (find it with `grep -rln block_reads codescout-companion --include=*.md` outside `docs/plans`), to add one line for `native_tools`.
- Test: the tests and fixtures that assert those texts (`hooks/core/agent-hooks.test.mjs`, `hooks/core/fixtures/agent-hooks.json`, the `subagent-guidance` test).

**Interfaces:** none (text only).

- [ ] **Step 1: List the hits.** Run `grep -rnE "[Nn]ative (calls?|Read|Edit|Write|tools?)[^.]{0,60}(block|refus|deny|denied|fallback)" codescout-companion/hooks --include=*.mjs --include=*.ts | grep -v '\.test\.'`. The guard's own deny texts stay: they appear only when a call is refused, so they are true when shown. Reword each other hit to be true in both modes, by one hedge: "Native calls on source may be blocked in this project" in place of "are blocked". The command hooks cannot read the mod-only signal, so the text must hold with the key on and off.
- [ ] **Step 2: Run** the suites that assert the old text; expect FAIL. Update the assertions and regenerate fixtures with `node scripts/gen-companion-mod-fixtures.mjs` only where the suite names it.
- [ ] **Step 3: Check the server side.** In the codescout repository run `grep -rnE "[Nn]ative (calls?|Read|Edit|Write|tools?)" src/prompts .codescout/system-prompt.md`. On 2026-12-14 it returned no hit. Record the result in the task report. A hit is reworded true in both modes, under the `src/prompts/README.md` rule, in a separate codescout commit.
- [ ] **Step 4: Run** `./tests/run-all.sh` from the worktree root. Expected: "All suites passed". Run it a second time if `test-release-guard.sh` fails alone (it failed once on 2026-12-14 and passed on three reruns).
- [ ] **Step 5: Commit** `fix(companion): guidance no longer says native calls are blocked as a fact`.

### Task 5: Integrate and release (controller, at the operator's word)

Not an implementer task. The controller: rebases `native-phase-2` onto `main`, runs `./tests/run-all.sh`, merges `--ff-only`, and stops. A release (`./scripts/release.sh codescout-companion patch` with `NO_PUSH=1`, then the five profile install records) and a push each wait for the operator's word. The key's default stays off, so Release A reaches no project until a checkout sets it. Before the first opt-in the operator reads the one-working-day p50 and p95 of the `native:` rows' `latency_ms` (threshold about 150 ms) and names the root the S2 ruling reads; no session that edits that root opts in.

### Task 6 (stub): Release B

Gated on the S2 ruling read recorded (2026-12-22 16:00 UTC at the earliest) and on the operator's two points (which gate-2 rule governs; which root the ruling reads). It flips the default of `native_tools` to on, adds `native:Edit` and `native:Write` to the `EDIT` set of `docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py` (codescout repository), and removes the key once no profile sets it. It gets its own short plan when the gate opens.
