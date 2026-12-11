---
kind: entry
status: open
title: 'Box folder move: review findings deferred at the merge of 12a6b5e52 and d0a5d4f03'
created: 2026-11-24
entry_kind: note
log:
- '2026-11-24 open created codescout:b93b94fc-25c1-47de-aa74-0d437673c264'
status_since: 2026-11-24
topics:
- box-templates
---

All judged "can wait" by the reviews. Re-checked on 2026-12-11 against the code of `experiments`; two points are closed and four stay open. None of the four changes what a user sees today.

Closed:
- `.codescout/memories/research/python-script-runner-state-20261117.anchors.toml` is gone: only the `.md` of that memory and its `.history` copy exist.
- A live ledger that fails to load hides the finding: probably done. `check_root` loads the root ledger with `load_collection_lenient`, and `refusal` adds one sentence per old folder to the refusal of `check` (`src/cli/boxes/root.rs`). Not reproduced.

Open, with the place read on 2026-12-11:
- `NEW_USAGE` (`src/cli/boxes/new.rs:72`), `KEY_SPACE_HINT` (`new.rs:627`) and the clap doc comment (`src/main.rs:297`) spell `.codescout/box/templates/<name>/` literally. No test pins the folder: the test at `new.rs:1586` pins another phrase. Fix: a one-line pin test (`NEW_USAGE.contains(&format!("{TEMPLATES_DIR}/<name>/"))`), or a `macro_rules!` plus `concat!`.
- No source-scan test says that the three old literals appear in non-test src only in `OLD_FOLDERS` and `OLD_STATE_DIR` (`root.rs`). A future change could read an old path again and no test would fail.
- `legacy_folder_problems` (`root.rs:216`): the sentences give repo-relative commands without saying to run them from the repository root, and `tracked` is a constant per folder (`OLD_FOLDERS`, `root.rs:203`), so a never-committed `scripts` gets `git mv` and fails with "source directory is empty" (nothing lost). Not re-checked: a test with an old state folder that holds no record beside a new one that holds records.
- The scope line of `check_root` (`root.rs:441`) says "the old folders of the box system" without naming the three paths, and the `old folders:` line of the root view (`open.rs:1578`) is text only: no `old_folders` key in the JSON, though the RootFacts doc says a new line is named in both renderings.

Not re-checked: part B, the claude-plugins hook (its own test does not run against the main working tree; the plugin version and the checklist are the operator's).
