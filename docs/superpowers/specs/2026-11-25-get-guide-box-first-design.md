---
anchors:
- src/prompts/mod.rs#PUBLIC_GUIDE_TOPICS sha256:c2da7e679af5ce243225bf939c26518d36ed34070b4807b6e01759030bfd70f1
- src/prompts/mod.rs#GUIDE_TOPICS sha256:a3bdb0d3273aa6cd9619699377abe8ff89ad22adf7358bc70196312ebce5f07b
- src/tools/core/guide_emit.rs#first_use_guide_gate sha256:d0efefa0c0bb14757d975c2b05180597e94110f722ec4ed64828ba6e8782b9f4
- src/cli/boxes/core.rs#first_box_call sha256:f17009b0363575090692ef69e8a430c56e3887eac8001adc46cf76dbd2d0901b
- src/cli/boxes/core.rs#help_text sha256:1147a947ce9f270bebe9fbafa07edb6363a42fe7dc31d67168d3fae6f82457e2
- src/tools/guide.rs#GetGuide sha256:fb603aa86a7c3e23acc79f6fba11291bf756096cd6f962a8488c4f62410e39f2
---

# get_guide, box first — design

Date: 2026-11-25. Owner: the operator. Supersedes, for its scope, the handoff plan
`/tmp/codescout-box-first-agent-guidance-plan.md` (written by a Codex session from a read-only audit at
`b6e9bb2a7`; that session implements none of it).

## Intent

Agents track and file work through boxes (`codescout box`). Today `get_guide` offers twelve topics,
most of them tool manuals, and the server instructions, the activation bootstrap and `CLAUDE.md` point
at them. The box CLI already teaches itself (`codescout box help`), so the guide repeats it by hand
and drifts from it.

This change makes `get_guide` box first: its public answer is the real output of
`codescout box help`, shown with the call, plus the citation grammar every box shares. One text, one
source, and the agent learns the call by seeing it.

## Goals

1. `get_guide()` lists exactly two public topics: `box` and `scribe`. The schema enum, the no-argument
   listing, its summaries, the unknown-topic reply and the tool description agree on that set.
2. `get_guide("box")` returns the line `codescout box help` and that command's output, rendered in
   process from the running binary, then the citation grammar. No hand-written copy of the card.
3. An agent sees the core card once per session: a `get_guide("box")` by the parent principal marks
   the box CLI's card as seen, so its next `codescout box <key>` prints the one core line only.
4. No advertising text (prompt slices, guide bodies, `CLAUDE.md`, `.codescout/*.md`, the tool
   description, the companion) names a topic that is not public. A test enforces it.
5. The destructive-call guard and the session opener keep working exactly as today.

## Non-goals (this change)

