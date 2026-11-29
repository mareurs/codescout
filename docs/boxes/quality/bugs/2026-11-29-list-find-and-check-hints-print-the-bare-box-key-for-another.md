---
kind: entry
status: wontfix
title: list, find and check hints print the bare box key for another session's scratch box
anchors:
- src/cli/boxes/read.rs sha256:2307cb933203b4560b8bfa9d27982bdb573a53f4197bb0275252874a621f296d
closed: 2026-11-29
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:b6c335ee-fe22-46c4-988b-3d13ea5b4cdd'
- '2026-11-29 edited:severity codescout:b6c335ee-fe22-46c4-988b-3d13ea5b4cdd'
- '2026-11-29 edited:unverified codescout:b6c335ee-fe22-46c4-988b-3d13ea5b4cdd'
- '2026-11-29 open -> wontfix codescout:b6c335ee-fe22-46c4-988b-3d13ea5b4cdd'
severity: low
status_since: 2026-11-29
unverified: 'reachability: no path is known to reach these lines for a scratch box'
---

**Summary:** Hints of `scratch --session <id> ...` now name `--session` through `Scratch::named()`. The shared read paths still print the bare key, so a next step printed for another session's box acts on the caller's own box.

**Symptom:** `src/cli/boxes/read.rs:619` prints `codescout box {key} check`; lines 1180, 1181, 1794 and 1795 print `codescout box {key} check` as well. `list_in` and `find_in` take `SCRATCH`, not `named()`.

**Reproduction:** Not reproduced. The re-review read the code and judged it unreachable today: it needs a `check` verb on the scratch folder, which a scratch box does not have. `unverified`: reachability.

**Root cause:** `src/cli/boxes/read.rs:619` and the `scope` lines build the hint from the plain key.

**Evidence:** The scoped re-review of the final fix wave of the scratch box (I1 fix) named these as out of scope.

**Fix:** Give `list_in` and `find_in` the same `named` input that `show_in` already takes.

**Tests added:** none.

**Resume:** Decide first whether any path reaches these lines for a scratch box; if none does, close this `wontfix`.

## Closed

Not reachable. `scratch` calls `list_in` with `has_check=false` (src/cli/boxes/scratch.rs:194), so the `box {key} check` hint of read.rs:619 never prints for a scratch box. `find` and `meaning` are not scratch verbs, so lines 1180 and 1794 are never reached either.
