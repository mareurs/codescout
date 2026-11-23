# tracker-conventions — what the guide is, and where the old wording went

`src/prompts/guides/tracker-conventions.md` is one small topic with no `serves:` section: it
ships whole, once, on the first tracker call. It says that a tracker is a box
(`codescout box`, `codescout box <key>`), the citation grammar (`[[key]]`, `[[key:TOKEN]]`,
cross-repo `[[repo/key]]`), and the two entry lines the server reads (`**Valid:**`,
`**Rests on:**`). Design and the numbers behind the cut:
[`docs/superpowers/specs/2026-11-23-one-tracker-model-design.md`](../superpowers/specs/2026-11-23-one-tracker-model-design.md).

## What pins the guide

- **Shape.** `tracker_conventions_is_one_small_undeclared_topic` (`src/prompts/guide_index.rs`)
  fails if the guide declares a section, passes 1,024 B, loses `codescout box`, `[[key:TOKEN]]`,
  `**Valid:**` or `**Rests on:**`, or names `entry_prefix`, `append_entry` or `high-water` again.
- **Scope: generic mechanics only.** `tracker_conventions_names_no_repo_specific_artifact_kind`
  (`src/prompts/mod.rs`) fails if the guide names `docs/issues`, `_TEMPLATE`, `kind: bug`,
  `bug file` or `Bug files`. A bug file's procedure belongs in that repo's template (codescout:
  `docs/issues/_TEMPLATE.md`), and `CLAUDE.md` § *Bug Tracking* says so.
  `no_guide_names_a_path_or_field_only_this_repo_has` covers every guide the same way
  (`src/prompts/README.md` rule 10).
- **No citation of a deleted section.** `every_section_citation_in_the_guides_resolves_to_a_heading`
  (`src/prompts/guide_index.rs`) fails when a guide cites a `§ *Heading*` its target does not
  have. Doctor remedies state their rule inline, and `doctor_remedies_cite_no_guide_section`
  (`src/librarian/tools/doctor.rs`) pins that.

## Where the removed wording is

The pre-cut guide (55,261 B; 16,545 B after the 2026-11-11 passes) held sections this guide no
longer has: entry ids, entry headings, declaring an augmentation or a ledger, archive and
compaction, querying, cross-linking and bug-file closing. Their rules now live in the box
readmes (`codescout box <key>`), in `docs/manual/src/concepts/entry-citations.md` and
`docs/manual/src/concepts/statement-validity.md`, and in the code that enforces them. The old
text is in git history, found by path (a commit hash changes when a branch is rebased):

```
git log --follow -p -- docs/conventions/tracker-conventions-derivations.md   # the derivations, section by section
git log --follow -p -- src/prompts/guides/tracker-conventions.md             # the old guide itself
```

## Size measurement that still holds

The harness threshold for a result saved to disk is not one number across tools and Claude Code
versions: 29,942 B returned inline from a direct `get_guide` call on a rebuilt server
(2026-11-11), and 56.6 KB was saved to disk
(`docs/issues/archive/2026-09-24-a-guide-in-a-result-the-harness-saves-to-disk-is-marked-delivered-unread.md`).
The guide is 975 B, far under both.