- Automatic guide delivery after a call (`relevant_guide_topic`, the coordinator's guide emitter, the
  door's `_guide`). It keeps running, over topics that are now internal (step 2, below).
- The box help deduplication (step 3, below).
- Any change to box verbs, box storage or the catalog.
- Creating a `bugs` box automatically in a project that lacks one.

## Anti-goals

- The guard holds no call after the change that it held before, or holds one it did not: a fail-open
  guard is the worst outcome, because no agent notices it.
- A second copy of the card, or of the citation grammar, anywhere.
- A pointer that sends an agent to `get_guide("<topic>")` and gets "unknown topic".

## Constraints

- **Base.** `feat/box-collections-20261124` and E7b-1 are merged into `experiments` (`03b53c836`,
  2026-11-25). Boxes live at `docs/boxes/<box>/<collection>/`; a bare collection name resolves when
  one box holds it (`codescout box bugs` opens `quality/bugs`). `tracker-conventions.md` is 1010 B
  under a 1024 B test cap. `codescout box help` prints 1923 B.
- **Companion first.** `../claude-plugins/codescout-companion/hooks/subagent-guidance.mjs:137` tells
  every subagent to call `get_guide("project-activation-bootstrap")` and lists retired topics;
  `skills/tracker-hygiene/SKILL.md:465` points at `get_guide("workspace-state")`. The plan sweeps all
  agent-facing companion text for pointers to non-public topics and adds a companion-side grep test
  (builder's call on its form). The subagent line is redundant today: the server already gives a
  subagent the short opener on its first call (`a_subagent_opener_ships_the_short_body`).
  `scribe-rules.mjs` points at `get_guide('scribe')`, which stays public. `wake-on-job-end.mjs:59`
  cuts a response at the `<!-- auto-injected` prefix: keep that prefix. The companion release on all
  four profiles is an operator gate before the server change ships (my call: the plan prepares the
  commit, the operator releases).
- **Prompt surfaces.** `server_instructions` has a 1900-character static budget
  (`STATIC_SLICE_CHAR_BUDGET`). Bump `ONBOARDING_VERSION` (now 36) once if the onboarding slice or
  `builders.rs` changes, never for the server-instructions slice (`src/prompts/README.md`).
- **Box CLI ledger.** The CLI records the card as seen in its own guide ledger, `box-<session id>`,
  topic `box-core` (`first_box_call`, `src/cli/boxes/core.rs`), keyed by `CLAUDE_CODE_SESSION_ID`,
  which a subagent shares with its parent.

## Today (verified at `b6e9bb2a7`; sizes and the box card rechecked at `03b53c836`; line numbers may have moved)

- One list, `GUIDE_TOPICS` (`src/prompts/mod.rs:449`), feeds four consumers: `GetGuide::new` (public
  listing and dispatch), the schema enum, `GuideIndex::try_build` (`src/prompts/guide_index.rs:333`)
  and `topic_body`.
- `GuideIndex` serves two internal jobs besides delivery: the post-call section emitter and the
  pre-call guard `first_use_guide_gate` (`src/tools/core/guide_emit.rs:372`). The guard's sections live
  in `librarian.md` (`serves: doc.move, doc.delete`, line 292, among others). If `librarian` leaves
  `GUIDE_TOPICS`, `topic_declaring` returns `None` and every destructive doc call runs unheld.
- The opener body is `project-activation-bootstrap` (full) or `SUBAGENT_OPENING_BODY` (short). It
  still sends bug work to `doc(action="find", kind="bug")` and lists retired topics.
- `inject_hint` (`src/tools/core/guide_emit.rs:110`) ends every auto-delivered section with
  `get_guide("<topic>") returns the full topic`.
- `get_guide` pointers occur in 13 guides, `source.md` (Iron Law 6 and the `## Deeper guidance` list),
  `memory-templates.md`, `CLAUDE.md` and 28 non-test Rust files.

## Approaches

- **A. Narrow the list, hand-write two guides** (the handoff plan). Smallest step. The box text then
  exists twice (guide and card), and the guide hits the 1024 B cap of `tracker-conventions.md`.
- **B. `get_guide` shows the real box help** (chosen by the operator). One source; the guide cannot
  drift from the binary; the agent sees the call it will make. Costs a dependency from the guide tool
  on `crate::cli::boxes::core`.
- **C. Retire `get_guide` from MCP.** Cleanest end state, largest change: four prompt surfaces, the
  companion, the tool-surface budget. Rejected for now.

## Design

### One registry, two visibilities

`GUIDE_TOPICS` becomes the internal registry (every topic with a body). A second, smaller list names
the public topics: `box`, `scribe`. `GetGuide` (listing, dispatch, schema enum, description,
unknown-topic reply) reads only the public list. `GuideIndex`, `topic_body`, the opener and the guard
keep reading the full registry, so they are unchanged. A test asserts the public list is a subset of
the registry and that `librarian` (the guard's topic) stays in the registry.

Rejected: a separate table of guard warning texts. It is a second method for one job, and it changes
the guard's ledger keys (`topic§heading`), which fork seeding and the companion's ledger snapshot
hooks (`hooks/lib.mjs`, `agent-guide-snapshot.mjs`) depend on.

### The `box` topic

The body is composed at call time:

```
`codescout box help` prints:

<core::help_text(root, None, None) — CARD + ROOT_HELP, verbatim, in a text fence>

<the citation grammar>
```

- Rendered in process, not through a subprocess: a subprocess may find another `codescout` on `PATH`,
  and a stale body was exactly what the audit caught.
- The citation grammar is the `## Citing` and `## Two entry lines the server reads` sections of
  `tracker-conventions.md`, trimmed to those sections (its layout paragraph repeats what the card
  says). The file stays the one home of that grammar; `tracker-conventions` stays an internal topic
  so post-call delivery and the tests that read `topic_body("tracker-conventions")` keep working.
- The body says in one line that boxes are listed by `codescout box` and opened by
  `codescout box <key>`, if the card does not already say so after `box-collections` lands.
- `scribe` keeps its body, with the linked-worktree line made conditional: write in the current
  checkout; add `--project <main>` only when the box refuses there (`worktree_write_refusal`) and main
  is the intended target.

### Seen once

When the parent principal (no agent id) fetches `box`, `GetGuide` also inserts `box-core` into the
`box-<session id>` ledger in `crate::cli::call::guide_hints_dir()`. A subagent's fetch does not stamp
it: the CLI ledger is shared with the parent, who may not have seen the card. Without a session id
(Codex, scripts) nothing is stamped. The reverse direction (a CLI card print stamping the MCP ledger)
is out of scope.

### Agent-facing text

- `source.md` server slice: the `## Deeper guidance` list becomes one line pointing at
  `get_guide("box")` for tracking work and `get_guide("scribe")` for handing tracker edits to a fork.
  Iron Law 6 drops "Name the guides they must fetch themselves" and keeps the brief rule.
- Both bootstrap bodies: bug and tracking work goes to `codescout box` (the boxes of this project)
  and `codescout box find "<words>"` before filing (it searches every live box, so the text names no
  key and holds in any project; my call). The topic list goes; the short body stops telling a
  subagent to fetch the full bootstrap.
- `inject_hint`: unchanged in step 1. Its trailing `get_guide("<topic>")` pointer still resolves under
  the decision below; step 2 removes it with the rest of automatic delivery.
- `memory-templates.md`, `.codescout/system-prompt.md`, `CLAUDE.md`: rewrite or drop each pointer to
  a non-public topic. Rust hints that name an internal topic still resolve (decision below) and wait
  for step 2.
- `untrusted-content` is shown nowhere: removed from the registry, the description and the bootstrap
  list; its file is deleted (git keeps it; residual
  `2026-11-25-the-untrusted-content-guide-leaves-every-agent-surface`).
- A project without a `bugs` box gets no recipe and no automatic create. The card's `ROOT_HELP`
  already names `codescout box new`; an agent creates a box when the operator or a local rule asks.

### Enforcement

- One test walks every advertising text (the prompt slices in `src/prompts/source.md`, the guide
  bodies, `memory-templates.md`, `.codescout/*.md`, `CLAUDE.md`, the `get_guide` description) and
  fails on any `get_guide("X")` or `get_guide('X')` whose `X` is not public. It reports `file:line`.
  It replaces hand enumeration. Rust hints and auto-delivery markers stay out of its scope until step
  2 (see the decision below).
- The guard: the existing `first_use_guide_gate` tests stay; add one that runs a held `doc.delete`
  through the real `GuideIndex` after the change.
- `get_guide("box")` contains `core::help_text(root, None, None)` byte for byte.
- `every_guide_topic_is_triggered_xor_declared_pull_only` and Gates 2 and 5 keep running over the full
  registry; the builder adjusts `PULL_ONLY_GUIDE_TOPICS` (drop `untrusted-content`) and nothing else
  in them.

## Later steps

- **Step 2 — automatic delivery.** Stop or reshape post-call guide delivery on MCP and on
  `codescout call`: the 11 `relevant_guide_topic` implementations, the emitters, the door's `_guide`,
  Gates 2 and 5, and moving the few useful facts (buffer `json_path` grammar, workspace pin rules)
  into the result hint or the tool schema. Its own design, after this one ships.
- **Step 3 — box help without duplication** (after `box-collections`). An agent reads the core once
  and it is enough; a custom box's help and view print only what differs from core. Today
  `codescout box bugs help` prints the core card itself and nothing of `bugs`. Audit what
  `codescout box <key>`, `codescout box <key> help` and the readmes repeat from the core, define the
  rule, and test it. In the same step, a missing box key gets a refusal that names `codescout box new`
  and the templates, distinct from an unresolvable project (today both are exit 2 with no reason
  code).

## Decided: what `get_guide(<internal topic>)` returns

Decided (operator, 2026-11-25): **B**. `get_guide()`, the schema enum and the description list only
`box` and `scribe`; an internal topic named exactly still returns its body. Reason: automatic delivery
keeps labelling blocks `<!-- auto-injected get_guide('librarian') § … -->`, three pull-only topics
(`librarian-runtime`, `error-handling`, `iron-laws-detail`) have no other way in, and some `librarian`
sections no call delivers. The enforcement test therefore checks advertising texts (prompt slices,
guide bodies, `.codescout/*.md`, `CLAUDE.md`, the tool description, the companion), not every Rust
literal or format string. Step 2 removes the unlisted door (residual
`2026-11-25-get-guide-serves-an-unlisted-internal-topic-by-exact-name`).

Rejected: A, refuse it (step 1 would rewrite every pointer and delete the pull-only topics); C, rename
the markers (the companion and many server tests change for little gain).

## Left to the builder

- Where the public list lives and how `GetGuide` reaches the principal and the hints directory.
- The exact wording of the new lines, within the style rules of `src/prompts/README.md`.
- Test names and module placement; mutation probes per `docs/conventions/testing-discipline.md`
  (at least: re-add a retired pointer, drop `librarian` from the registry, stamp `box-core` from a
  subagent).
- Verification from a fresh session against a binary built from the implementation checkout:
  `initialize.instructions`, `tools/list`, `get_guide()`, both bodies, an internal topic, one held
  destructive call.
