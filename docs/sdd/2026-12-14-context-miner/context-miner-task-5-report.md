# Task 5 report: the miner branch of the SubagentStart hook

Status: DONE_WITH_CONCERNS. Commit `ed0b65ba` on branch `context-miner` in `/home/marius/work/claude/claude-plugins-context-miner`: "feat(companion): SubagentStart gives the context miner its guide and lessons".

## What I did

- `codescout-companion/hooks/miner-guidance.mjs` (new): `isMinerAgent`, `minerGuide(binary, timeoutMs=3000)`, `minerLessons(main, binary, templateDir, linked, timeoutMs=3000)`, `MINER_LESSON_CAP = 2000`. It has no top-level side effects, so tests import it. The one binary-call helper (`stdoutOf`) returns stdout on exit 0 and null on anything else. It has a timeout, a 4 MiB `maxBuffer` and `CODESCOUT_CALLER=hook`, and it never throws.
- `codescout-companion/hooks/subagent-guidance.mjs`: a miner branch after STEP 2.
  - `minerPart` is built inside try/catch. If it fails, the hook falls back to the generic payload.
  - The miner payload is STEP 0 (scratch, as before), STEP 1, STEP 2, then `STEP 3 — your job:` with the guide, `Filed bugs: <bugLine>`, the system-prompt pointer (only when `HAS_CS_SYSTEM_PROMPT`, with the `pin` workspace arg as before) and the Lessons part.
  - The miner payload has no routing bullets, no `box find` line and no closing verify line.
  - The generic path is byte-identical: its code is indented into an `else`, and the verify line is guarded by `minerPart === null`.
  - `<main>` is the first `worktree` line of `git worktree list --porcelain`. `templateDir` is `fileURLToPath(new URL('../box-templates/miner-box', import.meta.url))`.
- `subagent-guidance.test.mjs`: `PUBLIC = ['box','scribe','context-miner']`.
- `miner-guidance.test.mjs` (new): 12 tests, fake binaries only, so no environment isolation is needed (fact 2). The brief's Step 1 list is covered. I added:
  - timeouts for `minerGuide` and `minerLessons`;
  - lessons within the cap, and a multi-byte line counted in bytes;
  - the `box new` fallback with a null binary, a nonexistent binary and a refusal;
  - an old binary (`guide` exit 2) end to end;
  - no binary at all, end to end;
  - a linked worktree end to end, with and without the miner box;
  - `general-purpose` and `context-miner-v2` leaving the generic payload untouched.

## RED

`node --test codescout-companion/hooks/miner-guidance.test.mjs` before implementing:

```
Error [ERR_MODULE_NOT_FOUND]: Cannot find module '.../hooks/miner-guidance.mjs' imported from .../miner-guidance.test.mjs
✖ codescout-companion/hooks/miner-guidance.test.mjs
ℹ tests 1  ℹ pass 0  ℹ fail 1
```

One of my own tests failed on the first GREEN run. The assertion `!includes('late')` matched the word "template" in the template path. I fixed the test to assert `No miner box yet`, not the code.

## GREEN

`node --test codescout-companion/hooks/miner-guidance.test.mjs codescout-companion/hooks/subagent-guidance.test.mjs`: tests 16, pass 16, fail 0.

The other tests in `hooks/` that import `subagent-guidance.mjs` or `lib.mjs`, found with grep, also pass. They are `codescout-json-caller`, `host-normalization` and `miner-box`, plus `miner-agent` and `scratch-pointer`, which I ran for safety. I did not run the rest of the 17 `*.test.mjs` files.

Worst-case miner payload, measured by the test: guide of 4,000 bytes, lessons at the cap, scratch line present, system prompt present: **8,190 characters**. The 10,000-character limit leaves about 1,800 of headroom. A worktree payload has the longer pin text of STEP 2 and a `--project <main>` path. That test asserts under 10,000 as well, with the same guide and cap lessons but no scratch line.

Real-binary smoke: I ran the hook with the installed binary, which is old and has no `guide`. I used a temp project, `XDG_STATE_HOME` and `XDG_CACHE_HOME` in a temp dir, and the session-id variables removed. `codescout guide context-miner` gives exit 2 with empty stdout and clap's text on stderr. The hook exited 0 with a 2,042-character payload. It held the `get_guide("context-miner")` fallback and the `box new` fallback with the refusal clause. `target/release` and `target/debug` of the codescout repo also have no `guide` yet, so I could not smoke-test the new binary.

