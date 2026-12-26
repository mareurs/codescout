---
anchors:
- src/librarian/lifecycle/schema.rs#CollectionSchema sha256:7410f50dc2f469ad3a8926f9d632246906bae58a41fbe6735aa040b95a4e6d98
- src/cli/boxes/templates.rs#builtin sha256:bb1828e75d9d535100e6a6b14bbdb56ed93a7def83683c30867b05b638650f50
- src/cli/boxes/templates.rs#load sha256:259cff7df005898bb76c3d3d5514447ac01386c27cf059477adf5349b1665080
- src/cli/boxes/roles.rs#load sha256:1791a5cd870df169ecb9d37ca4e24e7df3280d78939fdfbf506f29dd2dbd1d95
- src/librarian/lifecycle/timeline/load.rs#DECISION_KIND sha256:11239a567e8f61418ad369055bfc96180bf45f89d6e4e5e32abb0c6ffe7c6f92
---

# Box v2: entry types named once, ledgers and staging collections

**Date:** 2026-12-08
**Status:** Phase 1 built; phases 2-5 open.
**Decision records:** `runtime/carbon-migration` entries `2026-12-08-box-v2-partition-entry-types-are-named-once-a-small-core-set` (option C, refined to two roles) and `2026-12-08-box-v2-evidence-what-agents-did-with-boxes-in-the-last-3` (the evidence).

## Intent

The operator: "we have no good architecture for these boxes. We have retrieval and index problems, and sometimes noise. A box should be cheap to make and easy to maintain and configure, and it is not. Bugs, the inbox the agent made by itself and the like should be special collections with natural operations, and I am not sure the partition is right."

This design changes what a box *is*, not where it is stored. Today one collection readme is three things at once: the **type** of its entries (statuses, fields, verbs, body sections, which kinds are anchored or judged), the **place** (title, lifetime, owner, commit mode, hot view, ranking, tag list) and a **copy** of the template it came from. Reuse happens by copying a readme, so making a box is costly, copies drift, and verbs cannot be guessed.

## Evidence (2026-12-05 to 2026-12-08, codescout and report-poc; full record in the evidence entry)

- **Copies drift.** The `issues` template seeds 8 codescout collections whose statuses now differ (`provenance-subsystem`: settled/descoped/killed; `tool-usage-patterns`: open/recorded). `inbox` was copied into `quality/codex`, `opencode` and `copilot-frictions` without its `note`/`admit` verbs, which live only in `quality/frictions/scripts/`. codescout renamed severity `medium` to `med` (`8b0360522`); report-poc's bugs readme still says `medium`.
- **Verbs are not guessable.** 32 `lessons` errors in report-poc: its `codescout/recon` was made from an older copy without the verb that codescout's `codescout/recon` has. Agents also tried `read`, `readme`, `bugs`; the refusal says "its verbs: none".
- **Fields are not visible.** 10 `add quality/bugs` refusals for a missing required `severity`, each fixed by a retry; `severity` and `old_string` sent as keys in report-poc.
- **Agents invent the missing structure.** 48 report-poc bugs carry an undeclared `**Lane:**`; bug bodies repeat Symptom / Reproduction / Root cause / Fix. report-poc agents use `scratch` as a to-do inbox ("File in bugs/bugs: ...", 27 adds in 3 sessions).
- **Retrieval is by words.** codescout: 77 `find`, 0 with `--kind`, `--tag`, `--status` or `--meaning`; 238 `show`->`show` pairs. report-poc: 165 `find`, `--kind` 19, `--meaning` 0.
- **Staging and final entries mix.** `box decisions` counted a decision promoted from a sprint box twice (bug fixed 2026-12-07).
- **The code already grows per-kind traits, stored per collection.** `CollectionSchema` (`src/librarian/lifecycle/schema.rs:192-249`) holds `anchored_kinds`, `judged_kinds`, `memory_kinds`, `shared_anchor_kinds` and `files` keyed by kind; `DECISION_KIND` (`timeline/load.rs:41`) is used in 6 files (`load.rs` itself and 5 importers) and is the default of `anchored()` and `judged()`.

