---
kind: entry
status: open
title: Box add passes a Windows verbatim absolute path to the commit step
anchors:
- src/cli/boxes/write.rs sha256:bce12da06fe6b9801767c476e7a005a190e4493aeda2fc3e1f7af36b026b9057
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
severity: medium
status_since: 2026-11-28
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

## Resume
Keep derived reply paths relative and normalize Windows absolute path spellings before applying the component-based containment check.
