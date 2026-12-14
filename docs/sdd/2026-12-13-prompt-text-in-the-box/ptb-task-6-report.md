# Task 6 report: the box verbs and readmes know the text files

Status: DONE. Commit `051feae3c feat(box): context-composition: compose reads a fragment's text file, check names a drifted fragment's surfaces and needs no Provides`.

## Implemented
- `compose.py`: `TEXT_FILE = re.compile(r"(?:^|/)files/[^/]+/[^/]+\.md$")`. `body_of`: an anchor with no `#` fragment whose path matches prints the file's bytes (`_read`); unreadable gives `file not readable: ...` and `bad=True` (a finding, exit 1). Any other whole-file anchor still prints `read it with read_file(...)`. `text_length` counts a segment (`#@seg`) or a text file; everything else stays `inf`. Docstring updated.
- `check.py`: `provides no feature` finding removed. For each live fragment in `pg.drifted(box)`: `<key>: drifted; re-read it and the surfaces it is part of: <s1>, <s2>` (surfaces from `graph.edges(key, "out", {"part_of"})`, deduplicated, sorted). A fragment with no surface gets `<key>: drifted; re-read it` (my choice; the brief does not cover it). A drifted entry that is not live or not a fragment gives no line. Docstring updated.
- Readmes: template carries the rules (migrated fragment's text is `files/<entry-key>/<segment>.md` and the fragment anchors it; edit that file to change the text; supersede moves the file with `git mv` in the same commit; drop removes the segment and its text file; Provides is optional; verbs lines updated). The collection readme gets one short line, in its own words. The collection readme body is merged with the template body and capped at 3000 bytes, so I kept the additions compact (the box check first failed at 3659 bytes; now 2949, a note, not a finding).
- `scripts/` changes copied byte-identical to the collection (verified with `cmp` and `tests/test_context_composition_copies.py`).

## TDD
RED (`python3 -m pytest .codescout/box/templates/context-composition/scripts/tests --import-mode=importlib -q`): `7 failed, 90 passed` — the three brief tests plus my extras: the text-file length/whole-file test, gone-text-file test, drifted-with-no-surface, drifted-not-live (all failed because no text-file handling existed and `check` still emitted `provides no feature` and no drifted line). The old `test_a_fragment_with_no_provides_is_a_finding` was replaced by `test_a_fragment_without_provides_is_no_finding`. `test_check_writes_nothing` now also allows the `decisions --json` run.
GREEN: `97 passed`; after the added parametrized not-a-text-file test, `102 passed` per folder.

## Step 4 results
- `pytest <template tests> <collection tests> tests/test_context_composition_copies.py --import-mode=importlib -q`: `205 passed`.
- `pytest tests/test_context_composition_copies.py -q`: `1 passed`.
- `codescout box context-engineering/composition check`: `no findings.` (plus one note: readme body 2949 of 3000 bytes).
- Drift on the real collection: none. `decisions --json` shows 25 entries, all `fresh`, no `anchor_changed`/`anchor_gone` reason. I did not re-hash anything.

## Mutations (each restored, then template == backup)
Killed: path guard `if True`; `is_text_file=False`; `file not readable` with `bad=False`; `[^/]*` name part (needed new `files/k/.md` case); dropping the `(?:^|/)` boundary (needed new `docs/xfiles/...` case); `\.md$` -> `$` (killed by `.txt` case); `if key in drifted` -> `if False`; surfaces -> `[]`; unsorted surfaces. Two regex mutants first survived; I added the parametrized `test_a_file_anchor_that_is_not_a_text_file_prints_where_to_read_it` (`other/k/a.md`, `xfiles/k/a.md`, `files/a.md`, `files/k/sub/a.md`, `files/k/a.txt`, `files/k/.md`), after which both died.

## Self-review
- A `path#@seg` anchor and a whole-file non-text anchor behave as before (existing tests plus the parametrized one pass unchanged).
- `*/files/<key>/<name>.md` is matched on the path shape only, not against the fragment's own key or the box folder (`body_of` receives only the anchor; the brief names `<key>` generically). A repo `.md` at `<anything>/files/<dir>/<x>.md` anchored without `#` would print as text. This is the plan's stated pattern, so I kept it.
- The commit hook first refused a chained `git add && git commit` (unrecorded staging); I reset and re-added my own ten paths by name, then committed in a separate call. Nothing of any peer was involved.

## Files
Template: `.codescout/box/templates/context-composition/{readme.md,scripts/check.py,scripts/compose.py,scripts/tests/test_check.py,scripts/tests/test_compose.py}`. Collection: `docs/boxes/context-engineering/composition/{readme.md,scripts/check.py,scripts/compose.py,scripts/tests/test_check.py,scripts/tests/test_compose.py}`.
