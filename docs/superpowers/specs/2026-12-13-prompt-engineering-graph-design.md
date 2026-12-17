---
anchors:
- src/librarian/lifecycle/relations.rs#rel_of_label sha256:32c4e627a60d7b5865083b526001dcafe8e48e7c318d5817c2349ed06d9d2c41
- src/librarian/lifecycle/anchor/mod.rs#parse_target sha256:aec46e39786ca2dcd7f699d02fd746f1b16041f934bd242483246e759962324f
- src/librarian/tools/graph.rs#derived_graph sha256:554e2212f3262f1f76cae9bfb624010dabb44f80ce3f0a40caad2c070a740b68
- .codescout/box/templates/context-map/readme.md sha256:02a1b4c1e040006f8540edbda0bc58e0a6031445cc6cbb924a7484f778325e05
---

# Prompt engineering graph: prompts decomposed into fragments and features, with traversal verbs

Date: 2026-12-13. Status: draft, for the operator's approval. Project 2 of 2: it rests on project 1,
[[2026-12-13-prompt-surface-segments-design]], which splits every prompt surface into named
segments and adds the anchor form `path.md#@<segment>`. A fragment is one segment.

**Later changes (2026-12-13, operator):** the collection moved from `knowledge/prompt-engineering` to
`context-engineering/composition`, and the template `prompt-engineering` is now `context-composition`
(`.codescout/box/templates/context-composition/`). The copy test is `tests/test_context_composition_copies.py`.
The paths of the template below keep their old name.

## Intent

The operator wants every prompt of the project held in a box called `prompt-engineering` and
decomposed into a graph, so that a new prompt can be composed from verified pieces by the features
it needs, the way the external consumer composes personas. The pain it removes: a rule copied by hand from
one prompt into another, and no way to see which prompts carry which rule.

The graph is stored in the box and read with traversal verbs. The prompt decomposition is the first
user. The same verbs are meant to serve a second graph later (decisions and their ADRs), which is
the trigger for moving them into Rust (see Approaches).

## Decided by the operator (2026-12-13)

- **The code stays the source of truth, for now ("B now, A later").** Prompts stay where they are
  (`src/prompts/source.md`, the guides, the Rust consts, `.codescout/system-prompt.md`). The graph
  describes them and points at them with anchors. `compose` prints a new prompt as text; a person or
  an agent puts it in the code. A later step ("A") may make the fragments the real text that the code
  assembles at run time. Nothing in this design may block that step.
- **Approach 1** (below): each node is a box entry, each edge is a relation line, the verbs are
  Python scripts of the collection.

## Goals

- A collection `context-engineering/composition` holds two kinds of node: `fragment` (a piece of
  prompt text, anchored at the code that holds it) and `feature` (a capability a prompt can have,
  such as "untrusted data is fenced" or "routes navigation to codescout tools").
- A prompt node is the existing `context-engineering/context-map` surface entry of that prompt. The new
  collection adds no prompt kind of its own.
- Edges are relation lines in the fragment's body:
  - `**Part of:** [[<surface key>]]` — the fragment occurs in that prompt (rel `part_of`).
  - `**Provides:** [[<feature key>]]` — the fragment gives that feature (rel `provides`).
  - `**Requires:** [[<fragment key>]]` — the fragment makes sense only with that one (rel `requires`).
  - `**Conflicts with:** [[<fragment key>]]` — the two must not be in one prompt (rel `conflicts_with`).
- Four verbs, run as `codescout box context-engineering/composition <verb>`:
  - `graph [<key>]` — every edge of the collection, or the edges within one hop of `<key>`, one line
    each: `<src> --<rel>--> <dst>`.
  - `neighbors <key> [--in|--out|--both] [--rel <rel>]... [--depth N]` — a breadth-first walk in either
    direction, over any entry key (also outside this collection).
  - `path <from> <to>` — the shortest chain of edges between two keys, ignoring direction, each hop
    printed with its rel and its direction.
  - `compose <feature key>...` — the fragments that give the asked features, closed under `Requires`,
    checked against `Conflicts with`, then printed in order with each fragment's anchor and text.
- A `check.py` reports: a fragment with no `Provides`; a feature that no live fragment provides; a
  `Requires` cycle; a `Requires` or `Conflicts with` line whose target is not a `fragment`.
- A seed: two surfaces decomposed for real, so the verbs are tried on true data (see Seed).
- A repo-local template `.codescout/box/templates/prompt-engineering/` with the `scripts/` folder, so
  another repository makes the same collection with
  `codescout box new <path to the template folder> <box>/prompt-engineering --title "…"`.

## Non-goals

