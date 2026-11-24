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

All judged "can wait" by the reviews.

- `.codescout/memories/research/python-script-runner-state-20261117.anchors.toml:21` anchors a path that no longer exists (a history memory).
- `NEW_USAGE` and `KEY_SPACE_HINT` in src/cli/boxes/new.rs and the clap doc comments of src/main.rs spell the folder literally and no test pins them: a one-line pin test (`NEW_USAGE.contains(&format!("{TEMPLATES_DIR}/<name>/"))`), or a `macro_rules!` plus `concat!`.
- No test fails if a future change reads an old path again: a source-scan test that the three old literals appear in non-test src only in `OLD_FOLDERS` and `OLD_STATE_DIR` (root.rs).
- The finding (root.rs `legacy_folder_problems`): the sentences give repo-relative commands without saying to run them from the repository root; `tracked` goes by folder name, so a never-committed `scripts` gets `git mv` and fails with "source directory is empty" (nothing lost); no test with an old state folder holding no record beside a new one that holds records; the scope line says "the old folders of the box system" without naming the three paths; a live ledger that fails to load hides the finding (check_root returns NOT SHOWN before root_problems); the `old folders:` root-view line is text-only (the RootFacts doc says a new line is named in both renderings: add an `old_folders` json key or change the doc); three walk branches have no test (a mode-000 subfolder, a link inside the old folder, a fifo: all correct at runtime); the doc comment of `legacy_folder_problems` says "(the link's target is the new folder)", a link can point anywhere; the `OLD_FOLDERS` doc comment has history wording; F1 treats a bare `*.pyc` outside `__pycache__` and any file under `__pycache__` as cache.
- Part B (claude-plugins hook): the hook's own test does not run against the main working tree; the plugin version and the checklist are the operator's.
