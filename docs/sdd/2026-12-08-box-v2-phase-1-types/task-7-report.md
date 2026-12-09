# Task 7 report: prompt surfaces, spec status, whole-repository check, gate

Status: DONE_WITH_CONCERNS. Commit: `8605b71ff` on `box-v2-types` (parent `43f09a4e8`). Not pushed. No binary installed, `rb.sh` not run. The main checkout was not edited or committed.

## Changes

Prompt surfaces:
- `src/cli/boxes/new.rs`: new macro `typed_help!()`, two lines, one text: the typed built-in templates `issues|adr|laws|residuals`, their types, `type:`/`types:` in place of type keys, and the natural verbs of `bug`, `task`, `decision`, `law`. `NEW_USAGE` ends with it.
- `src/cli/boxes/core.rs`: `ROOT_HELP` holds the same macro, so `codescout box help` and `get_guide("box")` say it (350 bytes). The card (`CARD`, capped) is unchanged. New test `the_typed_help_names_every_core_type_its_verbs_and_the_typed_templates` holds the text to the type files and to the built-in templates.
- `.codescout/harness.md`: the shadowed-scripts paragraph adds natural-verb shadowing and the root exemption (item A); "Add a verb" says a verb name must not be such a natural verb; "Making a box" gets one paragraph on typed collections; the memory sentence says `add --kind memory` sets the kind up only in a collection that declares its own type keys (a typed one refuses it, ruling R7).
  - harness.md does not repeat the verb list: the test `instruction_surfaces_share_no_unlisted_passage` failed twice on a first wording that did, so harness.md points to `codescout box help`.

Spec (`docs/superpowers/specs/2026-12-08-box-v2-types-and-roles-design.md`):
- `**Status:** Phase 1 built; phases 2-5 open.` (verbatim from the brief).
- One line at the top of `## Design` lists what is not built in phase 1.
- Table: `decision` verbs `accept, adopt, drop`; `law` verbs `enforce, drop`; `bug` row names shared anchors (item C), hints and severity values; `decision` lifecycle now includes `adopted` and the initial status, and its optional fields `confidence`, `source`; `law` lifecycle drawn as the type file has it, plus `memory` and `entry_cap` 8192. `task` row matched already.
- Under the table: the four built types are at version 1, `record`/`question`/`idea` are not built, no type holds body sections.
- Core verbs: the fifteen the binary has. Natural verb text: read as `close` or `edit --status`, no added check (item B).
- "Where types live": the core-type bullet says where the files are and that a verb is data (no script ships); templates bullet names the four presets and the inheritance rule (item D); readme bullet corrected (type plus type keys is refused, it is not "legacy"; `ranking` is `rank`, `sink`).

Task 6 findings (item F):
1. `templates.rs` test of the issues preset now asserts the whole `fields` map, `required_fields` and `initial_status` against literals.
2. `tests/cli_box.rs` asserts the card line `\ntype: <name> (verbs: `.
3. `templates/adr/readme.md` teaches `adopt <entry> --text reason -` with `**Adopted as:** [[key]]` as the reason. Confirmed in a throwaway repository with the new binary and isolated HOME/state: exit 0, `note: read `adopt` as `close ... adopted``, the entry is `status: adopted` and ends with `## Closed` and `**Adopted as:** [[2026-12-09-the-store-is-sqlite]]`; `check` reports no findings.

Mutation check of the three guard tests (bug type `related` made scalar; `mitigate` removed from the help text; card label changed): 3 of 3 failed, files restored, tree clean afterwards.

## Gate (`./scripts/gate.sh`, on the committed tree `8605b71ff`, 558 s, exit 0)

| Stage | Result |
|---|---|
| Python light | 2992 passed, 7 skipped, 578 subtests passed |
| FMT | 0, `passed`; tree unchanged |
| Clippy (both feature sets) | 0 |
| Lean (`--no-default-features`) nextest | 13906 passed, 91 skipped; doctests 2 passed, 2 ignored |
| Default nextest | 14016 passed, 96 skipped; doctests 2 passed, 2 ignored |

Not covered by the gate (its own list): the three heavy Python suites, `server-stack`, the local ONNX path.

## Base binary

`git archive 1824e4cfb | tar -x` into a new empty directory under the scratchpad, `cargo build --no-default-features` there with its own `CARGO_TARGET_DIR` (and `GIT_CEILING_DIRECTORIES`, so `build.rs` does not read a git directory above the scratchpad). It built without git metadata. The export and its target were removed afterwards; both binaries remain:
- `/home/marius/.cache/cc-tmp/claude-1000/s/643679270383/scratchpad/t7/codescout-base`
- `/home/marius/.cache/cc-tmp/claude-1000/s/643679270383/scratchpad/t7/codescout-new` (`scripts/with-slot.sh cargo build --no-default-features` of `8605b71ff`)

## Comparison (both run from the worktree root, session env unset)

| What | Result |
|---|---|
| `box check --json \| jq -S .` | identical (1519 bytes each); no finding added or removed |
| `box <box>/<collection>` open card, 41 collections | identical (40 exit 0; `knowledge-log/local-onnx-embedding-session-log` exit 2 in both: ended) |
| `box <box>/<collection> check --json`, 41 collections | identical (32 exit 0, 9 exit 1 in both: findings that the base has too) |
| `box <box>` open, 9 boxes | identical |
| `box --json` | identical |
| `box` (root view, text) | ONE difference, below |

```
< templates: adr, constitution, issues, probes, runtime, scratch, sprint, worklog
---
> templates: adr, constitution, issues, laws, probes, residuals, runtime, scratch, sprint, worklog
```

Expected: `laws` and `residuals` are the new built-in presets of Task 6 (`adr` was already a repository template). The `box help` texts differ by design and are not part of this comparison. The comparison script is `.../scratchpad/t7/cmp.sh`, its outputs `.../scratchpad/t7/out/`.

## Files changed

`.codescout/harness.md`, `docs/superpowers/specs/2026-12-08-box-v2-types-and-roles-design.md`, `src/cli/boxes/core.rs`, `src/cli/boxes/new.rs`, `src/cli/boxes/templates.rs`, `src/cli/boxes/templates/adr/readme.md`, `tests/cli_box.rs`.

## Concerns

1. The brief's status line replaces "the whole document waits for the operator's approval". If that approval has not been given, the spec no longer says so.
2. In this repository `box new adr` uses `.codescout/box/templates/adr`, which names no type, so it makes an untyped collection. The help says "(built-in; ...)", which is true but easy to miss here.
3. `box help` and `get_guide("box")` grew by 350 bytes (IRON LAW 4). Reason: it is the one place an agent meets the verbs before it opens a typed collection.
4. No collection under `docs/boxes` is typed, so the comparison shows that untyped collections are unchanged; it says nothing about typed ones (the tests cover those).
5. Spec versus build: a `type:` on a `stream` or `scratch` readme is accepted and gives the type's lifecycle, not the staging lifecycle the spec describes (a deferred minor of Task 2). The spec's not-built line names "the staging rules for typed entries".
6. `harness.md` still says "a change to the template changes no collection that exists" (older than this branch), while a box inherits body sections of its template at open time. Not edited: outside this task.
7. The spec's frontmatter holds `sha256` anchors on symbols this branch touches (for example `CollectionSchema`). I did not check or re-affirm them.
