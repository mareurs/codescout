# SDD ledger — plan: docs/superpowers/plans/2026-12-08-box-v2-phase-1-types.md
Spec: docs/superpowers/specs/2026-12-08-box-v2-types-and-roles-design.md
Worktree: .worktrees/box-v2-types, branch box-v2-types from experiments 5c76e15df. Merge needs the operator's word.
Base binary (box check comparison, Task 7): /home/marius/.cache/cc-tmp/claude-1000/s/643679270383/scratchpad/codescout-base

## Pre-flight scan
| pair / task | produces vs consumes | found |
|---|---|---|
| T1-T2 | TYPE_KEYS, core_type -> expand_types | ok |
| T1-T6 | type fields -> preset rank/sink | ok, parse after expansion |
| T2-T3 | kind_statuses, initial_for | multi-kind add refuses without --kind: R6 |
| T2-T4 | verbs, statuses | ok |
| T2-T5 | types, verbs | ok |
| T2-T6 | KEY_TYPE in SCHEMA_KEYS | ok |
| T4-T5 | T4 says T5 lists shadowed natural-verb scripts; T5 did not | R10 |
| T6-T7 | templates -> guide text | ok |
| T1 self | type table vs spec table | kinds and verbs differed: R4, R5 |
| T2 self | tests vs merge rules | bug entry_kinds assertion updated for R4 |
| T3 self | memory setup writes type keys into readme | R7 |
| T4 self | e2e fix test vs close checks | R11 |
| T5 self | spec "refusals list required fields" | R9 |
| T6 self | preset names, order | ok; no readme anywhere has a type/types key today |
| T7 self | rb.sh installs unmerged binary | R8 |

## Rulings
Ruling R1: core types live in src/librarian/lifecycle/types/, not beside cli templates (spec) — parse_schema is in librarian, which must not depend on cli — a file move.
Ruling R2: a readme with `type` AND type keys is refused — approved plan; the spec sentence "also declares type keys" is ambiguous — flip expand_types to legacy behaviour. TELL OPERATOR.
Ruling R3: type body sections (required sections) not in phase 1 — no schema key or check exists — a later task. TELL OPERATOR.
Ruling R4: bug type kinds and anchored_kinds [bug, friction] — spec table "bug, friction", "may anchor"; quality/bugs anchors bug — edit one type file.
Ruling R5: add verbs block (task) and enforce (law); no default revisit_by — spec table; inventing a date is a new rule — the agent needs one retry. TELL OPERATOR.
Ruling R6: default_kind(): one type -> its first kind — spec anti-goal "filing stays add --title" — remove method.
Ruling R7: memory setup never edits a typed readme; add of an undeclared memory kind is refused — type keys beside type would break the collection — memory in typed boxes needs a later design. TELL OPERATOR.
Ruling R8: no rb.sh in Task 7; compare base and new worktree binaries on one tree — rb.sh changes the binary of every session — none.
Ruling R9: required-field refusal is the existing one, pinned by test in T5 — it already names values — wording change later.
Ruling R10: T5 owns the shadowed-script listing for natural verbs — spec one way — none.
Ruling R11: natural verbs add no check beyond what close/edit does — spec "checks the type adds" has no phase-1 content — a later task.
Ruling R12: git worktree add in .worktrees/ without asking — repository convention (6 existing) — remove worktree.
Phase 3 note: quality/bugs scripts/provenance.py and runtime measure.py read raw `statuses` from a readme; a migration to `type` must change them.

## Tasks
Task 1: complete (commits b2bb209..99baa74, review clean: 0 Critical, 0 Important, 5 Minor)
  Minor 1-4 carried into the Task 2 dispatch (key-space exclude; tests: bug type = issues template, kinds disjoint, file stem = name). Minor 5 resolves when Task 2 lands.
