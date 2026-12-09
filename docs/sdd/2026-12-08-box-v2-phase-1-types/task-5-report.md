# Task 5 report: the card and the refusals name the type and its verbs

Status: DONE_WITH_CONCERNS. Commit `0a8cb4c6d` on `box-v2-types` (on top of `6df752b41`).

## What was done

### The brief
- Card: `type: <name> (verbs: …)` / `types: a, b (verbs: …)` after `kinds:`, only for a typed readme (`open.rs`).
- Card JSON: top-level `types` (array) and `type_verbs` (verb -> status), only for a typed readme.
- Shadowing: a collection script named like a natural verb of the types is listed under `shadowed scripts, never run`, is not under `own verbs`, and cannot run (`names.rs`: `verbs`, `shadowed`, `script`). The root box and its ledger are exempt: their scripts are the root scripts, which `codescout box <name>` still runs.
- Unknown verb: the refusal text of the brief (`run_verb.rs`). The two existing assertions of the old text are updated (`run_verb.rs` unit test, `cli_box.rs::a_refusal_of_a_verb_or_a_template_points_at_the_old_folder`).
- `add` without `severity`: the existing refusal, pinned by `add_without_the_severity_a_bug_requires_names_it_and_its_values`.

### The six items
1. Mixed ledger: `severity* for bug|friction (high|med|low)`. A field every kind requires stays `severity*`. JSON keeps `schema.required_fields` (the union) and adds `schema.required_only_for` `{field: [kinds]}`, only when not empty.
2. `close` / `edit --status` hints in `memory/intent/boxes.rs` are cut to `kind_statuses` of the entry's kind (all statuses when no entry is found or no type holds the kind).
3. Both `StatusNotOfKind` texts read `use one of its statuses: …`; the exception in the remedy-shape test is gone. The tracker-migration message in `tracker_migration/plan.rs` is its own text with its own remedy (`Set overrides…`) and is unchanged.
4. `natural::apply` now returns the line beside the call; `run` and `evaluate_in` add it with `read::with_notes`. It is on every outcome of the rewritten call (success, refusal, `fix <e> --help`), as the `ran in` note is. `with_notes` now appends to an existing `notes` array; before, a second note replaced the first in `--json`.
5. New `collection::readme_schema` reads the readme alone; `names::natural_verbs` uses it, so no entry file is opened.
6. A natural verb with no entry first is refused with its usage; `--help` and `help <verb>` answer the usage (`core::help_text`). A verb whose status needs a date shows the JSON form of `revisit_by`.

### Two changes beyond the list
- `box check` said a shadowed `fix.py` has "the name of a core verb". It now says "a verb of the box's type" (found by the real run; test added).
- A box of several collections answered `fix` with "no collection of box … has the verb". It now says to name the collection whose type has it (`on_box.rs`). Natural verbs still do not run at such a box key (deferred from Task 4).

## TDD evidence
- Tests were written first. The first run failed to compile (`apply`/`moved` return types).
- Because a compile error shows no behaviour, each behaviour was then disabled in turn and the named test seen to fail (12 of 12 caught, source restored after each):

| mutation | failing test(s) |
|---|---|
| no type line | `the_card_of_a_typed_collection_names_its_type_and_verbs`, `the_card_of_two_types_…` |
| no JSON type keys | `the_json_card_of_a_typed_collection_carries_types_and_type_verbs` |
| no per-kind required mark | `a_field_only_some_kinds_require_is_marked_with_those_kinds` |
| natural verbs shadow nothing | `a_script_with_a_natural_verb_name_is_listed_as_shadowed`, `a_natural_verb_with_no_entry_is_refused_with_its_usage` |
| hints not cut by kind | `the_hints_of_close_and_edit_list_the_statuses_of_the_entrys_kind` |
| `run` drops the note | `a_natural_verb_says_what_it_was_read_as` |
| strict loader in `natural` | `an_unreadable_entry_file_does_not_take_the_verbs_away` |
| no usage refusal | `a_natural_verb_with_no_entry_…`, `the_usage_of_a_verb_that_needs_a_date_…` |
| no help of a natural verb | `a_natural_verb_without_its_entry_answers_with_its_usage` |
| box key not naming the collection | `a_box_of_several_collections_names_the_collection_…` |
| notes replaced | `notes_of_one_call_add_up_in_json` |
| core verbs not listed | `a_missing_verb_is_not_done_…`, `an_unknown_verb_is_refused_with_type_and_core_verbs` |

