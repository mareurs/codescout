---
kind: entry
status: adopted
title: 'One box holds several ledgers and streams: runtime takes residuals, recon and the rest as parts'
closed: 2026-11-25
created: 2026-11-24
entry_kind: idea
log:
- '2026-11-24 open created codescout:9b880af2-23db-4b95-9e16-ebb0c6f8d466'
- '2026-11-25 open -> adopted codescout:e92f6828-30de-424b-8042-683a37e13e68'
source: conversation with the operator, 2026-11-24, in the claude-plugins repository
status_since: 2026-11-25
when: later
---

**The idea (operator, 2026-11-24):** a box can contain several ledgers or trackers. The root box `runtime` would hold residuals, recon and the like as parts of itself, and not as sibling boxes. Explore it when there is time; it is not scheduled.

**What exists (measured 2026-11-24, claude-plugins repository, codescout 0.15.0):**

- One box is one collection folder with one readme. The root view lists each box on one line.
- `codescout box new runtime runtime-residuals` is refused: "the template runtime makes one box, with the key runtime".
- The workaround was a custom template at `.codescout/templates/residuals/readme.md` and a second box, `runtime-residuals`, with a `**Grown from:** [[runtime]]` line. The template needs `lifetime` and `summary`, and refuses `kind`, `title` and `template`.
- Entry keys are unique across the repository. `box runtime promote <entry> --to runtime-residuals` was refused until each entry got a new title, so a move between two sibling boxes renames the entry.
- In this repository the split already exists: `docs/boxes/runtime/residuals`, `streams/recon` and `ledgers/runtime` are three boxes.

**What is missing:**

- A way to say that a box owns parts: a folder per part with its own kinds, fields and statuses, or a `parts:` list in the one readme.
- One root-view line for the box, with a count per part, and `find` and `check` that cover every part.
- A rule for lifetime: `recon` ends and `runtime` never ends, so a part may end while the box stays.
- A move between parts that keeps the key.

**Cost against the Iron Law:** it adds a second level to a model that has one (surface, token cost, a second way to group). It is worth it only if the sibling-box route proves clumsy in use. The question for the experiment: after a month with `runtime-residuals` as a sibling, how many entries moved between the two, and how many times did an agent file in the wrong one?

**Rests on:** [[2026-11-18-the-root-box-is-the-runtime-box-with-verbs-from-the-binary]]

## Closed

**Promoted to:** docs/superpowers/specs/2026-11-24-box-collections-design.md

A box is now a folder `docs/boxes/<box>/<collection>/` that holds several collections, and `runtime` holds residuals, recon and the rest as collections of one box. The branch merged into `experiments` on 2026-11-25 (`b871a93d5`, fix `03cb4e1a2`).
