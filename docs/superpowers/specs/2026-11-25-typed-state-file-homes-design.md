---
anchors:
- src/librarian/catalog/event_text.rs#twin_home_refusal sha256:d2bac9d29730e793d59b4d77945fa7ef092ddc7adce848367e853b792f19f9cc
- src/util/librarian_guard.rs#guard_not_librarian_managed sha256:e2fdee457d31177617a7b5a28c3b3f47256312303590f7fa6632bafa066bc112
---

# Typed state after D11: refusals on shared documents, the end of params ledgers (design)

**Date:** 2026-11-25. **Parent:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`
(§ The store boundary, § Writes, § Index inputs, guard, machine state and entry ids).
**Decisions it extends:** D11 and D12 of `docs/research/2026-11-22-artifact-identity-e6-e8-remeasure.md`;
ADR `2026-11-24-the-artifact-identity-series-ends-on-the-derived-index-alone`.
**Plans it feeds:** E7b-1 and E7b-2 (this document replaces the one-line E7b of the
`artifact-identity-state` memory).

## Intent

D11 makes the derived index the only store. A fact that a write tool records only as an old
catalog row is lost when the old arms go (E7c). This design closes the last such paths before
E7c: every write of typed state either lands in a file the derived index reads, or is refused
with a one-line pointer to the place it belongs.

## What exists (measured 2026-11-25 on `experiments` at `565e38804`)

| State | File home written today | Read by the derived index |
|---|---|---|
| Event of kind `note`, `verdict`, `intent`, `reviewed`, `external_signal` on a home document | `## Events` section (`event_text::splice_event`) | `event` table |
| `status_change`, `superseded_by` | the frontmatter field (`write_field_to_file`) | `document`, `entry_doc` |
| `field_patch` | none needed (git history) | — |
| Manual link (`doc(link)`) | relation line under `## Relations` (`link_text::splice_relation`) | `edge.rel` |
| Augmentation prompt, schema, render template | sidecar in `docs/augmentations/` | `augmentation` table |
| **Event on a ledger or a collection index** | **none: the text twin is skipped with a reason, only the old row is written** | no |
| **Link whose destination has no `[[key]]` form** | **none: the line is skipped, only the old edge row is written** | no |
| **Link from a ledger or a collection index** | relation line into a shared document (no home rule) | yes, but breaks the single-writer rule |
| **Params of an `entry_collection` ledger** | **none: `augmentation::append_entry` writes the old catalog** (`append_entry_derived.rs:19-22`, `update_entry.rs:93-96`, `augment.rs:418-424`) | no |

The live arms and `codescout cutover` share each text format (`src/librarian/cutover/events.rs`,
`links.rs`, `entries.rs`), so the cutover and a live write produce the same text.

Params ledgers in codescout: 16 sidecars declare an `entry_collection:` key
(`grep -lE '^\s*entry_collection:' docs/augmentations/*.yaml`; four more only mention the word).
`claude-plugins` has one more: `docs/augmentations/docs-trackers-prompt-hamsa-audit-log.yaml:3`
(`entry_collection: audits`). The catalog audit shards
(`.codescout/audit/ripper-65e654-2026{10,11}.jsonl`) show live `append_entry` params writes in
November on two of them only: `docs/trackers/prompt-hamsa-audit-log.md` (last 2026-11-20) and
`docs/trackers/windows-platform-support.md`. The other 14 changed in November only in bulk
commits (rewrites of static sections, citation passes). The one writer of params outside this
repository is `claude-plugins` `buddy/skills/prompt-hamsa/SKILL.md:52`. (`tracker-hygiene`
already writes to a box, `codescout box hygiene add`; the `reconnaissance-patterns` template
writes a prose ledger with no `entry_collection`. Neither is in scope.)

## Goals

1. After E7b-1, `event_create` and `doc(link)` never record a fact as an old row alone.
2. After E7b-2, no write tool writes params, and no live skill tells an agent to.
3. After E7b-2, the markdown guard keeps one signal, a declared `entry_prefix`, as the parent spec says.

## Non-goals

