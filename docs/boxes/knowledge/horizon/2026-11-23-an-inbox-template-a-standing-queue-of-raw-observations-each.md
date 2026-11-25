---
kind: entry
status: adopted
title: 'An inbox template: a standing queue of raw observations, each ending in one verdict'
closed: 2026-11-24
created: 2026-11-23
entry_kind: idea
log:
- '2026-11-23 open created codescout:005a8613-5cd2-4c5b-8841-ce5e30f918bb'
- '2026-11-24 open -> adopted codescout:b93b94fc-25c1-47de-aa74-0d437673c264'
source: operator and session 2026-11-24, after the recon box change
status_since: 2026-11-24
when: now
---

**Idea:** an `inbox` box template. It is a standing, repository-level queue of raw observations (friction, win, lesson, idea, question, residual). One call files an entry. Each entry ends with one verdict: `promoted` to a durable box or file, `done`, or `dropped`. The operator rates the pattern high: `when: now`.

**What exists today:** three boxes already follow this lifecycle and have never named it.
- `frictions` starts entries as `inbox`, then `open`, and ends them as `fixed-verified`, `wontfix`, `duplicate` or `not-a-friction`.
- `runtime` is the singleton root ledger for what no other box takes. Its statuses are open, blocked, done, promoted, dropped and superseded.
- `worklog` is a stream with the same verdicts, but it ends with its work stream.

The destinations of a promoted entry are the keep boxes: `laws` (`in-force`), `adr` (`accepted`) and `debug` (`current`). So the system has two roles, capture and keep.

**What is missing:** a template that says "raw observations awaiting a verdict" and is not a stream. The `recon` box of a repository is made from `worklog` today, so its readme says "one work stream that ends", which is wrong for it. A sketch of the template: `lifetime: ledger`, `singleton: false`, `commit: new-entries`, `stale_after: 30d`, kinds as above, a `topics` field, statuses `open` then `done | promoted | dropped`.

**Open reading:** `runtime` is already the root inbox, and it lacks only the kinds `friction` and `win`. Adding them would give the recon skill an existing box and drop the box-creation step. A new template is worth its cost only if a domain inbox must stay apart from the root one.

**IRON LAW:** pays known patterns (inbox, triage) and few turns. Costs simplicity: a fourth built-in template that overlaps `runtime` and `worklog`.

**Not verified:** whether `laws` and `debug` are repo-local templates, as `adr` is. If they are, the keep role is not portable.

**What would show it wrong:** a second domain (tracker hygiene is the likely one) that fits `runtime` with two added kinds and needs no template of its own.

**Build trigger:** build the template when a second skill needs a domain inbox.

## Closed

Adopted on 2026-11-24 in docs/superpowers/specs/2026-11-24-box-template-bundles-design.md, section "The inbox shape": the shape ships first as the recon skill's own template bundle (part 2, in claude-plugins), and the core keeps its three built-ins. The build trigger stays: when a second user of the inbox shape appears, it moves into the built-ins or a shared template repository.
