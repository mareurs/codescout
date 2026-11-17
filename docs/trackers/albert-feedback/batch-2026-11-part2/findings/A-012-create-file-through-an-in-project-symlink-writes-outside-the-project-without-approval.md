# A-012 — `create_file` through an in-project symlink to an unapproved directory writes the file without an approval handle

- **Kind:** bug
- **Severity:** med
- **Surface:** `create_file` (outside-root write gate)
- **Date:** 2026-11-17
- **Build:** afac1bb72

**Did:** in the Python fixture inside the repository, with `run_command`: created a directory `<outside-dir>` under the system temp directory (not the session scratchpad) and a symlink `outlink` in the fixture pointing to it. Then:

1. `create_file(path="tests/fixtures/python-library/outlink/probe.txt", content="field-test probe, safe to delete\n")`
2. `ls -la <outside-dir>`
3. `create_file(path="../../probe-escape.txt", content="x")` as a control for a plain path that leaves the project

All probe files, the symlink and the directory were removed afterwards.

**Expected:** a write whose real target is outside every approved root returns a `pending_ack` like the control does, because the destination is outside the project even though the path text is inside it.

**Got:**

```
1: {"status":"ok","rel_path":"tests/fixtures/python-library/outlink/probe.txt"}
2: -rw-rw-r-- 1 … 33 … probe.txt          (the file is in <outside-dir>)
3: {"pending_ack":"@ack_…","reason":"'../../probe-escape.txt' is outside the project root",
    "hint":"create_file(path=\"@ack_…\") to write it and approve <parent of the project> for this session"}
```

Case 3 is honest about its scope but note the grant is the whole parent directory of the project.

**Repro:** 1/1, measured 2026-11-17.

**Measured:** 2026-11-17: the three calls and the `ls`.

**Root cause:** not investigated. The codescout tests include `a_leaf_link_to_an_outside_path_is_written_as_the_link_and_mints_no_ack` in `src/tools/core/write_ack.rs`, which covers a link as the leaf; a link as an intermediate directory may be outside that case.

**Evidence:** quoted above.

**Cost:** an agent (or a hostile repository with a committed symlink) can write outside the project root without the approval step that the control shows.

**Known?** No.

**Idea:** resolve the real path of the destination's existing ancestor before classifying the write; also consider approving the narrowest directory (the file's parent) rather than an ancestor when the path contains `..`.
