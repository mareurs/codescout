# Task 3 report: the miner-box template

Status: DONE (one concern, below)

Worktree: /home/marius/work/claude/claude-plugins-context-miner, branch context-miner.
Commit: 6d8458c3 feat(companion): miner-box template for the context miner

## What I did

- Wrote the test first: `codescout-companion/hooks/miner-box.test.mjs` (3 tests: byte copies, readme frontmatter, live `box new` + `lessons`; the live test skips with `no codescout binary resolves` when `resolveCodescoutBinary` returns null).
- Created `codescout-companion/box-templates/miner-box/`:
  - `readme.md`: recon's frontmatter shape with `collection: miner`, the brief's `summary`, `entry_kinds: [friction, win, lesson]`, `exit_when`. Body sections: What goes here, Lessons, How an entry ends, Check, Entry template. Friction/win body: `**Searched:**`, `**Found in:**`, `**Worth keeping:**`. Lesson body: `**Rule:**`, `**Applies when:**`, `**Because:**`. It says the operator or a main agent promotes or drops, not the miner; it repeats the per-run limit (one friction or win, one lesson, 3-call or disagreement threshold).
  - `scripts/lessons.py`, `scripts/check.py`: `cp` of recon's (byte equal).
  - `scripts/tests/test_lessons.py`, `test_check.py`: recon's tests with `recon-box` -> `miner-box`, `BOX = "codescout/miner"`, entry path `docs/boxes/codescout/miner/`, module names `miner_*`.
- Did not touch the reconnaissance skill.

## RED

`node --test codescout-companion/hooks/miner-box.test.mjs` before the template existed: all three tests failed.
- `ENOENT ... box-templates/miner-box/scripts/lessons.py`
- `ENOENT ... box-templates/miner-box/readme.md`
- `box new failed: NOT DONE - cannot read the template folder .../box-templates/miner-box: No such file or directory`

## GREEN

```
node --test codescout-companion/hooks/miner-box.test.mjs
 ok the miner scripts are byte copies of the recon scripts
 ok the miner box readme declares the miner collection
 ok box new makes a box whose lessons verb answers (650ms, real binary ~/.cache/codescout/self-bin/.../codescout)
 tests 3, pass 3, fail 0, skipped 0

python3 -m pytest codescout-companion/box-templates/miner-box/scripts/tests -q
 21 passed
```

## Finding that differs from the brief

The live test needs the temp repo to hold a committed `.gitignore` with `/.codescout/derived.db*`. Without it `codescout box new` exits 2: `NOT DONE - this checkout has not opted in to the derived index ... commit the line /.codescout/derived.db* in its root .gitignore`. The test setup now does `git init`, writes that `.gitignore`, and commits it. Task 5's tests (and the printed `box new` command in a project) hit the same precondition: a project that has not opted in gets exit 2 from `box new`, so the payload's fallback text should not assume it succeeds.

## Self-review

- The byte-copy test reads both files and compares bytes; it fails if either differs (checked by diff -r earlier: only the test files differ, as intended).
- The frontmatter test parses the readme itself (flat parser), asserts exact lists and the status map.
- The live test creates the collection under `codescout/miner` (address from `box: codescout` + `collection: miner`) and `lessons` answers `nothing to apply: no open lessons in ...` with exit 0.
- Not run: the full node test suite of the plugin (the change adds files only; no existing file edited). `check` verb was exercised only through its copied unit tests, not live.

## Concerns

- The brief says test file copies change "the box name where a test names it"; recon uses `recon/recon` as the fake key. I used `codescout/miner`, matching the address `box new` produces. If the plan wants `miner/miner`, it is a one-line change in each test.
- The derived-index precondition above (Task 5).

## Fix round 1

Commit: 63ab8716 fix(companion): miner-box live test isolates XDG state and session ids; readme worktree and nowhere clauses

1. Isolation (Important). One helper `isolatedEnv(tmp)` in `hooks/miner-box.test.mjs` returns `{...process.env, XDG_STATE_HOME: <tmp>/state, XDG_CACHE_HOME: <tmp>/cache}` minus `CLAUDE_CODE_SESSION_ID`, `CODEX_SESSION_ID`, `CODEX_THREAD_ID`. Every codescout call goes through one `cs(args, input)` closure that passes it, and the git calls get it too (convention: docs/conventions/test-env-isolation.md, resolve the env once at the edge and pass it in).
   - BEFORE (old test, `touch marker; node --test ...; find ~/.local/state/codescout ~/.cache/codescout ~/.cache/uv -newer marker`): 40 new paths, including `~/.local/state/codescout/venvs/7d71fdd786a8ac59/{env,lib,stamp,setup.lock}` and `~/.local/state/codescout/guide_hints/box-a5e0a5d8-....json`. I deleted that venv (my own run's).
   - AFTER (fixed test, same find): `venvs` stays at 651 entries; `guide_hints/box-<session>.json` and `~/.cache/codescout/py-stamp` not newer than the marker; no path under `venvs/`, `guide_hints/` or `~/.cache/uv` is new. The only new paths are other processes: `heartbeats/<pid>.log` of live `codescout start` servers (pids 2609, 14652, 14942, 2779542, checked with `ps`) and `gate-pool.log`. Temp dirs are removed (`/tmp` has 0 `miner-box-*`).
2. readme `**Found in:**` now says "path:line or a box key, or "nowhere"".
3. readme "How an entry ends": "when it reviews the box" replaces "during mining".
4. readme: the lessons line, the `add` line and the `check` line each carry the linked-worktree clause (`--project <main>` after `box`).
5. Live test extended, same env: `add --kind friction ... --text body -` (stdin body) gives a dated key (read from the answer); `add --kind lesson --title "t: r" --text body -` with `**Rule:**`/`**Applies when:**`/`**Because:** [[<that key>]]`; `lessons` stdout contains the Rule text; `check` stdout matches `no findings.`. The CLI shape worked as the guide shows it; I did cite a real friction key as the brief allowed, so the Because link is not dangling.

Results: `node --test codescout-companion/hooks/miner-box.test.mjs`: 3 pass, 0 fail (live test 1.36 s, not skipped). `python3 -m pytest codescout-companion/box-templates/miner-box/scripts/tests -q`: 21 passed.
