# The context map: one anchored entry for each text an agent reads

Status: draft, waits for approval. Date: 2026-12-13.

## Intent

An agent in a codescout session reads many texts: the server instructions, the tool descriptions, the guides, the status block, the hint after a tool call, a refusal message, `CLAUDE.md`, a box readme. Today nothing says for one of them who reads it, when it arrives, what feeds it and what it must not hold. `src/prompts/README.md` § Surfaces lists some of them as prose with no anchors. A text can change and no check notices.

The external consumer repository solved this with a box, `context-engineering/architecture`: one entry for each text, anchored at the file or symbol that holds it. `check` names an entry when its text changes. This design takes that idea into codescout with the mechanism codescout already has.

## Goals

- One entry for each text an agent reads, with three facts: **When** it reaches the reader, **Fed by**, **Holds / must not hold**.
- Each entry anchored at the code that holds the text. A change of that code makes `codescout box context-engineering/context-map check` name the entry.
- An agent that must add a new surface finds the existing ones and the pattern to copy.

## Non-goals

- No new box verb, no new Rust code. The template and the entries use `anchored_kinds`, `judged_kinds`, `check` and `reaffirm`, which exist.
- No replacement of the build-time tests (`prompt_surfaces_reference_only_real_tools` and the others). They catch a stale tool name. The map catches a change of meaning.
- No second place for decisions. `knowledge/adr` keeps them.

## Anti-goals

- A map that is wrong is worse than no map. An entry that nobody re-reads after `check` flags it makes the map lie. The first batch must stay small enough for one session to keep current.
- A byte count in an entry. Budgets stay in `src/prompts/README.md` and in the probes.

## Verified constraints (2026-12-13)

- An anchor is a path inside the repository, `path`, `path#symbol` or `path.md#heading`. `codescout box <key> add --anchor ../x` fails with ``has a `..` component``, and an absolute path fails with `is absolute`. A symlink that leaves the root fails with `Outside` (`src/librarian/lifecycle/anchor/prepare.rs`). Run on a scratch repository: both spellings refused, `f.md` accepted.
- The anchored file must be tracked, not ignored, and equal to `HEAD`. The files in the first batch are tracked (`git ls-files`), among them `.codescout/system-prompt.md` and `CLAUDE.md`.
- The hook texts (`[cs-hint]`, `[cs-verified]`) live in `../claude-plugins/codescout-companion/hooks/`. That is another repository, so no anchor can name them. That repository has its own `docs/boxes/`.
- The external consumer repository records this lesson: anchor each const that holds text, and the function that joins them, not the whole file. A whole-file anchor flags the entry for any change of the file. A function anchor misses a change of a const it reads.

## Approaches

**A. One new collection `context-engineering/context-map`, one kind `surface` (picked).** A repository template `context-map`, copied from `adr` and `laws`. Decisions stay in `knowledge/adr`. Cost: a new surface for agents to learn, which the Iron Law asks us to name. It buys the one question "who reads this text" a place. It replaces the prose list in `src/prompts/README.md` § Surfaces, which then points to the box.

**B. Copy the external consumer box whole: `architecture` with `surface` and `decision`, plus a `lessons` collection.** Two collections and a second place for decisions. `lessons` overlaps `codescout/prompt-hamsa`, `codescout/tool-usage-patterns` and `knowledge/laws`. Rejected: it adds a second way to do two jobs that have a way.

**C. Only extend `src/prompts/README.md` § Surfaces and add a test.** Cheap, but a test can check that a name exists, not that a meaning is unchanged. The anchor already does the second. Rejected.

## Design

### Template

`.codescout/box/templates/context-map/readme.md`, version 1:

- `entry_kinds`, `anchored_kinds`, `judged_kinds`: `[surface]`.
- `statuses`: `current` (open), `superseded` (terminal), `dropped` (terminal). `initial_status: current`.
- `fields`: `reader` (scalar, required).
- `commit: new-entries`, `key_style: dated`, `hot_cap: 12`, `lifetime: ledger`.

### Entry

Title: `<who> reads <what>, <when>`. Body, three lines:

```
**When:** ...            (the event that delivers the text, with file:line)
**Fed by:** ...          (what fills it at run time: a config key, a status, a memory)
**Holds / Must not hold:** ...
```

`reader` names a part: `every MCP client`, `every subagent`, `a model after a tool call`, `the operator`. An entry with no anchor is allowed only for a text outside this repository; its body then names `<repo>:<sha>` and the path.

### First batch (about 12 entries; the builder confirms each anchor)

| Surface | Anchor |
|---|---|
| `server_instructions` slice | `src/prompts/source.md#…` of its headings, and `SERVER_INSTRUCTIONS` in `src/prompts/mod.rs` |
| `onboarding_prompt` slice | `src/prompts/source.md#…` of its headings, `src/prompts/builders.rs` |
| Project status block | `build_project_status_segments` in `src/prompts/mod.rs` |
| Guide delivery at session start, subagent start and reminder | `SESSION_OPENING_GUIDE`, `SUBAGENT_OPENING_BODY`, `REMINDER_OPENING_BODY`, `GUIDE_TOPICS` |
| The 12 guides, grouped by trigger (one entry for each group) | `src/prompts/guides/*.md` |
| The guide hint after a tool call | `src/tools/core/guide_emit.rs` |
| The text of `workspace(action="activate")` | `src/tools/config/activation_text.rs` |
| A refusal (`RecoverableError`) and its hint | `src/error.rs` |
| `tools/list` descriptions | one entry; anchors at the registry files |
| `.codescout/system-prompt.md` | the file |
| `CLAUDE.md` | its section headings |
| A box readme as the reader sees it | `src/cli/boxes/` the symbol that prints it |

The hook texts of the companion plugin come as a second step, as unanchored entries, or as a collection of the same template in the `claude-plugins` repository (the operator decides).

### Rules the template states

- Write an entry when a text reaches an agent through a path no entry names yet.
- When `check` names an entry: re-read the code, then `reaffirm` or `supersede` it. Do not leave it flagged.
- Anchor each const that holds text, and the function that joins them.

## Left to the builder

- The exact anchors and headings of the first batch, and whether a Rust `const` anchor works as the TypeScript one did in the external consumer. Test one before the batch.
- The wording of the template readme.
- The one-line pointer in `src/prompts/README.md` § Surfaces, and the line in `CLAUDE.md` § Prompt Surface Consistency, in the same commit (that section requires it).

## Calls I made (change any of them)

1. `decision` kind left out: `knowledge/adr` exists.
2. Collection under `knowledge`, not a new top box: it answers "what is true", like `laws` and `adr`.
3. The first batch covers codescout only: no anchor can reach the plugin repository.
4. The `Check:` line and the operator-only `validated` gate of the external consumer are not in this design. They are later, separate steps.

## What this costs, by the Iron Law

- Adds one collection: costs **Simplicity** (one more place) and **Token economy** (entries an agent may read). Worth it because the question has no place today and the map is read on demand, not injected.
- Costs upkeep: **Few turns** for the agent that changes a surface, because `check` names the entry.