## Goals

1. **A box is one line to make:** `codescout box new <template> <box>/<collection>`, as today, where a template is a thin preset that names its type(s) and place keys. No type keys are written or copied into the readme.
2. **A type is defined once** and named by every collection that holds it. A fix to a type reaches every collection that names it, in every repository that uses the same codescout.
3. **Natural verbs per type**, the same in every repository, listed by `codescout box <key>` and by every refusal of an unknown verb.
4. **Two collection roles, carried by the existing `lifetime` key:** a *ledger* (`lifetime: ledger`) lasts and holds entries of the types it names; a *staging* collection (`lifetime: stream` or `scratch`) holds entries that matter in the context of that box and end there, or move by `promote` to a ledger. Decisions may live in both: a decision in staging is in force in its box's context and leaves force when it is closed, promoted or its stream ends (operator, 2026-12-08).
5. **Default `find` and `list` read ledgers, not staging,** and answer in one call: compact result lines carry type, status and a one-line summary, so an agent does not open entries one by one to choose.
6. **The present boxes keep working during the move:** no entry key, `[[key]]` citation or path changes.

## Non-goals

- The companion hooks' automatic calls (the other half of the noise). Filed as `claude-plugins` bug `2026-12-08-codescout-companion-hooks-call-codescout-on-every-stop-and` (`claude-plugins:4815a640`), for another session.
- Delivery of anchored entries at a native `Read`/`Edit`: `docs/superpowers/specs/2026-12-08-native-tools-deliver-the-box-design.md`. This design changes which entries are anchored (a type trait), not how they are delivered.
- Leaf and composite boxes, `freeze`, relational projections in `derived.db`, a `cs-box` crate (blueprint §5.2 pillars 2 and 3; `runtime/residuals` entry `2026-12-07-box-v2-is-deferred-...`). `box mv` exists; the root view already shows a one-collection box by its collection.
- A recycling system: when a staging box ends, its entries may be distilled or recycled (several notes condensed into one lesson, a temporary decision kept as the rule it taught), not only closed or promoted one by one (operator, 2026-12-08). Recorded as a `knowledge/horizon` idea; this design keeps `promote` and `end` as they are and must not block it.
- Any break of the box read contract (`box decisions --json`, `box timeline --json`, `schema_version` 1) that the external consumer reads. New keys may be added; none is renamed or removed.

## Anti-goals (a failure even if it works)

- A second way to make or describe a box. `box new <template>` stays the one way to make one (no `--type` flag). Readme-only collections keep working until migrated, but no new surface describes a type in two places.
- A type system an agent must learn before it can file. Filing stays `box <key> add --title T --text body -`; the type supplies the rest and names what is missing in one refusal.
- A migration that rewrites entry keys or loses an entry's history.

## Approaches

**Who defines types** (operator chose C):
- A. Core types only, shipped in the binary. Rejected: every local need waits for a codescout release.
- B. Types per repository only. Rejected: verbs differ by repository, the cause of the `lessons` errors.
- **C. A small core set in the binary, plus local types in the repository.** A local type either extends a core type (adds fields, body sections, verbs; never changes the lifecycle) or stands alone (a lifecycle no core type fits, e.g. `prompt-hamsa`: held/partial/failed/unobserved). Cost: two levels of definition (IRON LAW 1), held down by the extension rule.

**Collection roles** (operator approved; refined after the builder check): the lifecycle belongs to the **type of the entry**, not to the collection. A ledger names one or more types (`types: [task, record, decision]`); one type per ledger is the common case, not a rule, because lasting ledgers are mixed today (`runtime/residuals`: 100 residual, 17 finding, 7 measurement, 4 decision; `knowledge/provenance-subsystem`, `knowledge/horizon` and the root `runtime/runtime` likewise) and 23 of the 48 decisions in force sit outside `knowledge/adr`. Rejected: one type per ledger, which would split mixed collections (new keys, re-pointed citations) or keep them legacy for good (two models). The role is the existing `lifetime` key, not a new `role` key: `roles.toml` (`src/cli/boxes/roles.rs`) already uses "role" for a skill's address alias.

