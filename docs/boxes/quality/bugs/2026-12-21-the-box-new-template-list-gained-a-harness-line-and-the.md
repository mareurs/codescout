---
kind: entry
status: fixed
title: the box new template list gained a harness line and the control-character test still counts three extra lines
anchors:
- src/cli/boxes/new.rs sha256:f598e2fb2ee687fd22048fa9d11561c8254427c9d39751cf0cca13810d69ff4d
closed: 2026-12-22
created: 2026-12-21
entry_kind: bug
log:
- '2026-12-21 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-22 open -> landed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-22 landed -> fixed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
severity: low
status_since: 2026-12-22
---

**What happens:** `cargo test --lib cli::boxes` on `experiments` fails `cli::boxes::new::tests::a_file_name_with_control_characters_is_shown_on_one_line_in_the_list` (`new.rs:1862`): `text.lines().count()` is 14 and the test expects `templates::builtin().len() + 3` = 13.

**Cause:** `af2854cfd` ("box help and box new point to the harness index") added the line `rules for a box and its verbs: .codescout/harness.md` to the template list. The list now has the header, one line per built-in template, the `scratch:` line, the harness line and the `broken:` line: `builtin().len() + 4`. The test was not changed with it.

**Fix:** expect `+ 4` (or count the fixed lines by name, so a new line does not break it again). This is a test-only change.

**Found by:** the targeted run of `cli::boxes` on 2026-12-21, in a worktree with only a code move (`usage-module`): 1809 passed, 2 failed, the other one is the bug of the `memory` type (`2026-12-21-the-memory-type-holds-the-status-in-force-but-names-its-verb`).

## Closed

Fixed in `58571e659` (`templates::builtin().len() + 4` in `src/cli/boxes/new.rs`) and verified on `experiments`: `cargo test --lib -- cli::boxes::names:: cli::boxes::open:: cli::boxes::new::tests::a_file_name_with_control_characters_is_shown_on_one_line_in_the_list cli::boxes::tests::` passed 232/232 (`0 failed`), including `a_file_name_with_control_characters_is_shown_on_one_line_in_the_list`.