The `check` wording test came with its fix; the wrong text was observed in the real run first.

Final bytes: `cargo nextest run -p codescout --no-default-features -E "test(cli::boxes) | test(librarian) | test(memory) | binary(cli_box)"` 6083 passed, 0 failed; `cargo clippy --workspace --all-targets --no-default-features -- -D warnings` clean; `cargo fmt --check` clean. `fmt-mine.sh` refused three of my files as UNKNOWN ownership (written through scripts), so the narrow `rustfmt` it printed was run. The full gate, `local-embed` clippy and the Python tests were not run.

## Files changed
`src/cli/boxes/{check,core,mod,names,natural,on_box,open,read,run_verb}.rs`, `src/librarian/lifecycle/{collection,entry,write}.rs`, `src/librarian/lifecycle/write/tests.rs`, `src/memory/intent/boxes.rs`, `tests/cli_box.rs`. More than the brief's two files, because of items 1-6.

## Concerns
1. The brief's shorthand `shadowed scripts, never run: fix` was read as "listed as today", and today the list holds paths: `docs/boxes/quality/bugs/scripts/fix.py`.
2. The brief does not say where the JSON keys go; they are top-level (beside `verbs`, `shadowed`), not under `schema`.
3. A box-level script (`docs/boxes/<box>/scripts/fix.py`) of a one-collection box: `box <box> fix <entry>` is rewritten to `close` (Task 4 behaviour), while `box <box> fix` with no entry runs the box script. Which one wins needs a ruling.
4. `edit <e> --status <terminal status of another type>` still says "is terminal; use close …", and that close is then refused (two turns). The hint lists no statuses, so item 2 did not cover it.
5. `fix` on a task is refused with every status of the kind, non-terminal ones included (the `StatusNotOfKind` list).
6. `add` without a body in a typed collection is refused for the body first, then for `severity` (two turns). The severity refusal also ends "fix each problem named; fix each problem named" (existing text).
7. `.codescout/harness.md` (the shadowed-scripts paragraph) and the guides do not mention natural-verb shadowing yet; left for Task 7.
8. On the first box call of a session, a refused natural verb prints the reason, the core card, then the note.
9. `help <unknown verb>` still lists only core and script verbs, not the type's verbs.

## What an agent sees (real run, throwaway repository)
The binary was built from the committed sources. Log lines on stderr are removed and the body file path is shortened to `<body>`. `quality/bugs` is `type: bug` with `scripts/fix.py`; `plan/decisions` is `types: [task, decision]`; `work/mixed` is `types: [bug, task]`; `old/ledger` is a legacy readme.