- Removing the old arms, the gate or the old row writes that accompany a file write (E7c).
- Reads without hex ids, `context`/`status`/`doctor` on the derived index (E7e).
- Migrating the 14 dormant params ledgers of codescout and the params ledgers of other
  repositories (E8, the migration run, with `cutover export` then `trackers apply`).
- A new file format of any kind.

## Anti-goals

- A second ledger model next to the box. Params ledgers end; they are not given a file form.
- A refusal that names no next step. Every refusal says where the fact belongs, in one line.
- Breaking a skill a session uses today: the two live ledgers move before their writes refuse.

## Decisions (operator, 2026-11-25)

- **B — params ledgers end.** They are migrated into boxes (Plan L-E, `trackers apply`, after a
  `cutover export` scoped to their paths, the L-E precondition). After that, a write of params is
  refused. The fields of a params entry stay as text in the body of its box entry; they are not
  structured data any more.
- **(ii) — refuse on a shared document.** An event or a link whose document is a ledger or a
  collection index is refused, not turned into a document of its own. This amends the parent
  spec's store boundary row ("on a shared document, an entry document of its own") and its
  § Writes line for `event_create`.
- **Approach 3 — two plans.** E7b-1 is code only and depends on no migration. E7b-2 moves the
  two live ledgers and the skills, then refuses params.

## Approaches considered

1. **One plan, migration first.** All 16 ledgers migrated, then skills, then refusals. Rejected:
   20 operator approvals inside one plan, and the code half waits on data work.
2. **Refusals first, data in E8.** Rejected: `prompt-hamsa` breaks in codescout from the first
   release.
3. **Two plans (chosen).** E7b-1 lands at once; E7b-2 moves only what is used today; the 14
   dormant ledgers refuse until E8 migrates them. Cost: two review rounds instead of one.

For the shared-document case, (i) an entry document of its own (the parent spec) was rejected:
it needs a rule for which box receives the note, and it invents a place the agent did not ask
for. For params, (A) a file home (`params-entry` blocks read by the index) and (C) params as
plain text without migration were rejected: (A) keeps two ledger models, (C) gives up the box.

## Design

### E7b-1: the shared-document rule for events and links

- **One rule.** A document is *shared* when `event_text::twin_home_refusal` would give it the
  reason `"not a single-writer document: a ledger"` or `"…: a collection index"` (the E7a O1
  rule: `entry_prefix`, `kind: collection`, a declared `expects_augmentation`, or `kind: tracker`
  with at least two token headings). The rule is the existing function; links reuse it with the
  source document's text.
- **`event_create`**, derived arm and old arm: an event of a `TWIN_KINDS` kind on a shared
  document is refused before any row or file is written. Today the twin is skipped and the row
  is kept (`event_create_derived.rs` step 4, R10). The kinds without a twin are unchanged
  (`status_change` and `superseded_by` write frontmatter; `field_patch` writes nothing).
