# Box core part 1: what was deferred, what costs what (2026-11-21)

Box core part 1 (plan `docs/superpowers/plans/2026-11-21-box-core-part-1-reads-and-card.md`, spec `docs/superpowers/specs/2026-11-21-box-core-verbs-design.md`) is on `experiments` at `af7c7c896` (fast-forward, local, not pushed). Seven tasks, each reviewed by Opus with fix rounds, a whole-branch review and one final fix wave. This page keeps what the review loop deferred; the code and the commit history keep the rest.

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
- `run_verb_with` (`pub`, `src/cli/boxes/run_verb.rs`) finds scripts through `names::script`, which includes core names; only the dispatcher guards the reservation. A future caller would run `list.py`. Guard with `core::never_runs_a_script`.

## Bugs filed (docs/issues/, commit `ce940e2bf`)

- `show` can take the wrong section as Now for a differently spelled Now heading (latent: no such heading under docs/ or .codescout/).
- One non-UTF-8 entry file makes `list`, `show`, `find` and `check` refuse the whole box; the refusal names the file.

## Deferred minors (cosmetic or test gaps, none blocks)

- Two renderers of `box --help` (`src/main.rs` intercept and a library fallback); `box --help --json` lacks the safety notes. A text-mode `box --help` writes no usage row.
- `box nope --help` exits 0 with the card; `box help <verb>` describes root-box scripts that `box` cannot run.
- `list`: the no-hit note under `--status S` says `--all searches the N archived ones too` with N counting only archived entries of status S (`src/cli/boxes/read.rs` near line 269). Test gaps: no multibyte title at the clip boundary; U+2028 and U+2029 survive `clipped`; the terminal and archived counts are not separated by a fixture.
- `show`: `--section` is fuzzy (the tiers of the `read_file` section reader), a duplicate `## Now` takes the first, `show --json` has no `archived` key, the usage line prints the literal `<key>`, the module doc of `read.rs` still says "`show` and `find` join it".
- `find`: `to_lowercase` is not full case folding (`ẞ`/`ss`, final `Σ`); the exact tokens `--all` and `--json` cannot be searched for; a file without parsable frontmatter is searched whole instead of counted as not read.
- `check` appears under "own verbs" in the open view while `names::verbs`, the unknown-verb refusal and the `help_text` comment treat `check.py` as no verb. `box <key> help check` returns only the core usage, not the `check.py` docstring.
- `src/main.rs` doc of `Commands::Box` says the binary answers the core verbs "with no script and no Python" while `check` then runs `check.py`; the root-view clause is incomplete. `src/cli/py/run.rs:252-253` says "the box writes the run's row", false until plan B Task 3.
- `l help show --help` records `["help","show"]` while `l help show` records `["show"]`.

## Plan defects found

- The plan says a core-named script is never run, while `check.py` runs by design (the loop test excludes `check`, the `cli_box` tests run `check.py`). Ruled: `check.py` is the one exception.
- Task 7 Step 3: `ls | grep -v readme.md | wc -l` is a substring filter and drops entries with `readme.md` in their names (horizon: 15 against 16). `grep -v -x readme.md` is exact.
- The one-line refusal constraint and the card-first rule collide on the first call of a session; the card wins.

## Contract for frictions plan B Task 3

Row `call:box`, input `{"key": <key|null>, "verb": <verb|"open">, "args": [...]}` through `record_run`, `run_result` and `capped_args` (`src/usage/door.rs`). A help request is verb `help`, key the box key, args `[<verb>, ...rest]` without the help flag. A trailing `--json` is not in args. `check` with exit 1 is a success row. Script verbs write no row today (`codescout py` skips `call:py` under `CODESCOUT_BOX_KEY`, `src/cli/py/run.rs` near line 268); the test `a_script_verb_run_leaves_no_call_box_row` (`tests/cli_box.rs`) must be inverted or narrowed when Task 3 writes one.

## Gate state at the merge

On `af7c7c896`: Python, fmt, clippy and the default Rust lane green (12,236 of 12,236). The lean lane had one red, `tools::native_provenance_fence::tests::a_lock_kept_by_a_child_of_a_dead_owner_is_named_as_such`, which passed twice when run alone; it failed with `pid … (not running)`, the child had exited before the message was formed (a timing race, not a box change). Two reds before that came from other sessions' code and were handed to their owners (cap-class annotations, `aaa203ea9`; a ledger paragraph, `6bad41921`).
