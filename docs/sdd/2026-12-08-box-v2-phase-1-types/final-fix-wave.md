# Final fix wave (Box v2 phase 1)

Source: the whole-branch review of 1824e4cfb..8605b71ff. One wave, nine items. Each item: the finding, then what to build. Test first for each; see it fail for the right reason.

## 1. IMPORTANT: UnknownType sends an agent the wrong way (`src/librarian/lifecycle/types.rs` ~110, `src/librarian/lifecycle/schema.rs` ~424)
A binary that meets a type name it does not know (a later release's type, a local type) says `type "record" is not a type, the types are: bug, decision, law, task; fix each problem named`. That reads as a typo and invites a rename to one of the four.
Build: reword the `UnknownType` refusal so it says this codescout does not know the type, lists the types it knows, and says a newer codescout may define it (so: do not rename it, update codescout). Keep it short (token economy) and keep it in the shape of the other schema refusals (remedy sentence rule of the remedy-shape test). Say `codescout --version`-style version only if one call gives it cheaply.

## 2. IMPORTANT: a natural verb refused for a missing date shows no form (`src/cli/boxes/natural.rs` `usage`, `src/cli/boxes/mod.rs` `with_reading`/`run`/`evaluate_in`)
`codescout box w/res block <entry>` prints `status "blocked" needs a revisit_by date, fix each problem named; fix each problem named`, then the read-as note. It does not show `'{"fields":{"revisit_by":"YYYY-MM-DD"}}'`. This is the first call for `block` and `enforce`.
Build: when a natural verb was rewritten and the rewritten call is refused, and the target status needs a date (`class.needs_revisit()`), append the `natural::usage` line (it already shows the JSON form). Same in `--json` (inside the existing refusal object or notes, not a new top-level shape). Test: `block`, `enforce` with an entry and no date, in text and `--json`.

## 3. Refuse `type`/`types` on a non-ledger readme (`src/librarian/lifecycle/schema.rs` `parse_schema`/`expand_types` caller)
A `type:` on a stream or scratch readme is accepted and gives the type's lifecycle; the spec says staging holds entries of any type under the staging lifecycle. No preset writes it. Refuse it now, naming the lifetime and the fact that a type belongs to a ledger. Test both lifetimes.

## 4. `help <unknown verb>` omits the type's verbs (`src/cli/boxes/core.rs` ~366; the unknown-verb refusal is `src/cli/boxes/run_verb.rs` ~192)
`box q/bugs help nope` says `core verbs: …; verbs of the box: none`, while the unknown-verb refusal lists `verbs of its type: …`. Spec goal 3: every refusal of an unknown verb lists them. Build: one shared construction of the three-part list, used by both. Test.

## 5. Untyped collection says `verbs of its type: none` (`run_verb.rs` ~192)
Every existing box now gets that noise in its unknown-verb refusal. Leave the `verbs of its type:` segment out when the collection names no type. Update the tests that pin the text.

## 6. R23 dropped a true note (`src/cli/boxes/readme.rs` `served`, `src/cli/boxes/check.rs`)
An untyped box that names `template: adr` (no repository template) used to get the `check` note `template adr not found; the readme is read as written`. After R23 it gets nothing, yet its card still says `template: adr`. Build one short note (about 80 bytes) in `check` (a note, never a finding: exit codes unchanged) when a template is not inherited because the box does not hold its type: `template adr names type decision, which this box does not hold; its sections are not inherited`. Not for the built-in `issues` exception. Test: exit code unchanged, note present, absent for a typed box.

## 7. Spec anchors (`docs/superpowers/specs/2026-12-08-box-v2-types-and-roles-design.md` frontmatter `anchors`/`sha256`)
`CollectionSchema` and `builtin` changed, so the spec reads as stale. Re-affirm them with the one command the repository provides for that (find it: `codescout box --help`, `codescout call doc help`, the `reaffirm` verb or the librarian anchor tools; read before you act). Do it inside the worktree only. If the only way writes outside the worktree, stop and report.

## 8. Spec wording (same file, `bug` row)
Say what the code does: an entry whose anchor overlaps a live bug's (same file and fragment, or a whole-file anchor) is filed beside it and named as related; it applies when the new entry's kind is bug or friction.

## 9. One-line: "fix each problem named" printed twice
Refusals such as `status "blocked" needs a revisit_by date, fix each problem named; fix each problem named` repeat the remedy. Find where it is joined and print it once. If the text is pinned by many tests that are not yours, do the smallest change that prints it once and update the pins; if it turns out to be more than a small change, leave it and report.

## Not in this wave (do not do)
Everything else in the ledger. In particular: no change to R2 (type keys beside a type stay refused), R19/R20, usage.db, several-collection box natural verbs, mixed-ledger initial status.

## Done when
`./scripts/gate.sh` exits 0 on the final commit (run it in the foreground with a large timeout, as Task 7 did; no wake notice exists for you). Also run, as before, the `box check --json` comparison against a base binary built from commit 1824e4cfb (export with `git archive` into the scratchpad, own target dir) and report every difference: the expected one is the root `templates:` line, and the `check` note of item 6 on a box that names a typed template without its type (none exists in this repository).
