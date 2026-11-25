---
kind: entry
status: adopted
title: One shared add verb for every box
closed: 2026-11-22
created: 2026-11-18
entry_kind: idea
log:
- '2026-11-18 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-22 open -> adopted codescout:913e8652-e7da-47b8-88c6-4136c700c948'
source: conversation with the operator, 2026-11-18, session 65d9443f
status_since: 2026-11-22
when: next
---

**What exists (read 2026-11-18):** three copies of the verb "file one entry".

- `.codescout/scripts/residuals/add.py` and `.codescout/scripts/horizon/add.py`. The second is a copy of the first; only two docstrings and one example in a message differ. Both take the collection from `codescout.box.key()` and the folder from `codescout.box.dir()`, so neither holds a fact of its own box.
- `.codescout/scripts/albert-feedback/file.py` has the same `read_input`, the same `normalise` and the same title check. It adds a scrub of absolute paths and a search for candidate bugs.
- Each copy has its own test file with the same fake `codescout` module.

**What is missing:** a place for a verb that every box has. A verb is `.codescout/scripts/<key>/<verb>.py`, and `codescout box <key>` lists only that folder.

**Options:**

- The dispatcher falls back to a shared folder when a box has no verb of that name. Cost: a change to the binary, and `codescout box <key>` must list the shared verbs too.
- A box copies the verb from a reviewed set when it is created. Cost: the copies drift, and a fix must reach each one.
- Keep the copies. Cost: the third copy is made by hand, as this one was.

**Why now:** two concrete copies are equal and a third shares most of its code, so a shared verb has real users. The direction [[2026-11-18-an-auto-created-box-is-a-stream-with-a-mechanical-end]] also needs a reviewed verb that a new box can get without new code.

**Not checked:** how the dispatcher resolves a verb path (`src/cli/boxes/run_verb.rs` was not read).

## Closed

2026-11-22: The box-core spec (docs/superpowers/specs/2026-11-21-box-core-verbs-design.md) decides this idea, and the core add of `codescout box <key> add` (merged in c1f7bf49f) implements it for every box.