- Assembling prompts at run time from the box (step "A").
- Any change in Rust beyond project 1. No new core verb, no change to `doc graph` (depth 1–3,
  outgoing only, stays).
- The collection in the external consumer repository. The template makes it possible; making it is a
  separate step in that repository.
- The decisions-and-ADR graph. The generic verbs (`graph`, `neighbors`, `path`) will work on it, but
  no ADR edges are written in this work.
- Decomposing every prompt of the project. The seed is two surfaces.

## Anti-goals (failure even if it works)

- A second copy of the prompt text in the box. The fragment's body describes and links; the text
  lives at the anchor. `compose` reads it from there.
- A codescout-only graph format. Edges are the relation lines the derived index already reads
  (`rel_of_label`, `src/librarian/lifecycle/relations.rs:108`): any `**<Label>:** [[key]]` line is an
  edge whose rel is the label in lowercase joined by `_`.
- Verbs whose output an agent cannot use without a follow-up call: each verb answers its question in
  one call, and a negative result names what it searched.

## Constraints (verified 2026-12-13)

- **Anchors are local to one repository.** `parse_target` refuses an absolute path and a `..`
  component (`src/librarian/lifecycle/anchor/mod.rs:144`); `prepare` requires a committed file in the
  same checkout (`src/librarian/lifecycle/anchor/prepare.rs:99`). So a codescout box can anchor only
  codescout prompts, and external consumer prompts need the collection in the external consumer repository.
- **`doc graph` walks outgoing edges only, to depth 1–3** (`derived_graph`,
  `src/librarian/tools/graph.rs:67`). **`doc get` with `include_links=true, links_direction="in"|"out"|"both"`
  gives one document's edges in either direction, at depth 1** (checked on
  `2026-11-29-a-spec-s-mechanism-paragraph-named-lifecycle-temp-and`). The verbs walk by repeated
  depth-1 `doc get` calls, which gives both directions and any depth.
- **A collection's `scripts/<verb>.py` runs as a box verb** through `codescout py`, and
  `from codescout import doc` exposes `get`, `graph`, `find` and the other `doc` actions. Example in
  use: `docs/boxes/codescout/recon/scripts/lessons.py` with `tests/test_lessons.py`.
- **`codescout box new` copies a template's `scripts/` folder** into the new collection, and takes a
  template by name or by folder path.
- **A fragment is one segment of project 1** and is anchored `path.md#@<segment>` (operator,
  2026-12-13: "refactor the whole surface by segment", form S1). `compose` cuts the segment's text
  from the file by its marker, with the same rule as project 1's parser. There is no CLI or `doc`
  action that returns a Rust symbol's body, so a fragment outside the scope of project 1 (a Rust
  const) prints its anchor and says to read it with `symbols(name=…, include_body=true)`.
- **Shared checkout.** Many sessions write at once, so one file per node (not one graph file) avoids
  write conflicts, and new entries commit through the box (`commit: new-entries`).

## Approaches

1. **Nodes as entries, edges as relation lines, verbs as collection scripts.** *Chosen.* Every node
   keeps its own anchor, status and history; `check` already flags a node whose anchored text changed;
   no Rust change for the first version. Cost: the graph is spread over many small files; the
   `graph` verb gives the one-screen view without storing the graph twice.
2. **One graph file per collection.** Rejected: the derived index would read an edge in `graph.md` as
   an edge *from* `graph.md`, not from the node, so it needs a new parser and a new check; one hot file
   in a shared checkout; anchors split away from the edges.
3. **Graph collections in Rust** (the readme declares node kinds and edge types; core verbs in every
   box). Deferred, not rejected: it is the step taken when a second box (the ADR graph) needs the same
   verbs. The scripts of this work are its prototype; their tests become its acceptance tests.

## Design

### The collection

Template `.codescout/box/templates/prompt-engineering/readme.md`, modelled on the `context-map`
template (`.codescout/box/templates/context-map/readme.md`):

- `box: knowledge`, `collection: prompt-engineering`, `lifetime: ledger`, `key_style: dated`,
  `commit: new-entries`.
- `entry_kinds: [fragment, feature]`; `anchored_kinds: [fragment]`; `judged_kinds: [fragment]`;
  `shared_anchor_kinds: [fragment]` (one heading may hold two fragments, and the context-map
  surface may share the anchor).
- Statuses as in `context-map`: `current` (open), `superseded` and `dropped` (terminal).
- The readme body states: what a fragment and a feature are, the four relation labels, how big a
  fragment is (one rule or one block that is copied or dropped as a unit), and the anchor rules
  copied from `context-engineering/context-map`'s readme.

### Entries