```text
$ codescout box quality/bugs
core: add check close decisions edit end find help list now promote reaffirm show supersede timeline (codescout box help)
quality/bugs (ledger): Bugs
in box quality (key quality-bugs)
kinds: bug, friction
type: bug (verbs: fix, mitigate, take, wontfix)
fields: claimed_by, last_observed, no_fix_commit, related[], severity* (high|med|low), unverified
statuses: fixed (terminal), investigating (open), landed (open), mitigated (terminal), open (open), superseded (terminal), taken (open), wontfix (terminal), zombie (open); a new entry starts as open
write: anchors on bug, friction
own verbs: none
shadowed scripts, never run: docs/boxes/quality/bugs/scripts/fix.py

hot view: bugs (docs/boxes/quality/bugs): 0 of 0 hot, 0 live. Scope: this collection, and the entries it cites in other folders for suspect flags; revisit and stale flags; no doctor check ran.
[exit 0]

$ codescout box plan/decisions
core: add check close decisions edit end find help list now promote reaffirm show supersede timeline (codescout box help)
plan/decisions (ledger): Decide
in box plan (key plan-decisions)
kinds: task, residual, todo, decision
types: task, decision (verbs: accept, adopt, block, done, drop, take)
fields: confidence (high|med|low), source
statuses: accepted (open), adopted (terminal), blocked (blocked), done (terminal), dropped (terminal), open (open), proposed (deferred), superseded (terminal), taken (open); a new entry starts as open
write: anchors on decision
own verbs: none

hot view: decisions (docs/boxes/plan/decisions): 0 of 0 hot, 0 live. Scope: this collection, and the entries it cites in other folders for suspect flags; revisit and stale flags; no doctor check ran.
[exit 0]

$ codescout box work/mixed
core: add check close decisions edit end find help list now promote reaffirm show supersede timeline (codescout box help)
work/mixed (ledger): Mixed
in box work (key work-mixed)
kinds: bug, friction, task, residual, todo
types: bug, task (verbs: block, done, drop, fix, mitigate, take, wontfix)
fields: claimed_by, last_observed, no_fix_commit, related[], severity* for bug|friction (high|med|low), unverified
statuses: blocked (blocked), done (terminal), dropped (terminal), fixed (terminal), investigating (open), landed (open), mitigated (terminal), open (open), superseded (terminal), taken (open), wontfix (terminal), zombie (open); a new entry starts as open
write: anchors on bug, friction
own verbs: none

hot view: mixed (docs/boxes/work/mixed): 0 of 0 hot, 0 live. Scope: this collection, and the entries it cites in other folders for suspect flags; revisit and stale flags; no doctor check ran.
[exit 0]

$ codescout box old/ledger
core: add check close decisions edit end find help list now promote reaffirm show supersede timeline (codescout box help)
old/ledger (ledger): Old
in box old (key old-ledger)
kinds: bug
statuses: fixed (terminal), open (open); a new entry starts as open
own verbs: none

hot view: ledger (docs/boxes/old/ledger): 0 of 0 hot, 0 live. Scope: this collection, and the entries it cites in other folders for suspect flags; revisit and stale flags; no doctor check ran.
[exit 0]

$ codescout box quality/bugs add --title Leak --text body <body>
NOT DONE — the entry cannot be created: the result is not a valid entry: field "severity" is required by the collection readme and the entry has none (one of "high", "med", "low"), fix each problem named; fix each problem named
[exit 2]

$ codescout box quality/bugs add --title Leak --severity low --text body <body>
not committed: the box's readme does not say commit: new-entries
  docs/boxes/quality/bugs/2026-12-09-leak.md
2026-12-09-leak
[exit 0]

$ codescout box quality/bugs add --title Hang --severity low --text body <body>
not committed: the box's readme does not say commit: new-entries
  docs/boxes/quality/bugs/2026-12-09-hang.md
2026-12-09-hang
[exit 0]

$ codescout box work/mixed add --kind task --title Chore --text body <body>
not committed: the box's readme does not say commit: new-entries
  docs/boxes/work/mixed/2026-12-09-chore.md
2026-12-09-chore
[exit 0]

$ codescout box quality/bugs take 2026-12-09-leak
2026-12-09-leak; status taken
git add -- docs/boxes/quality/bugs/2026-12-09-leak.md && git commit -m 'docs(trackers): quality/bugs: edit 2026-12-09-leak' -- docs/boxes/quality/bugs/2026-12-09-leak.md
note: read `take` as `edit 2026-12-09-leak --status taken`
[exit 0]

$ codescout box quality/bugs fix 2026-12-09-leak
2026-12-09-leak
git add -- docs/boxes/quality/bugs/2026-12-09-leak.md && git commit -m 'docs(trackers): quality/bugs: close 2026-12-09-leak' -- docs/boxes/quality/bugs/2026-12-09-leak.md
note: read `fix` as `close 2026-12-09-leak fixed`
[exit 0]

$ codescout box quality/bugs fix 2026-12-09-hang --json
{"done":true,"box":"quality/bugs","key":"2026-12-09-hang","path":"docs/boxes/quality/bugs/2026-12-09-hang.md","commit":"git add -- docs/boxes/quality/bugs/2026-12-09-hang.md && git commit -m 'docs(trackers): quality/bugs: close 2026-12-09-hang' -- docs/boxes/quality/bugs/2026-12-09-hang.md","notes":["read `fix` as `close 2026-12-09-hang fixed`"]}
[exit 0]

$ codescout box quality/bugs lessons
NOT DONE — box quality/bugs has no verb "lessons"; its verbs: none; verbs of its type: fix, mitigate, take, wontfix; core verbs: add, check, close, decisions, edit, end, find, help, list, now, promote, reaffirm, show, supersede, timeline
[exit 2]

$ codescout box old/ledger lessons
NOT DONE — box old/ledger has no verb "lessons"; its verbs: none; verbs of its type: none; core verbs: add, check, close, decisions, edit, end, find, help, list, now, promote, reaffirm, show, supersede, timeline
[exit 2]

$ codescout box quality/bugs fix
NOT DONE — `fix` takes the entry first: codescout box quality/bugs fix <entry> … (read as `close <entry> fixed`)
[exit 2]

$ codescout box quality/bugs take --tag x 2026-12-09-leak
NOT DONE — `take` takes the entry first: codescout box quality/bugs take <entry> … (read as `edit <entry> --status taken`)
[exit 2]

$ codescout box quality/bugs wontfix --help
codescout box quality/bugs wontfix <entry> … (read as `close <entry> wontfix`)
[exit 0]

$ codescout box work/mixed block
NOT DONE — `block` takes the entry first: codescout box work/mixed block <entry> '{"fields":{"revisit_by":"YYYY-MM-DD"}}' (read as `edit <entry> --status blocked`)
[exit 2]

$ codescout box work/mixed help done
codescout box work/mixed done <entry> … (read as `close <entry> done`)
[exit 0]

$ codescout box work/mixed close 2026-12-09-chore open
NOT DONE — `open` is a `open` status of box `work/mixed`, not a terminal one
close with a terminal status: done, dropped, superseded
[exit 2]

$ codescout box work/mixed edit 2026-12-09-chore --status bogus
NOT DONE — `bogus` is not a status that box `work/mixed` declares
the statuses `edit` can set: blocked, open, taken
[exit 2]

$ codescout box work/mixed fix 2026-12-09-chore
NOT DONE — the entry cannot be updated: status "fixed" is not a status of kind "task", use one of its statuses: blocked, done, dropped, open, superseded, taken; fix each problem named
note: read `fix` as `close 2026-12-09-chore fixed`
[exit 2]

$ codescout box work/mixed take 2026-12-09-chore --json
{"done":true,"box":"work/mixed","key":"2026-12-09-chore","path":"docs/boxes/work/mixed/2026-12-09-chore.md","commit":"git add -- docs/boxes/work/mixed/2026-12-09-chore.md && git commit -m 'docs(trackers): work/mixed: edit 2026-12-09-chore' -- docs/boxes/work/mixed/2026-12-09-chore.md","status":"taken","notes":["read `take` as `edit 2026-12-09-chore --status taken`"]}
[exit 0]

$ codescout box quality/bugs check
check: quality/bugs (docs/boxes/quality/bugs). Scope: this collection folder and the names of the box's scripts; for its decisions, the documents they cite in other folders.
shadowed scripts (1):
- docs/boxes/quality/bugs/scripts/fix.py: a script with the name of a verb of the box's type is never run; give it another name
[exit 1]
```