Ruling R13: core decision type keeps `confidence` optional and has no `proposal` kind (knowledge/adr requires confidence, declares proposal, 0 entries use it) — a fresh `box new adr` files with add --title alone; phase 3 migration of adr needs a local extension or a migrate line. TELL OPERATOR.
Ruling R14: spec core-type table lists supersede/reaffirm as natural verbs; they are core verbs — Task 7 amends the spec table to the built verbs.
Note (peer codescout-5e): `box promote` cannot fill a required field of the target; filed as quality/frictions 2026-12-08-box-promote-cannot-set-a-field-the-target-requires-severity. Out of phase 1. experiments moved during execution (81af5f82a and more): expect a rebase before merge; the Box v2 partition decision is now knowledge/adr 2026-12-08-box-v2-partition-a-core-set-of-entry-types-is-named-once.
Task 2: review: Important 1 (required fields are collection-wide; plan-mandated). 
Task 2: Ruling R15: required fields are per kind, as the type declares them — spec "each entry follows the lifecycle of its own type" — drop kind_required, required_for. Fix round 1 now.
Task 2: minor (deferred): [bug,bug] refused instead of deduplicated; hint clash reported as status clash; no test that all core types merge; stem guard compares list literal not disk; schema<->types module cycle (phase 3: move keys and value helpers to a leaf module); type:5 / types:[bug,3] untested; legacy path clones frontmatter; entry_cap largest-wins lifts law cap onto mixed ledgers; `type:` accepted on stream/scratch readmes.
  Carried into the Task 3 dispatch: dedupe type names, hint-clash name, all-core-types-merge test.
Task 2: fix round 1/5 (1 addressed, 0 open; commits 218d4e688..26ef9cbb5)
Task 2: complete (commits 16ad09b..26ef9cb, review clean after round 1)
  Carried into Task 5: the card marks a field required for the whole collection (union); show it per type in a mixed ledger.
Task 2: minor (deferred): new_entry drops a required name that is not a declared field (predates the branch).
Task 3: complete (commits 26ef9cb..dbcf775, review clean: 0 Critical, 0 Important, 4 Minor)
Ruling R16: StatusNotOfKind remedy reads `use one of its statuses: …` (not `its statuses: …`); remove the test exception — the guard has one shape — wording only.
  Carried into Task 4: alias test in a mixed ledger (types [task, law], gotcha -> new); e2e CLI test that close/edit of another type's status is refused in a mixed ledger.
  Carried into Task 5: close/edit hints in memory/intent/boxes.rs list the whole collection's statuses — use the entry kind's; R16 wording.
