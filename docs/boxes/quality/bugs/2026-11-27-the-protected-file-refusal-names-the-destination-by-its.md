---
kind: entry
status: open
title: The protected-file refusal names the destination by its absolute path, in every writer that asks check_write, doc(move) included
anchors:
- src/config/protected_files.rs sha256:bd2eeb168af9c7ab2e1b896174fbc83eca0d8cab3bec0804e024abf8cd1c687e
created: 2026-11-27
entry_kind: bug
log:
- '2026-11-27 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-27
---

**Summary:** The protected-config-file refusal of `config::protected_files::check_write` names the destination by its absolute path, so every writer that asks it returns a refusal with an absolute path. `doc(move)` asks it for the destination of a move (`src/librarian/tools/mv.rs`, the `check_write(&new_full, &content_before)` call before `create_dir_all`). Pre-existing, found while reading `mv.rs` during E7c-2 Task 4; not caused by E7c-2.

**Symptom:** `refusal` and `unloadable_refusal` (`src/config/protected_files.rs:304-325`) format `write denied: '{}' is a codescout configuration file and ...` with `path.display()`, and `check_write` receives the absolute path.

**Reproduction:** read `src/config/protected_files.rs:304-325` and the `check_write` call in `mv.rs`, on the branch `feat/e7b2-params-refusal-20261125` after Task 4. Not run end to end: a move of a markdown file onto `.codescout/project.toml` would show it.

**Root cause:** the message is built from the `Path` the caller passed; the one-line refusal rule of the doc tools (no absolute path) is not applied to this shared helper.

**Fix:** name the path relative to the project root, or take the display name as an argument; keep the message's other two parts (why, where instead). Every caller of `check_write` needs a look.

**Tests added:** none.

**Resume:** decide which callers hold the root; then fix the helper once and pin it with the `assert_names_no_path` check in `mv_derived_tests.rs`.
