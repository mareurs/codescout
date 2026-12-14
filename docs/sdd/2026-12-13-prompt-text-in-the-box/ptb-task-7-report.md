# Task 7 report: the migration script and the prompt README

Status: DONE_WITH_CONCERNS (one pre-existing failure outside this task, below). Commit: efa7fbdcb.

## What was implemented
- `scripts/prompt-text-to-box.py` (151 lines): `prompt-text-to-box.py [--dry-run] [--root DIR] SEGMENT...`.
  - PROMPT_SOURCES is parsed from the text of `src/markdown/prompt_assembly.rs` (regex over the const), not copied.
  - Body cut as the parser cuts it (marker = trimmed line exactly `<!-- @seg|@surface NAME -->` / `<!-- @end -->`, no inner `<!--`); lines kept with endings (split on `\n` only, bytes read/written raw, so CRLF and a missing final newline survive).
  - Fragment lookup: one call, `codescout box context-engineering/composition list --json`; keeps `kind == fragment`, title `startswith(name + ":")`, status not closed/superseded/dropped, not archived.
  - Validation of every name happens before any write (refusals: 0 or 2+ sources, 0 or 2+ live fragments, already `@box`, empty body, a name given twice). A refusal prints all reasons and writes nothing.
  - Then per name: temp dir `<tmp>/<name>/<name>.md` with the exact body bytes, `codescout box ... edit <key> --attach <tmp>` (cwd = the root). Sources are rewritten only after every attach succeeded; the body becomes `<!-- @box -->` + the marker line's own ending (so a last segment without a final newline gets a final newline on the `@box` line; the assembler replaces the whole `@box` line by the text bytes, so the assembled bytes equal the old ones).
  - Prints the changed paths and the next commands: `git add -- <paths>`, `git commit -m ... -- <paths>` (two calls), and per fragment `codescout box context-engineering/composition reaffirm <key> --anchor docs/boxes/.../files/<key>/<name>.md`.
  - `--root` overrides the repo root (default: the script's repo); `--dry-run` prints source, body byte length, fragment key, the attach command and the write it would do, and runs no `edit`, writes nothing.
- `tests/test_prompt_text_to_box.py`: 10 tests with a fake `codescout` on PATH (logs argv, answers `list --json` from a fixture, on `edit KEY --attach F` copies F into `files/KEY/` of the temp checkout).
- `src/prompts/README.md`: new section `## Where prompt text lives` (after `## Segments`), imperative; supersede and drop rules in one bullet (`git mv` its text file into the new entry's folder in the same commit; `git rm` when you drop one). It names the gate checks of Task 3 as in `tests/prompt_text_in_the_box.rs` / `tests/packaged_includes.rs` (verified against commit cf52dda33).

## Tests
`python3 -m pytest tests/test_prompt_text_to_box.py -q` -> 10 passed, 6 subtests passed. With `tests/test_context_composition_copies.py`: 11 passed.

Tests: the 4 required (`test_a_segment_moves_and_its_body_becomes_the_box_line`, `test_a_last_segment_without_newline_keeps_its_bytes`, `test_the_title_prefix_needs_the_colon`, `test_a_name_that_is_already_box_is_refused_and_nothing_is_written` which passes `b a` so the second name is bad and the first must not be written) plus: CRLF, dead/none/two/non-fragment fragment refusal, zero/two sources refusal (with a good first name), two names in one file, dry run writes nothing, source list comes from the assembly file.

## TDD evidence
- RED: script moved aside, `python3 -m pytest tests/test_prompt_text_to_box.py -q` -> `7 failed, 3 passed` (the 7 that need a successful run fail with `can't open file '.../scripts/prompt-text-to-box.py': No such file`; the 3 that pass are refusal tests, which pass vacuously with no script). Expected.
- GREEN: `10 passed, 6 subtests passed`.

## Mutation results (script mutated in place, restored after each; diff against original verified)
| mutation | failing tests |
|---|---|
| `startswith(name + ":")` -> `startswith(name)` | test_the_title_prefix_needs_the_colon |
| attached body `.strip()` + `\n` | last-segment-no-newline, segment_moves, crlf |
| attached body forced to end with `\n` | test_a_last_segment_without_newline_keeps_its_bytes |
| drop the already-`@box` check | test_a_name_that_is_already_box_is_refused... |
| ignore refusals (`if refusals:` -> `if False:`) | already_box (second-name-bad all-or-nothing), zero_or_two_sources, source_list_from_assembly (9 failed in total) |
| box line always `\n` | test_crlf_bodies_move_byte_for_byte... |

## Dry run on the real tree (nothing written; `git status` identical before and after)
```
$ python3 scripts/prompt-text-to-box.py --dry-run quickref-know-name
quickref-know-name: src/prompts/source.md, body 95 bytes, fragment 2026-12-13-quickref-know-name-the-quickref-heading-and-the-know-the
  would run: codescout box context-engineering/composition edit 2026-12-13-quickref-know-name-the-quickref-heading-and-the-know-the --attach /home/marius/.cache/cc-tmp/tmp4x0i0b0s/quickref-know-name/quickref-know-name.md
  would write: src/prompts/source.md (body -> <!-- @box -->)
```
95 bytes agrees with an independent Python computation of that body.

`iron-law` itself is NOT a real segment: the real names are `iron-law-full-read`, `iron-law-structural-edit`, `iron-law-run-command`, `iron-law-markdown-read`, `iron-law-markdown-edit`, `iron-law-subagent-brief`. So `--dry-run iron-law` is refused (exit 1: "segment `iron-law` is in 0 source files"), and `--dry-run iron-law-run-command` matches exactly one fragment:
```
iron-law-run-command: src/prompts/source.md, body 123 bytes, fragment 2026-12-13-iron-law-run-command-law-3-no-unbounded-pipe-after-run
  would run: codescout box context-engineering/composition edit 2026-12-13-iron-law-run-command-law-3-no-unbounded-pipe-after-run --attach .../iron-law-run-command/iron-law-run-command.md
```
Dry run for all 25 fragment names together: exit 0, found 16 in `src/prompts/source.md`, 6 in `project-activation-bootstrap.md`, 1 in `-reminder.md`, 2 in `-subagent.md`. A one-off Python check: for each of the 25 names, exactly one source file holds its `@seg` line and it equals the file the dry run printed (0 mismatches). The 4 files hold 34/6/1/2 `@seg` markers; 16+6+1+2 = 25 fragments, the remaining 18 source.md segments have no fragment.

## Self-review
- All-or-nothing: validation of every name precedes any attach/write; sources are written only after all attaches succeed (an attach failure leaves the sources untouched; a copied text file in the box folder could remain, which is harmless and visible in `git status`).
- Added behaviours beyond the brief: refuse an empty body, refuse a duplicate name argument, status/archived filtering of fragments.
- Decision to flag: when the moved segment is the last line of a file without a trailing newline, the new `@box` line gets a newline (brief: "the source's line ending"). Assembly output is byte-identical either way (verified by reading `assemble`: it replaces the whole `@box` line, and the no-trailing-newline check only fires when a line follows).
- I did not run the real `codescout box ... edit --attach` (it would write the tree); its argument shape comes from `edit --help`. Its output is passed through to the terminal.

## Concerns
- `python3 scripts/python-tests.py` (full, ~4.5 min): 3244 passed; 28 to 36 failed across two runs, all in `tests/test_build_git_dirty.py` (error: `couldn't find file src/markdown/prompt_assembly.rs` in the fixture crate: its build.rs now `#[path]`-includes the new module, which the fixture does not copy). That is a pre-existing break from Task 2 (870f42958), not from this task; it needs a fix in that fixture (copy `prompt_assembly.rs` beside `prompt_markers.rs`) before the gate.
- Script is 151 lines (plan's intent ~150).

Files: scripts/prompt-text-to-box.py, tests/test_prompt_text_to_box.py, src/prompts/README.md.

## Task 2 follow-up: git-dirty fixture

`tests/test_build_git_dirty.py` now builds a fixture that matches what `build.rs` reads since Task 2: `setUp` also writes the real `src/markdown/prompt_assembly.rs` and every `PROMPT_SOURCES` path as an empty file (the list is parsed from that real file by a small `prompt_sources()` helper; `src/prompts/source.md` keeps its two-surface content because it is written after the loop). The unborn-branch test's separate `fresh` tree gets the same empty files. The two cargo-run tests needed one more thing: `build.rs` watches the box text folder, or its parent `docs/boxes/context-engineering/composition` when the folder is absent, and a watched path that does not exist reruns the build on every call (the `warm build reran metadata` assertion); the fixture therefore tracks `docs/boxes/context-engineering/composition/README.md`. Result: `python3 -m pytest tests/test_build_git_dirty.py -q` -> 29 passed, 18 subtests passed (was 28-36 failed). No other test touched. Committed on its own.

## Fix round 1: codescout runs in `--root`

Finding (Important, confirmed): the two `codescout` subprocess calls had no `cwd`, so with a caller directory other than the root the fragment list and the attached file went to the caller's checkout, while only the sources were rewritten under `--root`. My earlier claim "cwd = the root" was wrong for the code; the tests hid it because `run_script` ran with `cwd=self.root`.

Change in `scripts/prompt-text-to-box.py`: `find_fragment(root, name)` and the attach call now pass `cwd=root` (the only two `codescout` calls).

Tests (`tests/test_prompt_text_to_box.py`): the fake now also records its `os.getcwd()` per call (`<log>.cwd`); `run_script` takes an optional `cwd`; new `test_codescout_runs_in_the_root_whatever_the_callers_directory` runs the script from a different temp directory with `--root` at the fixture and asserts both calls (list and attach) ran in the root (realpath equal), the text file is in the root's `files/k-a/a.md`, and nothing was created in the caller's directory.

Commands and output:
- `python3 -m pytest tests/test_prompt_text_to_box.py -q` -> 11 passed, 6 subtests passed.
- Mutation (all `cwd=root` removed from the script): `1 failed, 10 passed` (the new test); restored from a scratchpad backup, diff clean.
- `python3 -m pytest tests/test_prompt_text_to_box.py tests/test_build_git_dirty.py -q` -> 40 passed, 24 subtests passed.
