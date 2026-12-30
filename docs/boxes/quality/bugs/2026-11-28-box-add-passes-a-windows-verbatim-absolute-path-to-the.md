---
kind: entry
status: landed
title: Box add passes a Windows verbatim absolute path to the commit step
anchors:
- src/cli/boxes/write.rs sha256:1bfbe6970ee80836131786be09e385707887f7790155d4e955130a53ad3d72e1
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
- '2026-11-28 open -> landed codescout:anonymous'
- '2026-12-30 landed confirmed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: med
status_since: 2026-12-30
---

## Summary
On Windows, `box add` can file an entry but fail to auto-commit it when the collection uses `commit: new-entries`.

## Symptom
`not committed: //?/C:/... is not a clean repo-relative path`.

## Reproduction
On Windows at `75669938e`, exercise `box add` with a canonicalized checkout root and a slash-normalized verbatim path in the create reply.

## Root cause
The CLI converts the response path with `Path::strip_prefix(root)`. When the path spellings differ, it forwards the original absolute path to the commit validator.

## Evidence
Windows report `5eee095db`, section 4.

## Fix
Convert slash-normalized verbatim paths before stripping the checkout prefix. Keep an outside path unchanged so the commit validator still refuses it.

## Tests added
`box_paths_strip_the_windows_verbatim_root_from_write_replies` failed with the previous conversion and passed with the fixed conversion in an isolated Windows-target test under Wine. The full Windows test binary fails to compile at Unix-only permission calls in `src/server.rs`.

## Resume
Run `box add` end to end with Git for Windows and `commit: new-entries`.

## Fix provenance

- **SHA:** `5887b38bc3a93587eb8cc92ccf1c6e308f9ab2a2` (`experiments`)
- **patch-id:** `6bbc666500f316d98ecb86aa482bb9df30d65434`

## Now

Checked 2026-12-11 at `285903ea5`: the fix's test `box_paths_strip_the_windows_verbatim_root_from_write_replies` is in `src/cli/boxes/write.rs`, but it is `#[cfg(windows)]` and was not run on this Linux host. The cited SHA `1668e3b27` is not an ancestor of HEAD, so the change reached HEAD as another commit. Only the end-to-end run on Windows is left.

Checked 2026-12-26: the change is in HEAD as `5887b38bc` (the same patch-id as the SHA cited before; the provenance above is corrected). The end-to-end run on Windows is still not done, and this machine cannot do it, so the entry stays landed.