**How to get there** (designer's call): strangler fig, not a rewrite. A type resolves into the existing `CollectionSchema` at load, so step 1 changes no consumer; consumers then move from the `DECISION_KIND` literal to type traits one module at a time.

## Design

This section is the target. Not built in phase 1: local types and `extends`, type body sections, type-added checks, value aliases, skill-installed types, the area vocabulary, the staging rules for typed entries, `promote` without `--to`, the `box check` report of a legacy readme, `migrate --types`, the `type` key of the read contract, and the consumer and retrieval changes of phases 2 and 4.

### Concepts

- **Type:** a named definition: entry kinds it accepts (aliases, e.g. `law` and `gotcha`), statuses with their classes and the initial status, fields (with `required`), body sections (with `required`), traits (`anchored`, `judged`, `memory`, `shared_anchor`, `entry_cap`, `files` contract) and verbs.
- **Ledger** (`lifetime: ledger`): names the types it holds (`type: bug` or `types: [...]`); each entry follows the lifecycle of its own type. Its readme holds place keys only.
- **Staging** (`lifetime: stream` or `scratch`): holds entries of any type known to the repository under today's staging lifecycle (`open` -> `done` | `promoted` | `dropped`, as `sprint` and `worklog` declare it). An open decision there is in force in that box's context; it leaves force when closed, promoted, or when `end` closes the stream (which already refuses an entry that is not closed). `inbox` (frictions' intake) is a staging collection.
- **Area:** a repository-wide tag vocabulary (`retrieval`, `readiness`, ...), declared once, which a collection may narrow.

### Core types (candidates, derived from the lifecycles of 41 codescout and 26 report-poc collections)

| Type | Kinds | Lifecycle (open -> terminal) | Natural verbs | Traits and sections |
|---|---|---|---|---|
| `bug` | bug, friction | open, taken, investigating, landed, zombie -> fixed, mitigated, wontfix, superseded | take, fix, mitigate, wontfix | `severity` (high, med, low) required; fields `claimed_by`, `last_observed`, `no_fix_commit`, `unverified`, `related`; hints on `landed` and `zombie`; sections Symptom, Reproduction, Root cause, Fix; may anchor; a bug or friction whose anchor overlaps a live entry's (same file and fragment, or a whole-file anchor) is filed beside it and named as related |
| `task` | task, residual, todo | open, taken, blocked -> done, dropped, superseded | take, block, done, drop | — |
| `decision` | decision | proposed, accepted (initial) -> adopted, superseded, dropped | accept, adopt, drop | anchored, judged; optional fields `confidence` (high, med, low), `source`; sections Context, Alternatives, Consequences, Scope, Revisit when |
| `law` | law, gotcha | new, in-force -> superseded, dropped | enforce, drop | anchored, judged, memory; `entry_cap` 8192; sections Rule, Applies when, Because |
| `record` | measurement, finding, fact, lesson, probe | open -> recorded, retired, superseded, retracted | record, retire, retract | sections Claim, Evidence, Caveats |
| `question` | question | open, asked -> answered, withdrawn | ask, answer, withdraw | answer quoted verbatim |
| `idea` | idea | open, exploring, parked -> adopted, dropped, superseded | explore, park, adopt | — |

Phase 1 builds `bug`, `task`, `decision` and `law`, each at version 1; `record`, `question` and `idea` are not built. No type holds body sections yet: those in the table are the target, and a preset's readme body states its own entry template.

The table is a minimum that covers every status and field the code reads today (`read.rs`, `ranking.rs`, `hot_view.rs`, `doctor.rs`, `templates.rs`); phase 1 fits the types to today's ledgers, and a rename or a removed code path happens only where the operator approves it in the `migrate --types` plan.

Core verbs that every type keeps: `add`, `show`, `list`, `find`, `edit`, `now`, `close`, `promote`, `supersede`, `reaffirm`, `end`, `check`, `help`, `timeline`, `decisions`. A natural verb is a named transition, read as `close <entry> <status>` when the status is terminal and as `edit <entry> --status <status>` otherwise (`fix` = `close` to `fixed`). It makes the checks that call makes and no other: checks that a type adds (e.g. a fix pair) are not in phase 1. `close <entry> <status>` keeps working for every status.

### Where types live

- **Core types:** in the binary, one file per type, `src/librarian/lifecycle/types/<name>.md` (version, verbs, type keys). A verb is data of the type (verb to status) that the binary reads as `close` or `edit`; no script ships with a type or is copied into a collection.
- **Templates** stay the one way to make a box and become thin presets: a template names its type(s) and place keys and holds no type keys. A skill ships a type together with its template (recon: a type that owns the `lessons` verb). `box new` installs a skill's type once per repository into `.codescout/box/types/<name>/`, with its `version`, and the collection names it; a later `box new` of a newer version updates that one copy, never a collection. The `claude-plugins` skills (`recon-box`, `pika-box`, `hygiene-box`) change in step with the phase that changes templates. Built in phase 1: the presets `issues`, `adr`, `laws` and `residuals`. A box inherits the body sections of a template that names a type only when the box holds that type (each one, when the template names several); the built-in `issues` is the exception, inherited by every box that names it.
- **Type versions and aliases:** a type carries a `version` and may declare aliases for old values and statuses (`medium` -> `med`). `check` reports entries that hold an alias; `migrate --types` rewrites them only on request. A repository on an older codescout keeps reading its entries.
- **Local types:** `.codescout/box/types/<name>/type.md` (frontmatter as a readme's type keys today, plus `extends: <core type>` when it extends) with an optional `scripts/` and `tests/` folder, the bundle shape that `templates::read_bundle` reads today. A local type with the name of a core type is refused; it extends under its own name (report-poc: `report-bug`, `extends: bug`, adds field `lane`, section `Lane`).
- **Collection readme:** `type: bug` or `types: [...]`, plus place keys (`lifetime` among them): `title`, `lifetime`, `owner`, `commit`, `hot_cap`, `stale_after`, `rank`, `sink`, `entry_tags` (narrowing the area vocabulary). A readme that names a type and also declares type keys (`statuses`, `fields`, ...) is refused. One that names no type and declares them is a legacy collection and keeps today's behaviour; `box check` reports it with the `migrate` command that converts it.
- **Area vocabulary:** one repository-wide declaration (working place `.codescout/box/areas`; the builder may pick the file), which `add` and `edit --tag` enforce when it exists.

### Staging and promotion

- `promote` stays the one routing verb (agents already use it, IRON LAW 1), and the source keeps ending `promoted` (no new status). From staging it may omit `--to`: the target is the one ledger of the repository that names the entry's type. With none or several, it refuses and names the candidates in one line (designer's call).
- `decisions` and `timeline` read decisions in every collection, ledger or staging, by the `judged` trait of their type, and name the box of each (so a staging decision reads as local to its box). The 23 decisions in force outside `knowledge/adr` stay in the read contract. The double count of a promoted decision was already fixed by the status class (`promoted` is terminal); this design does not depend on roles for it.
- Staging collections today: `scratch`, sprint streams (`carbon-migration`), worklog session logs, `hygiene`, recon streams, report-poc's frozen finding logs. `quality/frictions` keeps its ledger and gets a staging inbox in front of it: `note` files into the inbox; `admit` becomes `promote` into the ledger. Collections whose `lifetime` does not match their use (`runtime/residuals` is a `stream` that lasts) are reclassified by `migrate --types`.

### Retrieval

- `find` and `list` with no key read every ledger; staging collections are read only with `--all` or their own key.
- A result line carries key, type, kind, status, area and a one-line summary (title cut to a budget), ranked by text match, then type weight (in-force decisions and laws, open bugs first), then recency. The builder decides whether meaning search joins the default ranking or stays the `--meaning` flag; measured fact: agents passed `--meaning` 0 times in 3 days in both repositories.
- An unknown verb is refused with the verbs of the collection's type and the core verbs; a missing required field or section is named, with its allowed values, in the one refusal.

### Code shape

- A new `TypeDef` (type keys of today's `CollectionSchema`) and a resolver: readme `type:` -> core or local `TypeDef` -> `extends` merge -> the fields of `CollectionSchema` that consumers read today. Step 1 changes no consumer.
- Then each user of `DECISION_KIND` (`cli/boxes/timeline.rs`, `cli/boxes/root.rs`, `librarian/lifecycle/timeline/mod.rs`, `librarian/lifecycle/timeline/load.rs` `DocSet::is_decision`, `memory/intent/decisions.rs`, `librarian/tools/lifecycle_anchors.rs`) and of the `decision` default in `CollectionSchema::anchored()`/`judged()` asks the type for its trait (`judged`, `anchored`) instead of comparing a kind to the literal.
- The read contract gains a `type` key on its entry objects (additive, `schema_version` stays 1), and the pinned-key test (`the_read_json_of_decisions_and_timeline_carries_its_schema_version_and_pinned_keys`) is updated in the same change.

## Migration

- `codescout box migrate --types` (an option of the existing `migrate` verb, not a new verb) reads each legacy readme, proposes a core type, a local extension, a standalone local type, and the collection's `lifetime` (ledger or staging), and prints a plan: per collection the type, the status renames (e.g. frictions `fixing` -> `taken`, `fixed-verified` -> `fixed`, `not-a-friction` -> `wontfix`) and the entry count each rename touches. `--apply` writes the readmes, renames statuses in entry frontmatter with a `log:` line per entry, and keeps every key and path. `--dry-run` is the default.
- Order: codescout first (it has the tests), then report-poc. A collection whose plan the operator rejects stays legacy.
- Status renames change entry files (140 frictions in codescout alone). The builder measures the count per repository before `--apply`.

## Phases

1. `TypeDef`, the resolver, core types `bug`, `task`, `decision`, `law`; templates as presets that name a type; refusals that list type verbs and required fields. No migration yet.
2. Consumers move from `DECISION_KIND` to type traits; `law` becomes judged by its type (closes the `box-judging` stop of 2026-11-26).
3. `migrate --types`, codescout's collections; local types for the lifecycles no core type fits.
4. Retrieval: ledger-default `find`/`list`, result lines, ranking.
5. report-poc migration and its local `report-bug`.

## Change scenarios absorbed

- A severity value is renamed: one type changes; no readme is edited.
- `law` starts to be judged: one trait changes; no module compares a literal.
- A new repository wants a bugs box: `box new issues bugs/bugs`, with `fix` and `take` working at once.
- A skill improves its box (recon adds a verb): one type copy per repository updates; no collection is edited.

## Revisit when

- An extension needs to change a core lifecycle (the extension rule is wrong).
- The core set passes about 8 types, or a core type is used by fewer than 2 repositories.
- Agents keep opening entries one by one after phase 4 (the result line does not carry enough).

**Confidence:** medium-high for the partition and the strangler order; medium for the exact core lifecycles and verb names, which the migration plan of phase 3 will test against every collection.

## Left to the builder

- The file format and place of `type.md` and the area vocabulary, within the constraints above.
- Rust or shipped script for each natural verb.
- The text budget of a result line and the ranking weights.
- Whether a core type's body sections are checked at `add` or only reported by `check`.
- The status-rename table per legacy collection, shown to the operator in the `migrate --types` plan before `--apply`.

## Calls made after the builder check (designer's calls; check them)

- No new `role` key: staging is `lifetime: stream|scratch`, because `roles.toml` already owns the word.
- `promoted` stays the staging end status; no `routed`.
- `promote` with no `--to` refuses with the candidates when several ledgers name the type.
- The core table covers today's statuses and fields; types carry a `version` and value aliases.
- Skills ship a type installed once per repository; templates become presets.

Operator's answers (2026-12-08): a ledger may hold several types, the lifecycle belongs to the entry's type; decisions may live in staging and in ledgers, and a staging decision is temporary in its box's context; templates stay the one way to make a box.