Task 3: minor (deferred): doc(create) with `collection` still requires `kind`; no test of the files-contract gates (no core type has `files`); a duplicate type name is dropped silently.
Note for operator: natural verbs are rewritten in moved(), so usage.db records `close`/`edit`, not `fix`/`take`: adoption of natural verbs cannot be measured from usage.db.
Peer consumer-1e: d392e183e on experiments conflicts (promote.rs, write.rs); verified with merge-tree.
Ruling R17: after Task 4 closes, rebase box-v2-types onto experiments; missing_required_entry_fields takes the kind and asks required_for(kind); review the resolution — spec: lifecycle per entry type; legacy union == per kind — revert the rebase (branch is local). Notice posted to the repo, consumer-1e answered. TELL OPERATOR (also: residual 2026-12-07-box-v2-is-deferred is only partly overridden by the ADR; wording is the operator's).
Task 4: complete (commits dbcf775..ad9243e, review clean: 0 Critical, 0 Important, 7 Minor)
Ruling R18 (plan-mandated minors): a natural verb says in one line what it was read as (IRON LAW 6), and reads the collection leniently (one unreadable entry must not disable verbs). Carried into Task 5.
Task 4: minor (deferred): a box of several collections takes no natural verbs; script calls load the collection twice; `fix <e> --help` prints close's help; usage.db records close/edit; no e2e for role key, linked worktree --project, `drop`; `block`/`enforce` refusal does not show the JSON form for revisit_by.
Task 7 also: spec "Where types live"/core verbs text says fix adds a fix-pair check; phase 1 adds no check (R11).
Rebase dispatched (agent a3baf1feb6d4ad374), old tip ad9243e6f, onto experiments 188861e8a. Commit hashes of Tasks 1-4 change after it.
Rebase: done and reviewed (Approved). New tip 6df752b41 onto experiments 1824e4cfb. New SHAs: T1 324ad9f74, T2 a64cb530d+6209308b1, T3 5eec20dce, T4 eb616579b, rebase test 6df752b41. R17 closed.
Rebase: minor (deferred): no test pins target_planned's default kind (needs a files contract); without --kind in a multi-kind target the field refusal comes before the --kind refusal; scratch promote takes no field flags.
Task 5: implemented (0a8cb4c6d), DONE_WITH_CONCERNS.
Ruling R19: in a one-collection typed box a box-level script named like a natural verb of the type is shadowed too (listed, never run), and `box <box> <verb>` without an entry answers the usage — one word must not do two things by argument count (IRON LAW 1) — no typed readme and no such script exists today; undo = one filter. Sent to the Task 5 implementer before review.
Task 5: minor (deferred): `edit --status <another type's terminal status>` suggests a `close` that is refused; `add` asks for the body before `severity`; "fix each problem named" printed twice (predates branch); `fix` on a task lists non-terminal statuses too; refused natural verb on first call prints reason, core card, note; `help <unknown verb>` omits type verbs.
  Carried into Task 7: harness.md shadowed-scripts paragraph and guides name natural-verb shadowing.
Task 5: R19 applied (bbf084acd).
Ruling R20: `docs/boxes/runtime/scripts/` follows R19 like any box folder; the root exemption (root scripts and the root ledger) stays, including the split `box runtime fix` runs a root script vs `box runtime fix <entry>` closes — root scripts are the root verbs, none has a natural name — a filter for typed root ledger later.
Task 5: review dispatched (agent acd8e3cda3dfe712a, opus), range 6df752b41..bbf084acd.
Task 6 dispatch notes (brief written): drop the temporary guard `the_bug_type_agrees_with_the_issues_template` (types.rs ~424); tests templates.rs ~662-771 and ~1099-1105 read issues keys from `extra` and the version; src/prompts/mod.rs ~3668 reads the issues template body (body must not change); check whether version 3->4 makes `box check` report anything on existing boxes made from issues (Review Focus 1); repo templates `.codescout/box/templates/{adr,probes,sprint}` exist and adr keeps winning here.
Task 5: review (bbf084acd): 0 Critical, 1 Important (root-ledger exemption has no test), 3 Minor. Root exemption reading confirmed (R20). Fix round 1 sent to a4a3da9136935885f; FIX_BASE bbf084acd.
Task 5: minor (deferred): `box <addr> fix` with no entry shows the strict loader error when one entry file is unreadable (run_verb.rs:168, usage check after load_collection); on the first box call of a session the card sits between the answer and the `note:` line; `check` wording "a verb of the box's type" is loose for a collection with several types.
Task 5: fix round 1/5 (1 addressed, 0 open; commits bbf084acd..e527c75be)
Task 5: complete (commits 6df752b41..e527c75be, review clean after round 1)
Task 6: dispatched, BASE e527c75be
Task 6: implemented (eac71c6c9), DONE_WITH_CONCERNS.
Ruling R21: core bug type gets `shared_anchor_kinds: [bug, friction]` — two live bugs at one file are normal, the old issues template refused none, quality/bugs sets it, IRON LAW 6 — delete two lines. Sent to the Task 6 implementer before review.
Ruling R22: an existing readme that names `template: adr|laws|residuals` with no repository template now inherits the preset's body sections (claude-plugins docs/boxes/patterns/patterns: its proposal line differs from that box's `proposal` kind) — this is how template composition works and the spec fixes the names; an empty heading in the box drops a section — rename the preset or edit that box. TELL OPERATOR.
Task 6: minor (deferred): `box new residuals` files kind `task`, not `residual`, by default; a title-only add in laws prints `bytes: 0 of 8192` although the body holds the skeleton; a path bundle named adr/laws/residuals now clashes with a built-in; new issues collections also take kind `friction` (R4).
R22 verified on this machine: only claude-plugins patterns/patterns lacks a local template; external consumer, extended-crawler and report-poc boxes have local ones. R21 sent to a1f7a9e84b243ccb1; review BASE e527c75be.
Task 6: R21 applied (324882cce). Review dispatched, range e527c75be..324882cce.
Task 6: minor (deferred): in a mixed ledger the kind of the NEW entry decides whether an overlapping anchor is refused (predates branch, memory/intent/boxes.rs:411).
  Carried into Task 7: spec bug row names shared anchors (R21).
