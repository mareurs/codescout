---
kind: entry
status: open
title: 'claude-patterns snapshot: a box verb wrote its state file, which the write-door guard forbids'
created: 2026-12-13
entry_kind: friction
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
status_since: 2026-12-13
---

**What happened:** I built `docs/boxes/context-engineering/claude-patterns/scripts/snapshot.py` to save a hash snapshot under `CODESCOUT_BOX_STATE`, because `src/cli/boxes/run_verb.rs:15` documents that variable as the verb's state folder, "created with a self-ignoring `.gitignore`". Its own tests passed and it was committed (0d8404877). The gate's Python lane then failed on `tests/test_box_verbs_write_only_through_the_door.py::test_no_verb_opens_a_file_for_writing`: a box verb may not call `open(..., "w")` or `os.makedirs`, and the `codescout` helper module has no write for the state folder. So the documented state folder cannot be written by any verb.

**What I did:** The verb now writes no file. A capture folder is the snapshot, and `--since <older capture>` compares the tools of two captures (10a54b21f).

**Worth keeping:** Before you write a box verb, read the docstring of `tests/test_box_verbs_write_only_through_the_door.py`: a verb reads and calls `codescout.box.*` / `codescout.doc.create`, and never writes a file, the state folder included. Run that test with the verb's own tests.
