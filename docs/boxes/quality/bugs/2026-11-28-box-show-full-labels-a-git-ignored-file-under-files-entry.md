---
kind: entry
status: fixed
title: box show --full labels a git-ignored file under files/<entry-key>/ as committed
anchors:
- src/cli/boxes/files.rs sha256:d569cebacbd1a94d133b3185ed0a1c5237c9908bf6c96c3f75b43a4697e9e3fb
closed: 2026-11-29
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:857b5cfe-dcdd-4a68-aa56-4f9d376b2e2b'
- '2026-11-29 open -> fixed codescout:anonymous'
severity: low
status_since: 2026-11-29
---

**Summary:** `codescout box <key> show <entry> --full` labels every file under `files/<entry-key>/` as `committed`, also a file that git ignores. An agent that reads the label believes a `__pycache__/*.pyc` is in the repository and that a clone will have it.

**Symptom:**

```
files:
  - docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/__pycache__/probe_ack_gates.cpython-314.pyc (32.6 KB, committed)
  - docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/probe_ack_gates.py (21.0 KB, committed)
```

**Reproduction:** on `a7a7041d4`:

1. `codescout box quality/probes show 2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which --full`
2. `git ls-files docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/` lists only `probe_ack_gates.py`.
3. `git check-ignore -v <the .pyc path>` prints `.gitignore:161:__pycache__/`.

**Root cause:** `src/cli/boxes/files.rs:1035` (and the JSON form at `:1058`) set the state from the folder only: `if f.hidden { "hidden" } else { "committed" }`. The file list walks the folder and keeps ignored files. Not measured: whether `check`, `promote` and the `files:` contract read the same list.

**Evidence:** first seen by a read-only scalability survey of the boxes on 2026-11-28; reproduced above by hand.

**Fix:** leave out of the list the files that git ignores, or label them `ignored`. A `__pycache__/` folder is the usual case; the run of a probe with `codescout py` writes it.

**Tests added:** none yet.

**Resume:** read who builds the list that `files.rs:1035` prints, then decide between leaving ignored files out and labelling them.

## Closed

entry_files asks git check-ignore for the files below files/<entry>/; show labels an ignored one `ignored`. Test: a_git_ignored_file_below_files_is_labelled_ignored_not_committed.
