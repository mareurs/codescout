---
kind: entry
status: open
title: An evals skill with a box of its own that scores the buddies and the codescout correctness skills, recon first; and one box for everything about codescout, apart from runtime
created: 2026-12-01
entry_kind: idea
log:
- '2026-12-01 open created codescout:anonymous'
source: operator, 2026-12-01
status_since: 2026-12-01
when: later
---

**Idea (operator, 2026-12-01):** a skill that evaluates the skills of the codescout family, with a box of its own that holds the results. The agent loads the skill on demand, so it costs nothing in a session that does not evaluate. The first targets are the buddies and `reconnaissance`. Later targets are the other skills that check correctness and work like `reconnaissance` (a scout, a gate, a verdict).

**What exists today:**
- Evals are documents in `docs/evals/`. `reconnaissance-trigger.md` scores the description string. `reconnaissance-output.md` scores what happens after the skill fires: 15 scenarios, a rubric and a log of runs.
- The runs happen in another repository. The command in the log is `prompt-tdd run --config scenarios/reconnaissance/arm-recon.yaml --paired`. The 2026-09-04 sweep took 49 minutes (90 agent runs and 90 judge runs). The 2026-07-19 sweep cost about $27.
- Results live in prose. The status line of `reconnaissance-output.md` says "NOT yet run — n=0", and its own log holds three runs. A reader cannot ask "what was the last result, and for which version of the skill".
- `docs/evals/` lists no eval for a buddy. `codescout/prompt-hamsa` is a box for one buddy's audits.

**The case that prompted it (2026-12-01, one session, no control):** the operator asked which buddy helped and which got in the way. The answer was an impression. The measurable parts were two payload sizes (53,832 B for `architecture-snow-lion`, 24,793 B for `refactoring-yak`) and my count of the memories that applied (1 of 10 for the Snow Lion). What each buddy changed in the work could not be measured without a run that has no buddy.

**What is missing:**
- A place where one run is one entry: skill, version, scenario set, method (`--paired`, n), result, cost, and the path of the raw data. Today a second sweep means editing a long file.
- A way to ask "did this edit of `SKILL.md` help", with the margin rule (`--paired` rate delta, not a raw pass count) written once and not repeated in each document.
- A scenario format for a buddy. A buddy changes a voice, a memory set and a method, so its scenarios differ from those of a scout skill.
- A rule for the cost of a run: who pays, and what a run may spend.

**Second part: where the boxes live (operator's choice, to debate).** The operator wants everything that belongs to codescout in one box, apart from `runtime`. Not decided. What I can see today:
- The collections about codescout itself sit in four boxes: `knowledge` (`probes`, `laws`, `adr`), `quality` (`bugs`, `frictions`, `probes`, `prompt-hamsa`), `runtime` (`recon`, `probes`, `residuals`) and `pika`. `probes` exists three times.
- Skills that own a box create it as a top-level box in each project that uses them: [[2026-12-01-skill-owned-boxes-recon-hygiene-pika-frictions-are-created]]. One box for codescout could be their one home.
- Open questions: What does `runtime` hold afterwards: the work of the user's project only? What is the box called, and does it hold the eval results too? What does the move cost: `box repoint` for the catalog documents, `scripts/repoint_files.py` for other files, and every `[[key]]` that cites a moved entry? Does a skill-owned box in another project stay a top-level box, or become a collection of the codescout box?

**Related:** [[2026-11-26-runtime-skills-a-skill-that-keeps-its-own-script-schema-and]] (a skill with its own script and results; this idea is one use of it), [[2026-11-26-probes-live-in-their-box-as-script-and-entry-so-docs-probes]] (a measure as script plus entry).

**Questions for the brainstorm:**
- Is the evals skill a box with verbs, or a skill that writes entries into a collection of an existing box? Which one follows "one model and one method per job"?
- Where does a run happen: here, or in `prompt-engineering`? Does the box only hold the results of runs made there?
- Does a buddy get a baseline against "no buddy", as `--ablate` does for a skill?

**What would show it wrong:** if the evals run twice a year, the documents in `docs/evals/` plus a short log are enough. If a buddy's effect is too small to separate from run-to-run noise at n=3 (the finding for `reconnaissance`: L-15), the box would hold results that mislead.