## Self-review against the facts

1. The no-box text is `... --title "Context miner log", then run the commit lines it prints. If the command is refused, file nothing: write \`Filed: none (miner box not set up)\` and finish the brief.`
2. No test runs a real binary, so none needs isolation.
3. Characters are counted as the JS string length. Lesson bytes are counted with `Buffer.byteLength`.
4. The `mcp__codescout__` prefix is untouched.
5. `isMinerAgent` uses the anchored regex `^(?:[A-Za-z0-9_.-]+:)?context-miner$`. It rejects `context-miner-v2`, `general-purpose`, `''`, `a:b:context-miner`, `my-context-miner` and non-strings.
6. In a linked worktree the lessons call is `box --project <main> miner lessons`. The `Box command:` line, the `box new` command and the overflow line all carry `--project <main>`.

## Concerns

1. **Interface deviation.** The brief names the fourth parameter `pinned`. I pass `inLinkedWorktree` and named it `linked`. The Global Constraint says every box call in a linked worktree takes `--project <main>`, whether the subagent pins or activates. With `pinned`, an isolated worktree subagent (`agent_calls` exists) would read the worktree's own box. Say if you want the literal `pinned`.
2. **Overflow line in a worktree.** The brief's overflow line is literally `N more: codescout box miner lessons`. In a worktree I print `codescout box --project <main> miner lessons`, per constraint 6. Outside a worktree it is identical to the brief.
3. **Non-worktree lessons call.** It runs `box miner lessons` with `cwd = <root>`, as the brief's command shape says, and has no `--project`. The existing `hasBugsBox` and `scratchOpenCount` use `--project <root>`. If you prefer that, it is a one-line change, but the brief's fake-binary arg string would change.
4. **Sequential timeouts.** The hook makes up to four bounded binary calls: bugs, scratch, guide and lessons. The worst case, when every call hangs, is about 12 s. `hooks.json` sets no timeout for this hook, so Claude Code's default applies.
5. **No cap on the guide.** The guide is capped at 4,000 bytes by codescout, not in the hook. A bigger guide would shrink the 1,800 characters of headroom. A hook-side cap would be easy to add if you want a hard guarantee.
6. **Helper not reused.** `stdoutOf` is a small text-returning twin of `codescoutJson`, which parses JSON and so cannot serve here. I did not refactor `lib.mjs`, to keep this change off a shared helper.
7. **Blank-line lessons.** A single lesson line longer than 2,000 bytes would drop all lessons and print only `N more`. That follows the brief's cut rule.

Files:
- `/home/marius/work/claude/claude-plugins-context-miner/codescout-companion/hooks/miner-guidance.mjs`
- `/home/marius/work/claude/claude-plugins-context-miner/codescout-companion/hooks/miner-guidance.test.mjs`
- `/home/marius/work/claude/claude-plugins-context-miner/codescout-companion/hooks/subagent-guidance.mjs`
- `/home/marius/work/claude/claude-plugins-context-miner/codescout-companion/hooks/subagent-guidance.test.mjs`

## Final-review fix wave

Commits: plugin `49a5460d` (claude-plugins-context-miner, branch context-miner); codescout `07ec03601` (guide, guide test, role fragment text) and `94bba5994` (reaffirm of the four miner fragments).

RED run, after the tests and before the code: `node --test hooks/miner-guidance.test.mjs hooks/miner-agent.test.mjs hooks/core/agent-hooks.test.mjs` gave tests 38, pass 26, fail 12. The failing tests were: explore-inject leaves a context-miner dispatch alone; the agent description test; lessons cut at the cap (newest kept); lessons within the cap (multi-byte); a project without the miner box; a linked worktree reads lessons from main; the no-write-scope test; the bugs-line test; an older binary without guide; no codescout binary; the linked worktree payload test; the missing or broken miner-guidance.mjs test. GREEN run, after the code: `node --test hooks/*.test.mjs hooks/core/*.test.mjs` (run in `codescout-companion/`) gave tests 482, pass 482, fail 0.