## Follow-up: ruling on concern 3 (box-level script vs natural verb)

Commit `bbf084acd`. In a box with exactly one collection, which is typed, `docs/boxes/<box>/scripts/<verb>.py` named like a natural verb is shadowed: listed under `shadowed box scripts, never run`, never run, reported by `check` ("a box script with the name of a verb of the box's type is never run"), and `box <box> <verb>` without an entry answers the usage. Boxes of several collections and legacy boxes are unchanged. The rule is in one place, `names::box_verbs` / `box_shadowed` (`box_shadowing_verbs`), which dispatch, help, card and check already read. Concern 3 above is closed.

Test first: `a_box_script_is_shadowed_by_the_verbs_of_the_one_typed_collection_of_its_box` (names.rs) and `a_box_script_named_like_a_verb_of_the_one_typed_collection_never_runs` (cli_box.rs) both failed before the change (the script ran, `RAN box fix`, exit 0). After: 6085 passed in the same nextest set; clippy and fmt clean.

Reading of "the root box stays exempt": `docs/boxes/scripts/` and the root ledger's own scripts are exempt. The box-level folder `docs/boxes/runtime/scripts/` is an ordinary box folder, so the rule applies to it. One corner remains inside the exemption: with a typed `runtime/runtime` and a root script `docs/boxes/scripts/fix.py`, `box runtime fix` runs the root script while `box runtime fix <entry>` closes.

