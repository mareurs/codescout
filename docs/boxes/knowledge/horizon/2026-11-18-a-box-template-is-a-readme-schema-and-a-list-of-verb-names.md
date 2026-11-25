---
kind: entry
status: superseded
title: A box template is a readme schema and a list of verb names
closed: 2026-11-24
created: 2026-11-18
entry_kind: idea
log:
- '2026-11-18 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-24 open -> superseded codescout:b93b94fc-25c1-47de-aa74-0d437673c264'
source: conversation with the operator, 2026-11-18, session 65d9443f
status_since: 2026-11-24
when: next
---

**The idea (operator, 2026-11-18):** the runtime box holds templates, and a new box is made from one. The stream `residuals` is the first: a plan that starts gets its own stream of residuals from the template. More templates follow.

**Rests on:** [[2026-11-18-the-root-box-is-the-runtime-box-with-verbs-from-the-binary]]

**What exists (read 2026-11-18):**

- `doc(create)` with `kind: collection` renders a readme from the schema keys in `extra` and the prose in `body`. So a template needs no new write path: it is the input of that one call.
- The pattern has repeated by hand. `docs/trackers/` holds 43 files named `*-session-log.md` (17 live, 26 in `archive/`), and `docs/TAXONOMY.md` gives them the same two entry families, frictions and wins (the files were counted, not opened). Residuals were kept before as `docs/trackers/archive/2026-08-18-guide-ledger-residuals-2026-11-24.md` and as the `S-NN` family that `docs/TAXONOMY.md` names "Session residuals".
- The ledger `horizon` was made by hand on 2026-11-18: one `doc(create)` call, a copy of the verb `add`, a copy of its test, and one commit.

**What is missing:**

- **A place.** A folder of templates in the root box, each with its schema, the prose of its readme and the names of its verbs. The binary can carry a default set; a repository can commit its own.
- **A command that makes the box.** It asks for what a template cannot know: the key, the title, the owner, and for a stream the end condition. It writes through the door.
- **Verbs by name, not by copy.** A template that copies code breaks the rule of [[2026-11-18-an-auto-created-box-is-a-stream-with-a-mechanical-end]] that creation writes no new code. With [[2026-11-18-one-shared-add-verb-for-every-box]] a template names its verbs and copies nothing.

**First templates, each with real instances:** a stream of residuals for a plan; a session log with frictions and wins; a ledger of feedback from one tester (`albert-feedback` is the only instance of this one).

**What it costs:** a box made from a template owns its readme from then on, so a later change of the template does not reach it. That is a choice: the other way, a template that rewrites existing readmes, changes files that entries already obey.

**Not checked:** whether `doc(create)` in collection mode accepts every schema key a template needs in one call; `horizon` used `commit`, `hot_cap`, `stale_after`, `fields` and `statuses`, and all were accepted.

**What would show it is wrong:** the second and third box made from one template each need a different schema, so the template saves nothing.

## Closed

Superseded on 2026-11-24 by docs/superpowers/specs/2026-11-24-box-template-bundles-design.md. A template becomes a folder bundle (readme, verbs, tests, version) that `box new` copies by name or by path, so the box works without the skill that brought it (the operator's decision). "Verbs by name, not by copy" no longer holds. The rule of [[2026-11-18-an-auto-created-box-is-a-stream-with-a-mechanical-end]] still holds: it concerns automatic creation, and the copied verbs are reviewed through the commit.