A fragment, for example:

```markdown
title: The navigation quickref routes "find X" to codescout tools by what the agent knows
kind: fragment, anchors: [src/prompts/source.md#@quickref-know-name sha256:…]

**Holds:** a table from what the agent knows (a name, a description, a pattern) to the tool to call.

**Part of:** [[<server_instructions surface key>]]
[[<system-prompt surface key>]]
**Provides:** [[<feature: routes navigation to codescout tools>]]
```

A feature has a title that names the capability, a one-line body that says how a reader can tell a
prompt has it, and no anchor.

### The verbs

All four read the graph through `doc get` (`include_links`, the direction they need) and print
plain lines. Shared code lives in one module of the `scripts/` folder (the builder checks that a
helper module beside the verb files is importable and is not listed as a verb).

- **Which edges are walked** *(author's call, from the builder check)*: the derived index returns
  every citation as an edge, prose `cites` included, so a walk over all edges finds chains through
  any spec that cites both ends. `graph`, `neighbors` and `path` therefore walk only the four rels of
  this collection by default (`part_of`, `provides`, `requires`, `conflicts_with`). Each takes
  `--rel <rel>` (repeatable) to name others, and `--rel any` to walk every edge. The ADR graph later
  passes its own rels; when it does, the default set moves into the readme (Approach 3).
- **Output shape:** one edge per line, `<src key> --<rel>--> <dst key>`; a node is named by its key,
  and once per output by its title. A negative result names the start key, the direction, the rels
  and the depth it walked.
- **`compose`:**
  1. For each asked feature, take the live fragments that `provide` it. When there are several,
     choose the one that `part_of` the most surfaces, and print the others on one line (lenient:
     do what was meant, say what was chosen).
  2. Add every fragment reachable by `requires`, transitively.
  3. If two chosen fragments are linked by `conflicts_with`, print both and the asked features that
     pulled them in, and exit 1 with no composed text.
  4. Order: the `requires` order first (a required fragment before the one that requires it), then the
     order of the asked features.
  5. Print, per fragment: its key, its anchor, then its segment text, or the read-it-yourself line
     for a symbol anchor.
  A feature that no live fragment provides is an error line naming the feature; the rest still
  composes, and the exit code is 1.
  A fragment whose anchor has drifted (the stored hash no longer matches the code, which
  `codescout box context-engineering/composition check --json` reports) is still printed, marked
  `DRIFTED — re-read and reaffirm`, and the exit code is 1. *(Author's call: the text is what the
  code holds now; hiding it would make `compose` disagree with the code.)*
- **Exit codes** follow the box verbs: 0 answered, 1 findings (conflict, missing feature), 2
  `NOT DONE — <reason>` (bad arguments, unknown key, `doc` failure).

### Seed

Decompose surfaces whose text overlaps, so `Part of` with two or more targets, a shared feature, a
feature with two providing fragments and `compose` are all exercised on real data (builder check,
verified 2026-12-13: `.codescout/system-prompt.md` shares no text with `server_instructions` today,
so the first draft's seed could not meet its own done-condition):

- the `server_instructions` surface (`src/prompts/source.md`, `<!-- @surface server_instructions -->`);
- the guide `iron-laws-detail` (`src/prompts/guides/iron-laws-detail.md`): the same Iron Laws, in
  long form, so one feature gets two providing fragments and `compose` must choose;
- the three variants of the opening guide: `project-activation-bootstrap.md` (1,047 bytes),
  `-subagent.md` (230) and `-reminder.md` (150), in `src/prompts/guides/`. They share at least the
  "ALWAYS VERIFY" rule, so one feature is `part_of` three surfaces.

The seed is done when `compose`, given the features of the subagent variant, prints text that a
reader can compare with `project-activation-bootstrap-subagent.md`, and `neighbors --in` on the
"ALWAYS VERIFY" feature lists the three variants through their fragments. *(Builder's-check
correction, the author's call.)*

## Left to the builder

- The exact feature list and fragment boundaries of the seed (the readme's size rule decides).
- The module layout inside `scripts/` and the test layout (the recon box's `tests/` is the model).
- Whether `graph` without a key walks from every live entry of the collection or reads all edges in
  one `doc find` call; whichever is fewer `doc` calls.
- The wording of the readme, within the project's prompt style rules (`src/prompts/README.md`).

## Revisit when

- A second box needs `neighbors` or `path` → move those verbs into Rust (Approach 3).
- The operator starts step "A" → the fragment body gains the text, and the anchor turns around (the
  code reads the fragment).
- `compose`'s "most surfaces" choice picks a wrong fragment in practice → make the choice an argument.
