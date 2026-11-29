---
id: '2b054e22fe7b6f90'
kind: spec
status: draft
title: 'Bugs box: a provenance verb writes the fix pair of a bug entry: design'
anchors:
- docs/boxes/quality/bugs/scripts/provenance.py sha256:3ebe64b2dc848da1e51d49de368c57e65b476243ab082661330c9ae361c3aa26
- src/cli/py/codescout.py#_Git/patch_id sha256:0c9d7c4f1056aea47ab7ced66061745d2004bd9ff231851e58904e27fa7d6a48
- src/librarian/tools/doctor.rs#structured_fix_pointers sha256:46145c4e82f9d7fdea5fb659ee206b40e711b817d1f710d36d48acad0e21d6ce
- src/librarian/tools/doctor.rs#declares_fix_pair sha256:944382e0ee9230bb64419227dc6945b228144dde1de9ca518746dc7135e7b3e1
---

# Bugs box: a provenance verb writes the fix pair of a bug entry

## Intent

A bug entry that ends as `fixed` or `mitigated` needs a `## Fix provenance` section with a SHA and a
patch-id. The check exists (`closing_advisory`, `refuse_unanchored_archive`, `declares_fix_pair` in
`src/librarian/tools/doctor.rs`). Nothing writes the section. A session runs
`git show <sha> | git patch-id --stable` by hand and pastes the result. The frictions box holds this as
`2026-11-22-closing-a-bugs-box-entry-takes-a-hand-made-script-patch-id`. Since 2026-11-16 the repository
has 12 commits titled `bugs: close` (an upper bound: legacy `docs/issues/` files are included).

Box core part 2 already covers the other two hand steps of that entry: `close <entry> fixed --text …`
sets status and `## Closed`, and `edit --old/--new` changes prose.

## Goals

- `codescout box bugs provenance <entry> <sha>…` computes each patch-id and writes the section.
- The section matches what `structured_fix_pointers` reads: `- **SHA:** `<sha>` (`<branch>`)` then
  `- **patch-id:** `<id>``, one pair per SHA, in the order given.
- A second run replaces the heading and its pair bullets; it never doubles them. A commit already in the
  section keeps its bullets as a person wrote them (an abbreviated SHA, a note after the branch). A run
  that leaves out a commit the section records is refused unless it passes `--replace`; a section whose
  pair bullets follow other text is refused, because a rewrite would leave two sets of pairs.

## Non-goals

- The verb does not close the entry. `close` stays the one status change.
- The core `close` learns nothing about git or about bugs. Only one box type needs this, so a hook in a
  generic verb would be an abstraction with one user.
- No change to the check, to `templates/issues.md` or to the readme (29 bytes under its 2,000-byte budget).

## Approaches

1. **A verb of the bugs box** (chosen, approved by the operator on 2026-11-23). It sits beside
   `.codescout/scripts/bugs/import.py`. A change of the grammar touches this script and `templates/issues.md`.
2. **A flag on the core `close`.** Rejected: bug rules in a generic verb.
3. **Readme text.** Rejected: no room, and the manual step stays.

The spec `2026-11-22-bugs-box-design.md` says "This repository gets no verb of its own". The box already
has `import.py`, so this verb continues that practice; the operator accepted it knowing both facts.

## The design

A verb cannot run `git`: `tests/test_box_verbs_write_only_through_the_door.py` bans `subprocess`,
`os.system` and `os.popen` in every script under `.codescout/scripts/`. The ban does not cover the helper
module `src/cli/py/codescout.py`, which already runs processes for the verbs. So:

- **Helper, read-only:** `codescout.git.patch_id(sha)` returns the full 40-hex patch-id and the full SHA
  of `git show <sha> | git patch-id --stable`; `codescout.git.branch()` returns the current branch name.
  Each raises `CodescoutError` with a reason for an unknown SHA or a failed git call. The helper writes
  nothing. `patch_id` runs `git show` without the user's and the system's git config, with the prefixes
  pinned and no color, external diff or textconv, so the id does not depend on the machine (found in
  review: `diff.noprefix` changed the id with no error, and `color.ui=always` made every commit read as
  "no patch-id"). Both functions are tested in a temporary git repository.
- **Verb:** `.codescout/scripts/bugs/provenance.py` takes an entry key and one or more SHAs, optionally
  `--branch B`. It refuses (`NOT DONE — …`, exit 2) when the entry is not a live bug entry, when a SHA does
  not resolve, or when no SHA is given. It writes through the door only (`codescout.box.edit` or
  `codescout.doc.update`), never to a file.
- **Corpus note:** `audit_doc_refs/parser.rs` says the corpus records some patch-ids truncated to 16 hex.
  The verb writes the full 40 hex that `git patch-id --stable` prints; recent commit messages cite 40.

## Testing

- Helper: a real temporary repository with two commits; `patch_id` equals the output of `git patch-id`;
  an unknown SHA raises; the same patch on another commit gives the same id.
- Verb, with the fake helper of `tests/test_box_bugs_import.py`: first run appends the section; second
  run replaces it (one section, not two); two SHAs give two pairs in order; each refusal writes nothing;
  the written text passes the same shape test as `structured_fix_pointers` (a Python copy of its two
  prefixes, pinned by a test that reads the Rust source for them, as the template tests do).
- `tests/test_box_verbs_have_tests.py` and `…write_only_through_the_door.py` must stay green.

## Left to the builder

- How the verb finds the entry body (the core resolves `<entry>` as key, fragment or title; the verb may
  accept the exact key only).
- Where the section goes when the body has none: the end of the body is the default.
- Whether `branch()` can fail on a detached HEAD; the verb then asks for `--branch`.