- **`doc(link)`**: refused before any write when the source document is shared, or, on the
  derived arm, when the destination has no `[[key]]` form (`target_form` gives none). Today the first writes a line
  into the shared source and the second writes the edge row only. Only the source is judged: a
  link *to* a ledger writes into its source and stays allowed (builder's call, controller).
- **Every row-only skip of the derived arm is refused too, except O2** (controller's call, from Goal 1
  and D11: after E7c a row-only fact is lost): an `also_mutates` target with no `[[key]]` form,
  frontmatter that does not parse, a document that cannot be read, a `rel` with no label
  (`link_derived.rs:191-193`).
- **The skips that stay:** on both arms, "read by code or a harness" (O2, operator ruling in
  E7a: the row is recorded, no text). On the old arm only the shared-document refusal is new; its
  other row-only skips stay until E7c removes the old arm: `target not nameable` (an
  `also_mutates` target and a link destination), `rel is not a label`, `document unreadable`,
  `source file is not in this worktree` (a source with no worktree copy cannot be judged), and
  its contained `single_writer` condition (E7a).
- **Refusal text** (agent-facing, one line, names the document by `rel_path`, no absolute path,
  and the next step):
  - ledger: `<rel_path> is a ledger shared by many writers; record this in one of its entries
    (an entry document of its box), or with codescout box <key> add`;
  - collection index: `<rel_path> is a collection index shared by many writers; record this in
    the entry it is about`;
  - link without a key form: `<dst> has no [[key]] form, so the link cannot be written as text;
    link a document the index holds`.
  The exact words are the builder's; the three parts (what, why, where instead) are not.
- **The cutover** follows the same rule (controller's call, so a live write and the cutover
  still agree): an event on a shared document is already `unrecoverable`
  (`cutover/events.rs:81`); a link from a shared source becomes `unrecoverable` too, with the
  live refusal's reason (`cutover/links.rs:19-20` writes it into any source today).
- **Docs and prompts:** the librarian guide, `docs/manual/src/concepts/artifact-cli.md` and the
  parent spec's store-boundary row and § Writes line state the refusal. Prompt-surface rules
  (`src/prompts/README.md`) apply.

### E7b-2: the two live params ledgers, the skills, the params refusal

Order (each step lands before the next):

1. **Migrate** `docs/trackers/prompt-hamsa-audit-log.md` and
   `docs/trackers/windows-platform-support.md` into boxes: `codescout cutover export` scoped to
   the two paths and their sidecars, commit, then the `migrating-trackers` skill
   (`trackers inventory`, the mapping file, `trackers apply`, `trackers check`), with the
   operator's approval per tracker as L-E requires. The box keys and kinds are chosen in the
   mapping file, with the operator.
2. **The writer is claude-plugins' work, not this plan's.** `buddy/skills/prompt-hamsa/SKILL.md:52`
   moves to a box in claude-plugins, filed as claude-plugins bugs entry
   `2026-11-25-prompt-hamsa-records-its-audits-as-augmentation-params-which` (it also migrates
   claude-plugins' own `prompt-hamsa-audit-log`). Step 1 uses the box key that entry settles.
   Step 3 does not land in a release before that entry's fix (D10).
3. **Refuse params.** Five writers: `append_entry` with `entry_collection`, `update_entry`,
   `doc(augment)` setting `params`, `params_path` or `entry_collection`, `doc(update)` with
   `patch.params`, and `doc(create)` with `augment.params` or `augment.entry_collection` are
   refused, both arms, before any write. The refusal names the document by the `id` the caller
   passed (`rel_path` for a create) and says: params ledgers
   are migrated into boxes with `codescout trackers` (the `migrating-trackers` skill); new
   records go to a box. `doc(augment)` without params (prompt, schema, render template on the
   sidecar) is unchanged.
4. **The guard** (after step 3, controller's call: earlier, a params ledger with no
   `entry_prefix` such as `windows-platform-support.md` would lose its guard while its params
   are still written). `util::librarian_guard::guard_not_librarian_managed` keeps one signal, a
   declared `entry_prefix`. The augmented signal (`CatalogAugmentationOracle`,
   `install_augmented_oracle`, `install_augmentation_guard_oracle`) and the stamped `id:` signal
   stop refusing. The oracle and its install go; `is_librarian_artifact` stays only if another
   caller needs it.

### What a builder must not change

- The text formats of `## Events`, `## Relations`, sidecars.
- `twin_home_refusal` and its O1 rule (reuse it; do not add a second shared-document test).
- The O2 skip and the contained old-arm condition of E7a (`single_writer_target`).

## Constraints

- No backward compatibility (D11). A refusal replaces a silent row-only write.
- `get_guide` guides stay repo-neutral; codescout-specific box keys go only in this repository's
  docs.
- Agent-facing text states the current situation only, no history.
- Never write the machine-wide catalog from tests.

## Left to the builder

- The exact refusal words, within the three parts above.
- Whether the refusals live in `event_text` (next to `twin_home_refusal`) or in each tool.
- The test layout, and which existing tests that pin row-only writes become refusal tests.
- How the guard's tests change when two of its three signals go.

## Open for the plan (verify in step 0, do not assume)

- Whether `trackers apply` carries a `params-entry` block into the entry body unchanged.
- Which tests and fixtures write a row-only event or link today, and how many.
