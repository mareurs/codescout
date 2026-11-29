---
id: '2a543775def8bb86'
kind: spec
status: active
title: 'Entry tags: system frictions get a tag and the box core filters on tags: design'
anchors:
- src/cli/boxes/check.rs#tag_drift sha256:7d3c45ad879bb01c9928f0b8b830b61cd4b687b7e0dbdc144c7462d9d29cd9ac
- src/cli/boxes/read.rs#has_tag sha256:5093c269f32eec4da903b5b2947b3e78501ea6b953b757d4156f57a1fee4e7e3
- docs/boxes/quality/frictions/scripts/note.py#read_tags sha256:2ac93ef2fafb1a4100c18ea4e2685ecb8b1151b35d5629a5392914ab16514c54
- docs/boxes/quality/frictions/scripts/check.py#tag_findings sha256:cb40bf26c72a35a1df36b7b60feedbd9c56d051b71d95881f27401dc51d29da4
---

# Entry tags: design

**Status:** approved by the operator's instruction to resume the implementation, 2026-11-22, after box core part 2 merged into `experiments`. Written from a conversation with the operator.
**Rests on:** the frictions box (`docs/boxes/quality/frictions/readme.md`, verbs in `.codescout/scripts/frictions/`), box core part 1 and part 2 (both merged into `experiments`), and the default-box design (`docs/superpowers/specs/2026-11-22-default-box-design.md`), which leaves the built-in `tags` alone.

## Intent

The operator wants friction from the harness itself on record next to friction from codescout tools: the scripts the repository ships (`scripts/with-slot.sh`, `bundled/fmt-mine.sh`, `scripts/gate.sh`), a missing OS package, a broken Python environment. One session measured the case: `fmt-mine.sh` ended the gate with `FMT_STATE=ownership-refused`, which cost calls, and the frictions box had no way to say "this is not a tool".

**Why.** The operator wants both to repair these and to count them to choose priorities. So the mark must be filterable. Adding a new mark must be easy, and the surface must be open to the agent: an agent files a new tag by using it, with no change to a schema.

**What the operator said about delivery:** the idea must reach agents through core, once per session, and must not name the frictions box. The core text says only that tags exist, that they filter, and that a new one is created on demand. An agent that needs more calls `codescout box help` and is told then.

## Goals

- A friction can carry any number of tags. `system` is the umbrella for what is not a codescout tool. Fine tags start as `harness-script`, `os-package` and `python-env`.
- `codescout box <key> list` and `find` filter on one tag.
- A tag needs no registration. A short vocabulary in the box readme says which tags are known and what they mean. A tag outside it still files.
- `check` finds tags that have drifted apart (`env` and `environment`) and tags used once that are not in the vocabulary.
- The core sentence is repository-neutral and is published once per session.

## Non-goals

- No change to `friction_kind`. It says what went wrong; a tag says where.
- No automatic detection of a failed script. The agent files it.
- No new box, and no backfill, except that the existing `fmt-mine` friction may be tagged by hand.
- No `--tag` on the write verbs of other boxes in this work.

## Anti-goals

- A tag that blocks filing. An open surface that refuses a new word is not open.
- A vocabulary that rots. That is why `check` reads it.
- Text in `CLAUDE.md`. It has a byte budget, and the operator wants the rule in core.

## Constraints, each read in code or in a written design

- `tags` is a reserved frontmatter key. `parse_schema` refuses it as a declared field (`FieldNameReserved`; `docs/superpowers/specs/2026-11-22-default-box-design.md`, citing `src/librarian/frontmatter.rs:61`). So the field cannot be declared as `tags: list` in a readme, and the work uses the built-in one.
- The built-in `tags` already exists. `EntryMeta` carries it, `doc create` takes `tags` (tests pass `"tags": ["cluster/alpha"]`), and `doc find` filters on it (`{"tags": {"in": [...]}}`; `contains` is membership; test `compiles_tags_contains_via_json_each`).
- Today `note` writes only `tool`, `friction_kind` and `severity` into `extra` (`.codescout/scripts/frictions/note.py`, near its `doc.create` call). It writes no tags.
- The core card holds 800 bytes and uses 792 on part 2 (default-box design). A tags sentence does not fit there. The server-instructions slice reaches every agent at the start of the session.
- A guide is repository-neutral (`src/prompts/README.md`, rule 10). The frictions box is defined by this repository, not shipped (the built-in templates are `issues.md` and `worklog.md`). So the core sentence must not name it.
- A guide section is served on `tool.action(path~...)`, and `path~` reads the result. No trigger exists for "a command that calls a box verb". So a guide cannot carry this sentence, and the server instructions do.
- Four box branches are open (`box-core-part-2`, `box-timeline`, `default-box`, `box-batched-commits`). Core edits to `list`, `find` and `check` land where they work, so the builder rebases on whatever merged.

## Approaches considered

- **A. A closed `surface` enum.** Counts cleanly. A new value needs a readme commit, `note` refuses a value outside the list, and the agent cannot extend it. It fails the "open surface" goal.
- **B. The built-in `tags`, open, with a vocabulary.** Chosen by the operator. The agent adds a tag by using it. The risk is drift, which `check` reads.
- **C. Reuse `tool` with the script path.** No schema change, but it mixes the name of an MCP tool with the name of a script, and it counts only by prefix.

My call, inside B: the field is the built-in `tags`, because `tags` cannot be declared. The tag shape, if the builder enforces one, is lowercase `[a-z0-9]+(-[a-z0-9]+)*` and at most 32 characters, in `note` only. Core does not impose a shape, because existing tags (`cluster/alpha`) have another one.

## Design

**Phase 1 builds now and touches no core.**
1. `note` takes `--tag <t>`, repeatable, and a JSON `"tags": [...]`, and passes `tags` to `doc.create`. `tool` stays required, and for a system friction it names the script or the binary (`bundled/fmt-mine.sh`, `python3`).
2. The frictions readme gets a `## Known tags` section: a line per tag with its meaning. Starting set: `system`, `harness-script`, `os-package`, `python-env`.
3. `note` prints one line: `tags: system, harness-script (known)`, or `new tag: x (add it to Known tags if it should stay)`. It files the entry either way.
4. The frictions `check` reports two tags that differ only by case, `-`, `_`, `/` or a trailing `s`, and a tag used by one entry that is outside Known tags.
5. The admission bar does not change. A system friction needs the command, its exit code and the end of its output, because `note` attaches failed MCP calls and a failed script may not be one.

**Phase 2 builds after the core owners are known.**
6. Core `list` and `find` take `--tag <t>`. The card line for them grows by a few bytes, inside the 800.
7. The tag-drift finding of step 4 moves into core `check`, because it is generic.
8. One sentence in the server instructions, shipped with step 6 because it promises the flag. Draft, about 200 bytes: "Box entries can carry tags: `list` and `find` take `--tag`, and a tag is created by using it. `codescout box help` says more." The builder fits it to the slice budget.

## Left to the builder

- The exact wording and byte size of the sentence, and which slice. The server-instructions slice does not bump `ONBOARDING_VERSION`.
- Whether the drift finding in step 4 exits 1 like the other findings. The convention of `check.py` says yes.
- Test names. Python tests are `tests/test_box_frictions_*.py`.
- Before editing core, post a notice to the other sessions, and `git log` `core.rs`, `list` and `find` on the four branches.
