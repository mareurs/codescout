---
kind: entry
status: done
title: Seven text defects of codescout box new and the template loader, none with a data effect
closed: 2026-11-22
created: 2026-11-21
direction: box
entry_kind: residual
log:
- '2026-11-21 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-22 open -> done codescout:150acfa9-7af0-461a-b307-7948c276939a'
source: docs/superpowers/plans/2026-11-21-box-templates-and-new.md
status_since: 2026-11-22
---

**Fixed** in `9ff10d2b0` on `experiments` (patch-id `59ecd43b0e206690716cfae9f9cacb2d94516aa3`; local, not pushed). `tests/cli_box.rs` 65 passed on the rebased branch; the full gate was green on the pre-rebase head. Left open as optional minors: a redundant `const FLAGS: &str = PARSE_FLAGS;` alias in `parse_args`; `visible` does not escape U+2028, U+2029 or bidi overrides and leaves a literal backslash; an unreachable `None => format!("{e:#}")` fallback in `read_template`. Seven small defects left by the last scoped re-review and the final review of box templates. None changes data; each is a wrong or misleading text.

1. The `broken` reason of a refused template link carries the read door's agent-facing hint ("the librarian reads … your file tools"). `read_template` in `src/cli/boxes/templates.rs` should show only the door's `message`.
2. `--project` placed after the template name lands among the template's arguments. The refusal that says it goes before the template name does not fire when `project_root` or the template lookup fails first (outside a repository, or in a repository without the template). Check `args.args` before `project_root` in `make` (`src/cli/boxes/new.rs`).
3. `--project=<dir>` after the template name gets the generic unknown-flag text. `parse_args` should match `starts_with("--project=")` too.
4. A root path with a line break prints Rust escapes in the `git -C` of the commit line, which a shell does not read back. Unrealistic, but the text is wrong.
5. In `read_template`, a NotFound race on a file that is not a link prints an absolute path, against the doc of the function (names the file relative to the root).
6. `codescout box new` (the list) prints `broken: <file>: <reason>` with the raw file name, so a newline or ESC in a template file name breaks the one-line text. True before the last wave too.
7. `take_summary` rejects `\n` in a summary but not `\r`.

**What would close it.** One small commit with a test for each; items 1, 2 and 3 first, because an agent can meet them.
