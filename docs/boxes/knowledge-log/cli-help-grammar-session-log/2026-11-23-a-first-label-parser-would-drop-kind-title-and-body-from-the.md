---
kind: entry
status: done
title: A first-label parser would drop kind, title and body from the create help
closed: 2026-11-23
created: 2026-11-23
entry_kind: friction
status_since: 2026-11-23
archived: 2026-11-30
---

## F-2 — A first-label parser would drop kind, title and body from the create help

**Valid:** dated 2026-11-23

**Observed:** The spec (after [[knowledge-log-cli-help-grammar-session-log:F-1]]) said the help and `advertised.rs::strip_label` share one label parser. `strip_label` reads only the FIRST label (`description.split_once(':')`).

**Reality (measured on `codescout call doc --schema`, 64 properties):** 1 property has no label (`action`). 6 carry more than one label segment, each opening a sentence: `kind` [find, create], `status` [find, create/update], `limit` [find, event_list, list_stale], `title` [create, append_entry], `body` [create, append_entry], `augment` [augment, create]. Script: segments matching `(^|(?<=[.;] ))([a-z_]+(/[a-z_]+)*):\s` whose tokens are all action names.

**Cost avoided:** a shared first-label parser would list `create` without `kind`, `title` and `body`, the parameters a `create` caller needs most, with no failing test (the help would look complete).

**Resolution:** the help gets its own parser that reads every label segment and keeps only segments whose tokens are all actions. `strip_label` keeps its first-label contract, which its pinned tests define. No shared parser: the two have different contracts.

**Index row:** | F-2 | 2026-11-23 | med | plan-drift | fixed-verified | **A first-label parser would drop kind, title and body from the create help** — 6 of 64 doc properties carry several label segments |
