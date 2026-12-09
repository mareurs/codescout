---
kind: entry
status: open
title: 'box-v2: a grep for Type-brace counts return types, so the plan listed 14 struct literals where 1 exists'
created: 2026-12-08
entry_kind: friction
log:
- '2026-12-08 open created codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
status_since: 2026-12-08
---

**What happened:** the Box v2 phase 1 plan listed 14 literal `CollectionSchema { .. }` constructions in 7 files. The code holds 1. The count came from `grep "CollectionSchema {"`, which also matches function return types (`-> &CollectionSchema {`). The plan also named `Lifetime::word()`; the method is `name()`.

**What I did:** the implementer found both and changed only what exists.

**Worth keeping:** a grep for `Type {` counts return types too; count struct literals by reading the hits, and read a type`s methods before a plan names one.
