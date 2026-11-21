---
kind: entry
status: inbox
title: '`codescout box <key> <verb> --help` prints the help of `box`, and a verb has no help of its own'
created: 2026-11-21
entry_kind: friction
friction_kind: discoverability
log:
- '2026-11-21 inbox created codescout:150acfa9-7af0-461a-b307-7948c276939a'
session: 150acfa9-7af0-461a-b307-7948c276939a
severity: low
status_since: 2026-11-21
tool: box
---

**Observed 2026-11-21, session 150acfa9 (surface audit).**

**Call:** `codescout box frictions note --help`, to learn the flags of `note` before the first write.

**Result:** exit 0 and the help text of `codescout box` (KEY, VERB, ARGS, `--project`, `--json`). Nothing about `--title`, `--tool`, `--kind`, `--severity`, `--no-evidence`, `--minutes`, `--rows` or the stdin JSON form. The `box` help says the arguments reach the verb "as they are (hyphen values included)", but clap takes `--help` first.

**Cause, read in the code:** `.codescout/scripts/frictions/note.py` builds its parser with `Parser(prog="codescout box frictions note", add_help=False)`, so the verb has no help even when `--help` reaches it.

**Recovery:** 1 call. `grep("add_argument|stdin", path=".codescout/scripts/frictions/note.py")` gave the flags and the module docstring. This is a route around the tool: I read the source of the verb to learn its interface.

**Which admission rule:** the agent routes around the tool.

**Wanted:** `codescout box <key> <verb> --help` prints the module docstring of the verb (the box already reads its first line for the verb list). A write verb is the case where an agent most wants to read the flags before the first run.

**Not measured:** how often other sessions ask a verb for help. One observation.
