---
kind: entry
status: fixed-verified
title: '`codescout box <key> <verb> --help` prints the help of `box`, and a verb has no help of its own'
closed: 2026-11-21
created: 2026-11-21
entry_kind: friction
friction_kind: discoverability
log:
- '2026-11-21 inbox created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-21 inbox -> fixed-verified codescout:9052a7f8-b1d8-425a-ab8b-066e65511c27'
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

## Closed

Fixed in box core part 1: `codescout box <key> <verb> --help` prints the verb's help, and the docstring of a script verb for a script verb. Fix: SHA 3269f23d3 (experiments), patch-id af8e64d81d0d025160a8ce31d21fafbb42670a06 (git patch-id --stable), with the core-name guard in 21c0afdde. Verified live on 2026-11-21 with the installed binary built from af7c7c896: `codescout box frictions note --help` prints the core card (first call of the session) followed by the docstring of `note.py` ("File one friction in the frictions inbox, with the caller's recent failed calls attached. …"), and not the help of `box`. Tests: verb_help_flag_prints_the_verbs_help_not_the_help_of_box (tests/cli_box.rs), a_script_with_a_core_name_is_not_run (src/cli/boxes/mod.rs).
