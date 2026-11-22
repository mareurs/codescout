# Box core part 1: what was deferred, what costs what (2026-11-21)

Box core part 1 (plan `docs/superpowers/plans/2026-11-21-box-core-part-1-reads-and-card.md`, spec `docs/superpowers/specs/2026-11-21-box-core-verbs-design.md`) is on `experiments` at `af7c7c896` (fast-forward, local, not pushed). Seven tasks, each reviewed by Opus with fix rounds, a whole-branch review and one final fix wave. This page keeps what the review loop deferred; the code and the commit history keep the rest. A residuals wave (plan `docs/superpowers/plans/2026-11-21-box-core-part-1-residuals.md`, on `experiments` at `e36455f09`, local, not pushed) closed the items marked fixed below.

## Part-2 prerequisites (do these before add/now/edit/close)

- **Open view omits four declarations.** `src/cli/boxes/open.rs` prints title, kinds, fields, statuses and initial status. `hot_cap`, `stale_after`, `commit` and `exit_when` (spec §7) are not printed, and the readme diet needs them.
- **Four functions re-classify one call:** `asks_for_help`, `wants_json`, `answer_of` and `usage_input` in `src/cli/boxes/mod.rs`. Every fix round of Tasks 4 to 6 was drift between them (trailing `--json`, help spellings). Parse one `Call` value once in `evaluate_run` (about 150 lines). Consider moving `usage_input` and `record_box_run` into `src/cli/boxes/usage.rs` before frictions plan B Task 3 edits them.
- **The card is written to process stdout inside `evaluate_run`** for script verbs and `check` (a side effect). Pass a `&mut dyn Write`, as `check_box` does. The text-mode `check` first-call path has no test.

## Known limits and costs

- About 65 to 85 ms per `codescout box` call with a session id: the guide-ledger GC runs in `GuideLedger::load` over about 2,470 files in `~/.local/state/codescout/guide_hints`. It sits inside `latency_ms` of every `call:box` row. Measured 2026-11-21, debug build: 88 ms without an id, 151 to 174 ms with one.
- `box frictions` opens at 14,413 bytes on a first call (card) and 13,694 bytes after, against 12,922 bytes before; over the inline budget until part 2 shortens the readmes. The core line, the schema and the own verbs are inside the first 1,900 bytes.
- The card shows once per session id. A subagent, a session after compaction, and a script verb under `--json` on a first call get only the `core:` line or nothing. An unwritable hints directory prints the card on every call.
- `help` is a reserved key; nothing stops a collection named `help`, and it could not be opened.
- A `check.py` that exits 1 records as a success row, like a `check` with findings.
- `run_verb_with` (`pub`, `src/cli/boxes/run_verb.rs`) finds scripts through `names::script`. Fixed in `9ace0ecbb` (2026-11-21): `names::script` returns `None` for `find`, `help`, `list` and `show`, so a caller cannot run `list.py`; `check.py` is found.

## Bugs filed (docs/issues/, commit `ce940e2bf`)

