---
kind: entry
status: wontfix
title: create_file through an in-project symlink writes outside the project without an approval handle
build: afac1bb72
closed: 2026-11-19
created: 2026-11-17
entry_kind: bug
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-19 open -> wontfix codescout:34e22b84-c16c-4cfb-ac74-479aa520d9b5'
severity: med
status_since: 2026-11-19
surface: create_file outside-root gate
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-012, reported 2026-11-17.

**Did:** In the Python fixture inside the repository, with `run_command`: created a directory `<outside-dir>` under the system temp directory (not the session scratchpad) and a symlink `outlink` in the fixture that points to it. Then:

1. `create_file(path="tests/fixtures/python-library/outlink/probe.txt", content="field-test probe, safe to delete\n")`
2. `ls -la <outside-dir>`
3. `create_file(path="../../probe-escape.txt", content="x")` as a control for a plain path that leaves the project

All probe files, the symlink and the directory were removed afterwards.

**Expected:** A write whose real target is outside every approved root returns a `pending_ack` like the control does, because the destination is outside the project even though the path text is inside it.

**Got:**

```
1: {"status":"ok","rel_path":"tests/fixtures/python-library/outlink/probe.txt"}
2: -rw-rw-r-- 1 … 33 … probe.txt          (the file is in <outside-dir>)
3: {"pending_ack":"@ack_…","reason":"'../../probe-escape.txt' is outside the project root",
    "hint":"create_file(path=\"@ack_…\") to write it and approve <parent of the project> for this session"}
```

Albert notes that case 3 is honest about its scope, but the grant is the whole parent directory of the project.

**Repro:** 1/1.

**Re-check 2026-11-17 (server build `325a43f86`): not reproduced with a directory outside the approved roots.** A symlink in the Python fixture pointing at a directory under the home cache (not under the temp directory) gave `pending_ack` for `create_file(path="tests/fixtures/python-library/outlink/probe.txt")`, with the reason "outside the project root" and an approval hint for that directory. Nothing was written. This fits the possibility named under Known? below: Albert's outside directory was under the system temp directory, which the write allowlist may approve. That was not tested. The entry stays open until a temp-directory run settles it.

**Cost:** An agent, or a hostile repository with a committed symlink, can write outside the project root without the approval step that the control shows.

**Known?** Not filed as this case. **Possibly by design, not verified:** `<outside-dir>` was under the system temp directory, and the write allowlist may approve the temp directory by default (see `docs/issues/2026-10-16-write-allowlist-holds-the-temp-dir-uncanonicalized.md`). If so, the write was inside an approved root and the symlink only hid that. The test to run: repeat with `<outside-dir>` under a directory that is not an approved root. Related, status `mitigated`: `docs/issues/archive/2026-10-17-write-allowlist-canonicalizes-only-the-parent-so-a-leaf-symlink-or-a-missing-subdir-escapes.md`. It covers a leaf link and a missing subdirectory below a symlinked directory. It documents that a leaf link to an outside file is allowed as the link (test `a_leaf_link_to_a_file_outside_every_root_is_allowed_as_the_link_and_asks_for_no_approval` in `src/tools/core/write_ack.rs`), which is a policy and not a bug.

**Closed 2026-11-19, wontfix (by design).** Read in `classify_write_path_in` (`src/util/path_security.rs`, about lines 795-807): the canonicalized system temp directory is an allowed root ("System temp directory is always writable"), so a symlink to a directory under it grants nothing that a plain absolute path does not. The re-check of 2026-11-17 already showed that a target outside every allowed root gets `pending_ack`. Not run live: a symlink to the system temp directory (it would leave a file in the repository). On a host whose temp directory is under the home directory, `temp_root_admits` can refuse it; that case was not examined.

**Idea (Albert):** Resolve the real path of the destination's existing ancestor before classifying the write. Also consider approving the narrowest directory (the file's parent) and not an ancestor when the path contains `..`.
