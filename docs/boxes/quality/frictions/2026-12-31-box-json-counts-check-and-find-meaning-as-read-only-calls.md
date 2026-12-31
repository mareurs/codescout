---
kind: entry
status: inbox
title: box --json counts check and find --meaning as read-only calls, but check runs the collection's check.py and --meaning writes the derived index
created: 2026-12-31
entry_kind: friction
friction_kind: other
log:
- '2026-12-31 inbox created codescout:07c750bc-72fa-4043-b640-cd9ea8ea8bd4'
session: 07c750bc-72fa-4043-b640-cd9ea8ea8bd4
severity: low
status_since: 2026-12-31
tool: run_command
---

`is_read_only_json` (src/cli/boxes/mod.rs) says that such a call "must never sweep, write, commit, or auto-initialize repository state". Tested 2026-12-31 in a scratch repository with strace:

- `box --json <collection> check` ran the `check.py` of the collection, and that script wrote a file into the repository.
- `box --json find --meaning` rewrote the derived index and made `~/.config/librarian/workspace.toml` when it was missing.
- `decisions` and `timeline` run `git ls-files --others`, which starts a configured `core.fsmonitor` program.
- `find`, `show`, `list` and `graph` changed no tracked file; they add a usage row when `.codescout/usage.db` exists, and a hint file for the session.

Who needs it: a caller that lets a read-only agent run box reads. Such a caller must take `--json` for the promise, and the JSON of a `find` is about 2.7 times its text (36 KB against 13 KB). Wanted: a `--read-only` flag that gives the text view under the same promise, and refuses the calls that cannot keep it.


## Evidence (auto)

- row 1286415 · references · - · 2026-12-31 11:37:16.147 · LSP request timed out after 30s: textDocument/references — hint: The server is busy. Meanwhile use grep(pattern="as_str", whole_word=true), then retry.
- row 1286361 · references · symbol_not_found · 2026-12-31 11:36:47.735 · symbol not found: impl ActiveScope/contains — did you mean 'impl DoctorScope/contains'? — hint: Use symbols(path) to list symbols. Trait impl methods use format 'impl Trait for Struct/method'.
- row 1286347 · references · symbol_not_found · 2026-12-31 11:36:35.332 · symbol not found: impl Sensitive/as_str — did you mean 'impl SensitiveString/as_str'? — hint: Use symbols(path) to list symbols. Trait impl methods use format 'impl Trait for Struct/method'.
