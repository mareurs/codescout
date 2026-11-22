---
kind: entry
status: fixed-verified
title: The ledger recipe gate reports a prose quote of the append_entry call shape as a call with no id_prefix, and no pre-commit check runs it for a docs-only commit
closed: 2026-11-22
created: 2026-11-21
entry_kind: friction
friction_kind: misleading-output
log:
- '2026-11-21 inbox created codescout:22ef6ed8-d5d2-4938-8111-544470afeb9a'
- '2026-11-22 inbox -> fixed-verified codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
session: 22ef6ed8-d5d2-4938-8111-544470afeb9a
severity: med
status_since: 2026-11-22
tool: doc
---

**Criterion met:** the error text gives no corrective hint, and a writer who never wrote a call cannot tell what to fix.

**When:** 2026-11-21, session `22ef6ed8`. Commit `ab27876b0` changed one tracker (`docs/trackers/codescout-usage-frictions.md`), nothing else.

**Pattern:** a sentence of prose in a tracker entry quoted, inside backticks, the call shape of the append_entry recipe (to say what a test parses). `every_ledger_append_entry_recipe_is_one_the_code_accepts` read the quote as a real call and reported, at the line of the sentence: `the append_entry call passes no id_prefix="…", so nothing says which ledger namespace it writes`. The test then says to apply the repair the line names. The line names none: it describes a call written wrong, and the writer wrote no call.

**Why it was late:** the seven pre-commit checks of that commit (unstaged content, another session's staged paths, stored counts, rustfmt, artifact ids, document keys, moved paths) ran (six passed, the stored-count check was skipped for lack of files). None of them runs the recipe gate. A docs-only commit starts no gate, and the test reads the working tree, so the red showed on another session's full gate, which then held its integration of box core part 1. The same red also failed my own gate run for an unrelated change.

**Cost:** for the peer, one red full gate on the shared tip and one notice sent to me. For me, one gate run read for a failure that was not my change, one reword through the ledger update path, one extra commit (`6bad41921`) and one notice.

**Fix at the source (none done):**
- run the recipe test from the pre-commit checks when a ledger or `docs/TAXONOMY.md` is staged;
- make the finding say when the cause can be a quoted shape in prose: `a quoted call shape reads as a call; name the recipe in words`;
- or have the scanner skip the shape when the text is not a call site (not decided; the scanner cannot tell a quoted shape from a call by itself).

**Workaround kept in the resume memory:** name the recipe in words, and run the `taxonomy_recipes` tests before committing a tracker or TAXONOMY edit.

## Closed

Fixed by 6c3aa4b86 (patch-id 55f56a3137a8ac88f643a4ef50d1cc5cad7a35d2), on experiments, not pushed. The no-id_prefix finding now names a quoted call shape in prose as a possible cause. A test pins the new text.