```text
$ codescout box quality fix
NOT DONE — `fix` takes the entry first: codescout box quality/bugs fix <entry> … (read as `close <entry> fixed`)
[exit 2]

$ codescout box quality fix --help
codescout box quality/bugs fix <entry> … (read as `close <entry> fixed`)
[exit 0]

$ codescout box quality
core: add check close decisions edit end find help list now promote reaffirm show supersede timeline (codescout box help)
quality/bugs (ledger): Bugs
in box quality (key quality-bugs)
kinds: bug, friction
type: bug (verbs: fix, mitigate, take, wontfix)
fields: claimed_by, last_observed, no_fix_commit, related[], severity* (high|med|low), unverified
statuses: fixed (terminal), investigating (open), landed (open), mitigated (terminal), open (open), superseded (terminal), taken (open), wontfix (terminal), zombie (open); a new entry starts as open
write: anchors on bug, friction
own verbs: none
shadowed scripts, never run: docs/boxes/quality/bugs/scripts/fix.py
shadowed box scripts, never run: docs/boxes/quality/scripts/fix.py

hot view: bugs (docs/boxes/quality/bugs): 0 of 0 hot, 0 live. Scope: this collection, and the entries it cites in other folders for suspect flags; revisit and stale flags; no doctor check ran.
[exit 0]

$ codescout box quality check
check: quality/bugs (docs/boxes/quality/bugs). Scope: this collection folder and the names of the box's scripts; for its decisions, the documents they cite in other folders.
shadowed scripts (1):
- docs/boxes/quality/bugs/scripts/fix.py: a script with the name of a verb of the box's type is never run; give it another name
shadowed box scripts (1):
- docs/boxes/quality/scripts/fix.py: a box script with the name of a verb of the box's type is never run; give it another name
[exit 1]
```

## Fix round 1: the root-ledger exemption had no test

Commit `e527c75be`, test only. `cli::boxes::names::tests::a_typed_root_ledger_shadows_no_root_script`: a `type: bug` `runtime/runtime` with `docs/boxes/scripts/fix.py`; it asserts the ledger is typed (`natural_verbs` holds `fix`), `verbs` holds `fix`, `script(…, "fix")` is `Some` and `shadowed` is empty.

Command: `scripts/with-slot.sh cargo nextest run -p codescout --no-default-features --lib -E "test(cli::boxes)"`.

Mutation, `shadowing_verbs` with `Some(a) =>` in place of `Some(a) if !is_root_ledger(a) =>`:

```text
FAIL codescout cli::boxes::names::tests::a_typed_root_ledger_shadows_no_root_script
  panicked at src/cli/boxes/names.rs:754:9: assertion `left == right` failed
    left: []
   right: ["fix"]
Summary: 1196 tests run: 1195 passed, 1 failed
```

Guard restored: `Summary: 1196 tests run: 1196 passed`. `cargo clippy --workspace --all-targets --no-default-features -- -D warnings` clean, `cargo fmt --all -- --check` clean.

The coordinator confirmed the reading of "root box exempt": `docs/boxes/scripts/` only; `docs/boxes/runtime/scripts/` is an ordinary box folder.