Task 7 prep: brief written; experiments still at 1824e4cfb. The base binary must be rebuilt from 1824e4cfb (d392e183e, 81af5f82a, 10ff360fb are newer than the saved one): export with git archive into the scratchpad and build there. Task 7 dispatch carries: harness.md shadowed-scripts paragraph + natural-verb shadowing; spec fix-pair text (R11); spec bug row shared anchors (R21); spec verb table (R14).
Task 6: review (324882cce): 0 Critical, 1 Important (untyped box naming `template: adr` inherits preset text whose verbs it refuses), 4 Minor.
Ruling R23 (supersedes R22): a box inherits a typed template's sections only when it names that template's type; exception: built-in `issues`, which 8 untyped boxes here already inherit and whose body states core verbs only. Otherwise the readme is served as written, with no note — no existing readme changes what it serves — drop the filter in `served`.
Task 6: fix round 1 sent to a1f7a9e84b243ccb1; FIX_BASE 324882cce.
Task 6: minors carried into Task 7: issues-preset guard must assert the whole v3 `fields` map; vacuous `card.contains(type_name)` assertion in tests/cli_box.rs preset test (assert the `type: X (verbs:` line); adr preset body should teach `adopt <entry> --text reason -` with `**Adopted as:** [[key]]` as the reason. Minor 4 (bug type version stays 1): spec table note.
To file at finish (recon box, --project main): box-v2-types: a new built-in template name changes what existing untyped boxes that name it serve (caught by Task 6 review, not by pre-flight or by my R22).
Task 6: fix 43f09a4e8; accepted: a template with several types needs the box to hold each; the rule reads types, not text (an untyped repository template that writes natural verbs is still inherited).
Task 6: fix round 1/5 (1 addressed, 0 open; commits 324882cce..43f09a4e8)
Task 6: complete (commits e527c75be..43f09a4e8, review clean after round 1)
Task 7: dispatched, BASE 43f09a4e8
Task 7: implemented (8605b71ff), DONE_WITH_CONCERNS; gate.sh exit 0; box check/cards identical to a 1824e4cfb base except `laws`, `residuals` in the root templates line.
  Concern 1 (status line drops "waits for approval") — the operator approved the design before asking for the plan; no change.
  TELL OPERATOR: in codescout itself `box new adr` still uses the local untyped `.codescout/box/templates/adr`.
Task 7: minor (deferred): harness.md says a template change changes no existing collection, though body sections are inherited at open (predates branch); `type:` accepted on stream/scratch with the type lifecycle (spec now lists staging rules as not built); spec frontmatter sha256 anchors on touched symbols not re-affirmed; `box new` help says "(built-in…)" where a repository template wins.
Task 7: minor (deferred): spec bug row words shared anchors too broadly (overlap = same file and fragment, or a whole-file anchor; only when the new entry is bug/friction); `block`/`enforce` with an entry and no revisit_by refuses without the JSON form, and help shows the bare form (natural::usage has it); on a typed collection `add --kind memory` says "declare entry_kinds in the readme", which would then be refused as a type key beside a type.
Task 7: complete (commits 43f09a4e8..8605b71ff, review clean: 0 Critical, 0 Important, 3 Minor)
Final review: dispatched on opus (operator's review rule), range 1824e4cfb..8605b71ff.
Final review: With fixes (0 Critical, 2 Important). Rulings: R2 stays (operator note: update every machine and restart sessions with /mcp before  in a shared repo); R20 parked to phase 3 (root ledger typed -> shadow root scripts with its natural verbs); R23 note restored (wave item 6). Wave file: final-fix-wave.md (items 1-9). Phase 3 notes: usage.db to record the natural verb; several-collection box natural verbs; mixed-ledger initial status per type; entry_cap on mixed ledgers; residuals default kind; spec cites.
(correction of the line above, where the shell dropped a quoted phrase) Operator note for R2: update every machine and restart sessions with /mcp before anyone runs `box new` of issues, adr, laws or residuals in a shared repository; an older binary reads a typed readme as broken and its remedy leads into the R2 refusal.
Final fix wave: done (e6f917d9c, 5123defb4, 4989827f5, 9f35eac0e), gate.sh exit 0, base comparison identical. Scoped re-review next, FIX_BASE 8605b71ff.
Final fix wave re-review: all 9 addressed, no Critical/Important. Minor (deferred, no second wave): TypeOnNonLedger is never reached when a stream/scratch readme also has type keys beside the type or an unknown type (the advice then points the wrong way); check lifetime before expand_types in phase 2.
