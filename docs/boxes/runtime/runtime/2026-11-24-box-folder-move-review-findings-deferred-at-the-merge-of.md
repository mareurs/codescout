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

All judged "can wait" by the reviews. Re-checked on 2026-12-11 against the code of `experiments`: two points were already closed, and four were fixed the same day on the branch `box-folder-move-followups` (not merged when this was written). One check stays open.

Closed:
- `.codescout/memories/research/python-script-runner-state-20261117.anchors.toml` is gone: only the `.md` of that memory and its `.history` copy exist.
- A live ledger that fails to load hides the finding: probably done. `check_root` loads the root ledger with `load_collection_lenient`, and `refusal` adds one sentence per old folder to the refusal of `check` (`src/cli/boxes/root.rs`). Not reproduced.

Fixed on the branch `box-folder-move-followups`, each with a test that failed first or a mutant that the test kills:
- The template folder is pinned. `the_texts_that_name_the_template_folder_name_templates_dir` (`new.rs`) ties `NEW_USAGE` and `KEY_SPACE_HINT` to `TEMPLATES_DIR`; `the_box_help_names_the_template_folder` (`main.rs`) does the same for the clap doc comment. A changed character in each literal fails its test.
- `only_the_old_folder_constants_name_an_old_folder` (`root.rs`) scans the non-test source for the three old paths and expects them only in `OLD_STATE_DIR` and `OLD_FOLDERS`. A string that names `.codescout/state` in another module fails it.
- `legacy_folder_problems` asks `tracked_below` at run time, so a folder that was never committed, or holds no file, gets `mv` and not `git mv`. Each command sentence says "from the repository root". `OLD_FOLDERS` has no `tracked` field now.
- The scope line of `check_root` names the three old paths. `RootFacts` reads `old_folders` once; the text line `old folders:` and the new JSON array `old_folders` both show it.

Still open:
- Not re-checked: a test with an old state folder that holds no record beside a new one that holds records.

Not re-checked: part B, the claude-plugins hook (its own test does not run against the main working tree; the plugin version and the checklist are the operator's).
