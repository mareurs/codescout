---
kind: entry
status: promoted
title: A write takes its content from a file or a buffer, so bytes on disk never pass through the model
closed: 2026-12-13
created: 2026-12-13
entry_kind: idea
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-13 open -> promoted codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
source: operator, 2026-12-13, from context-engineering/claude-patterns
status_since: 2026-12-13
when: later
---

**Valid:** dated 2026-12-13

**Rests on:** [[2026-12-13-bytes-on-disk-go-to-the-server-by-path-and-never-pass]] (the Claude pattern, marked by the operator on 2026-12-13). claude-artifacts' `publish_files` takes `path` for each file so "their bytes do not pass through you".

## Idea

A codescout write can take its content from a file path or an `@cmd_*` / `@file_*` buffer, so text that is already on disk or in a buffer reaches the file without the model retyping it.

## What exists today

Checked 2026-12-13 at `experiments`:

- Large results stay out of the context as `@cmd_*` and `@file_*` buffers, and `run_command` takes those handles in its command.
- `create_file` requires `content` as an inline string (`src/tools/create_file.rs:78`, read at `:124`), so a copied or generated file passes through the model.

## What is missing

- A content source on `create_file` (and on `edit_file` text) that names a path or a buffer.
- A count from usage.db of creates whose content was already on disk or in a buffer, to size the gain.

## Costs

- IRON LAW 1, simplicity: a second input form beside inline `content`.
- A path source must keep the write door's checks: the key check, the audit and the commit step.

## What would show it wrong

The usage count shows few such creates, or agents keep retyping the content when the source form exists.

## Closed

**Promoted to:** docs/trackers/capability-proposals.md, CAP-20