| Item | Test (file) | Result |
|---|---|---|
| I1a | `explore-inject leaves a context-miner dispatch alone and still bootstraps any other` (core/agent-hooks.test.mjs). `context-miner` and `codescout-companion:context-miner` give null; `general-purpose`, `Explore`, `context-miner-v2` and an absent type still get the directive. | RED, GREEN |
| I1b | `the miner payload has no write scope, ... the generic payload keeps them` (miner-guidance.test.mjs). It runs shared and isolated, main and worktree (pinned): the miner payload has no `Exception: if your task names a different project root`; the generic payload keeps it. | RED, GREEN |
| I2a-c | The same test: no `scratch`, `STEP 0`, `edit_code`, `edit_file`, `create_file`, `Add mcp__codescout__` or `call doc '<json>'` in the miner payload. Unit tests `a project without the miner box...` and `a linked worktree reads lessons from main...` pin the new Filed text, with `--project <main>` in a worktree, and no `box new` instruction or commit lines. | RED, GREEN |
| I3 | miner-agent.test.mjs: `the description is one double-quoted YAML scalar that routes by need`. It checks the quotes at both ends and no unescaped inner quote, then pins `Send the question, the depth (fast or deep)` and `Use it when you need what this project already recorded`. The agent description is replaced. | RED, GREEN |
| I4 | `the miner names bugs with a tool it has...`: label `Known bugs (cite under Known:)`, `run_command("codescout call doc ...")` without a bugs box, and the generic line unchanged. The STEP 1 test pins `the prompt you were sent names only Read and Write` for the miner, and `your brief names` stays generic. | RED, GREEN |
| lesson cap | `lessons are cut at the cap on a line boundary, keeping the newest, ...`: 60 x 80-byte lines keep L35..L59, L59 present, L00 and L34 absent, and `35 more:` comes last. The multi-byte case keeps the last line. The worktree e2e test checks `35 more: codescout box --project <main> miner lessons`. | RED, GREEN |
| M1 | `a missing or broken miner-guidance.mjs falls back to the generic payload`: a copy of the plugin package without the module, then with a syntax-error module; both give a payload byte-equal to the general-purpose one, exit 0. The import is now `await import()` inside the try. | RED (non-zero exit), GREEN |
| M3 | `the miner payload replaces the generic routing...`: the fake guide has the real guide's shape (it names `codescout box find`). The test asserts the exact generic STEP 3/4 and closing strings are absent: `pick the tool by what you do`, `STEP 4 — read what the project already wrote`, `Verify at the bytes`, `Know the project:` and `Do not re-report a filed bug`. | passes in RED, because the leak was not present. It is the stronger assertion. |
| G1-G4 | src/prompts/mod.rs `context_miner_guide_carries_its_contract_within_its_size_cap` has five new required strings and `!contains("Your brief names")`. RED: `guide lacks The prompt you were sent names the question`, with the old guide restored for the run. GREEN: `cargo test --lib prompts::` 200 passed, `--lib tools::guide` 82 passed, `--test cli_guide` 4 passed. The guide is 3,623 bytes, ASCII. `./bundled/fmt-mine.sh --check` exits 0. | RED, GREEN |

Hook payload with the real fake guide: the worst case (4,000-byte guide, lessons at the cap) is 7,529 characters, down from 8,190 (no scratch line, no write text).

Generic payload unchanged: I generated the general-purpose payload for four cases before the change (main, pinned worktree, isolated worktree, isolated main, with scratch and bugs box answers). I regenerated them after it; `diff -r` found no difference. The goldens are outside the repo.

Design notes:
- `isMinerAgent` lives in `hooks/core/lib-core.mjs` (that file has no `node:` import; the explore-inject core runs in a mod). `miner-guidance.mjs` re-exports it. The hook imports it from lib-core, so a broken `miner-guidance.mjs` cannot stop the type test.
- For the miner the hook no longer calls `scratch list` at all. The scratch box is not read or mentioned.
- The `miner` branch builds `minerPart` before STEP 1 and STEP 2, so a failed import or build leaves the whole generic payload, not a mix.
- The no-bugs-box line for the miner is `run_command("codescout call doc '{\"action\":\"find\",\"kind\":\"bug\",...}'")`. I ran an equivalent `codescout call doc` call by hand and it returned items.
- The Filed command is written as `codescout box [--project <main>] new <templateDir> --title "Context miner log"`, as you gave it (`--project` before `new`). The `box new --help` text shows `box new <template>` with no `--project`; I did not run `box --project X new` on a real binary.
- The Codex STEP 1 variant for the miner has no test: Codex host detection needs a Codex ancestor process. It is the same ternary as the Claude one, and I checked it by reading it.
- I edited the Holds line of the context-miner-role fragment ("take the depth from the prompt you were sent"), because G1 made the old wording wrong. All four fragments are reaffirmed; `box context-engineering/composition check` reports no findings.
