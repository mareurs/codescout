---
status: open
opened: 2026-11-21
closed:
severity: medium
owner: marius
related: []
tags:
- cluster/unclassified
kind: bug
---

# BUG: a repository singleton template can never make its box: its own file holds the key

## Summary
`codescout box new <name>` for a template with `singleton: true` uses the template name as the
key of the box, and the `doc` door refuses that key when the template is a repository file
(`.codescout/templates/<name>.md`): the door's key check reads the stem of every checkout `.md`
file as a key, so the template file already has the key `<name>`. A built-in singleton is not
affected (no file), and a non-singleton template is not affected unless the key given equals the
template name.

## Class fit
No class of the roster names it: the key namespace of the document store is repository-wide and
reads files that are not documents (templates), and the plan of `box new` did not account for it.

## Symptom (Effect)
`codescout box new notes --title N` with `.codescout/templates/notes.md` (`lifetime: ledger`,
`singleton: true`) answers `NOT DONE — the new collection docs/trackers/ledgers/notes/readme.md
has the key "notes", which .codescout/templates/notes.md already has (keys are repository-wide);
give the collection another folder name`. No file is made, and the refusal is unfixable by the
caller: a singleton takes no other key.

## Reproduction
`tests/cli_box.rs`, `a_repository_singleton_template_makes_its_one_ledger` (`#[ignore]`d with the
path of this file): a real git repository, the template above, `codescout box new notes --title N`.

## Environment
Branch `feat/box-templates-20261121`, Task 4 of the plan `box-templates-and-new`.

## Root cause
`check_key` in `src/librarian/tools/create_lifecycle.rs` lists the checkout paths with git and
refuses a key that any path's stem already has. `.codescout/templates/*.md` are checkout paths.
`door_input` in `src/cli/boxes/new.rs` sets the key of a singleton to the template name, which is
the stem of the template file.

## Evidence
The refusal text above, from the real binary on a real repository (cli_box, the ignored test).

## Hypotheses tried
N/A

## Fix
Open. Options for the plan to choose between: (a) the key check skips `.codescout/templates/`;
(b) a singleton's key is `<name>` with a fixed suffix or another rule; (c) a singleton is allowed
only as a built-in. (a) changes the door and needs its own review.

## Tests added
`a_repository_singleton_template_makes_its_one_ledger` (ignored until fixed);
`a_repository_singleton_template_takes_only_its_own_name_and_no_exit_when` passes now and pins the
refusals that do not depend on the door.

## Workarounds
Make the ledger by hand with `doc(action="create", kind="collection", ...)`, with a key other than
the template name.

## Resume
Controller to choose the fix (see Fix); then remove the `#[ignore]`.

## References
`docs/superpowers/` plan `2026-11-21-box-templates-and-new`, Task 4.
