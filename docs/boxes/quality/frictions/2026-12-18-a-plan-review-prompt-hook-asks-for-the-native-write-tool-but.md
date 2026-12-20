---
kind: entry
status: wontfix
title: A plan-review prompt hook asks for the native Write tool, but the write guard blocks Write on the scratchpad plan file; create_file wrote it
tags:
- hooks
closed: 2026-12-20
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:100cbc06-17f1-4e1b-8fd6-58c9ace01ee0'
- '2026-12-20 inbox -> wontfix codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 100cbc06-17f1-4e1b-8fd6-58c9ace01ee0
severity: low
status_since: 2026-12-20
tool: create_file
---

## Evidence (auto)

- row 641663 · call:box <private>/open · - · 2026-12-18 10:00:37.918 · exit code 2: no collection "<private>" has a readme under docs/boxes/<box>/; pass the address or the name of an existing collection, as `codescout box` lists them

## Closed

Not a codescout defect: the hook text is in neither this repository nor claude-plugins (no plan-review hook found), so it is a user-level or client prompt; the write guard is claude-plugins codescout-companion/hooks/core/guard-rules.mjs:55-57 (Write exempt only for images or `nativeTools`). Recovery took one call (create_file wrote it). Re-file in claude-plugins if wanted, together with [[2026-12-19-the-companion-hook-blocks-the-native-write-tool-for-a-file]].