- `show` can take the wrong section as Now for a differently spelled Now heading. Fixed in `725cc06a0` (patch-id `905627db92888e4f211b2a57d3f9465a0dc17529`); the bug file is closed.
- One non-UTF-8 entry file made `list`, `show`, `find` and `check` refuse the whole box. Fixed (option B, the operator's choice) in six commits from `0a1016e49` to `1b4c173f7`, plan `docs/superpowers/plans/2026-11-21-box-unreadable-entry-file.md`, bug file closed with the SHA and patch-id of each. `load_collection_lenient` serves the read verbs, `check`, the open view, the root view and the hot view; writers keep the strict `load_collection`. Decided: `doc(action="get")` of a collection readme (`src/librarian/tools/get_table.rs`) keeps loading strictly, because the `doc` door returns data to programs; its refusal now names `codescout box <key> list` when that is true (commit `246daf3d2`, bug file closed as `wontfix`). Reopen only if a program-facing consumer needs the table of a damaged collection. Known limit of that remedy: a collection loaded from a legacy workspace root is not the one `codescout box` reads from the shell's directory; the test of the archived case does not prove the `!archived` half of the guard (no live folder of the same key).

## Deferred minors (cosmetic or test gaps, none blocks)

- Two renderers of `box --help` (`src/main.rs` intercept and a library fallback); `box --help --json` lacks the safety notes. A text-mode `box --help` writes no usage row.
- `box nope --help` exits 0 with the card; `box help <verb>` describes root-box scripts that `box` cannot run.
- `list`: the no-hit note under `--status S` names only the archived entries of status S. That is complete: under `--status` a terminal status is searched and shown, so no terminal entry is hidden (checked 2026-11-21). The two test items of this line (a fixture with unequal terminal and archived counts, the `clipped` comment and the `max = 3` case) are done.
- Unread-file wave, deferred minors: a fragment that fits two unread files names only the first in path order; `1 files do not parse` grammar; three hand-written plural switches (read.rs, hot_view.rs, open.rs `count_files`); root JSON shows `unread: 0` for a collection that cannot be loaded; the archived arm of the root row ignores `c.unread`; the open-view JSON carries `unread` twice; `check` prints an entry with an invalid key name twice (as a bad name and as not read); the "folder cannot be listed" refusal has no test; `lifecycle_update`, `trackers` and `run_verb` are not pinned strict by a test (only `doc create` is); five of the six commit subjects are longer than 72 characters.
- `show`: `--section` is fuzzy (the tiers of the `read_file` section reader), a duplicate `## Now` at one level takes the first while `now` refuses it, the usage line of `show`, `list` and `find` prints the literal `<key>` (a command template, asserted on purpose in `mod.rs` tests), `show` parses the headings more than once.
- `find`: `to_lowercase` is not full case folding (`ẞ`/`ss`, final `Σ`); the exact tokens `--all` and `--json` cannot be searched for; a file without parsable frontmatter is searched whole instead of counted as not read.
- `check` appears under "own verbs" in the open view as "(runs after the core check)", and `box <key> help check` adds the first docstring line of `check.py` for a box with a key (fixed in `9ace0ecbb` and `e36455f09`). An unreadable `check.py` reads as "no module docstring".
- `src/main.rs` doc of `Commands::Box` now says that `check` runs `check.py` (fixed in `9ace0ecbb`). Its root-view clause leaves out the `repository:` line that `open_root` prints first. The comment at `run_verb.rs` "the script is looked up among every script of the box" is false since `9ace0ecbb`. `.codescout/harness.md` still says the five verbs run "with no script and no Python"; line 22 states the `check.py` exception.
- `l help show --help` records `["help","show"]` while `l help show` records `["show"]`.

## Plan defects found

- The plan says a core-named script is never run, while `check.py` runs by design (the loop test excludes `check`, the `cli_box` tests run `check.py`). Ruled: `check.py` is the one exception.
- Task 7 Step 3: `ls | grep -v readme.md | wc -l` is a substring filter and drops entries with `readme.md` in their names (horizon: 15 against 16). `grep -v -x readme.md` is exact.
- The one-line refusal constraint and the card-first rule collide on the first call of a session; the card wins.

## Contract for frictions plan B Task 3

Row `call:box`, input `{"key": <key|null>, "verb": <verb|"open">, "args": [...]}` through `record_run`, `run_result` and `capped_args` (`src/usage/door.rs`). A help request is verb `help`, key the box key, args `[<verb>, ...rest]` without the help flag. A trailing `--json` is not in args. `check` with exit 1 is a success row. Script verbs write a `call:box` row since `8409a7be0` (frictions plan B Task 3): the test `a_script_verb_run_leaves_no_call_box_row` was removed and replaced by eight tests in `tests/cli_box.rs`. A failed run records `exit code N: <reason>`.

## Gate state at the merge

On `af7c7c896`: Python, fmt, clippy and the default Rust lane green (12,236 of 12,236). The lean lane had one red, `tools::native_provenance_fence::tests::a_lock_kept_by_a_child_of_a_dead_owner_is_named_as_such`, which passed twice when run alone; it failed with `pid … (not running)`, the child had exited before the message was formed (a timing race, not a box change). Two reds before that came from other sessions' code and were handed to their owners (cap-class annotations, `aaa203ea9`; a ledger paragraph, `6bad41921`).
