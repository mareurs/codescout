---
kind: entry
status: in-force
title: 'Box core part 1: Deferred minors (cosmetic or test gaps, none blocks)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- Two renderers of `box --help` (`src/main.rs` intercept and a library fallback); `box --help --json` lacks the safety notes. A text-mode `box --help` writes no usage row.
- `box nope --help` exits 0 with the card; `box help <verb>` describes root-box scripts that `box` cannot run.
- `list`: the no-hit note under `--status S` names only the archived entries of status S. That is complete: under `--status` a terminal status is searched and shown, so no terminal entry is hidden (checked 2026-11-21). The two test items of this line (a fixture with unequal terminal and archived counts, the `clipped` comment and the `max = 3` case) are done.
- Unread-file wave, deferred minors: a fragment that fits two unread files names only the first in path order; `1 files do not parse` grammar; three hand-written plural switches (read.rs, hot_view.rs, open.rs `count_files`); root JSON shows `unread: 0` for a collection that cannot be loaded; the archived arm of the root row ignores `c.unread`; the open-view JSON carries `unread` twice; `check` prints an entry with an invalid key name twice (as a bad name and as not read); the "folder cannot be listed" refusal has no test; `lifecycle_update`, `trackers` and `run_verb` are not pinned strict by a test (only `doc create` is); five of the six commit subjects are longer than 72 characters.
- `show`: `--section` is fuzzy (the tiers of the `read_file` section reader), a duplicate `## Now` at one level takes the first while `now` refuses it, the usage line of `show`, `list` and `find` prints the literal `<key>` (a command template, asserted on purpose in `mod.rs` tests), `show` parses the headings more than once.
- `find`: `to_lowercase` is not full case folding (`ẞ`/`ss`, final `Σ`); the exact tokens `--all` and `--json` cannot be searched for; a file without parsable frontmatter is searched whole instead of counted as not read.
- `check` appears under "own verbs" in the open view as "(runs after the core check)", and `box <key> help check` adds the first docstring line of `check.py` for a box with a key (fixed in `9ace0ecbb` and `e36455f09`). An unreadable `check.py` reads as "no module docstring".
- `src/main.rs` doc of `Commands::Box` now says that `check` runs `check.py` (fixed in `9ace0ecbb`). Its root-view clause leaves out the `repository:` line that `open_root` prints first. The comment at `run_verb.rs` "the script is looked up among every script of the box" is false since `9ace0ecbb`. `.codescout/harness.md` still says the five verbs run "with no script and no Python"; line 22 states the `check.py` exception.
- `l help show --help` records `["help","show"]` while `l help show` records `["show"]`.

**Part of:** [[box-core-part-1-what-was-deferred-what-costs-what-2026-11-21]]
