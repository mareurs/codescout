---
kind: entry
status: accepted
title: The reasoning for a class member lives in the member's own bug file, as a Class fit section
anchors:
- src/librarian/requirements.rs#enforce_on_create sha256:a7a46592f2ed330b39a28e1ea00681cf7b02a1731361e3a73d77b0883e534b05
- '.codescout/requirements.toml sha256:974fdf97e0609036335fd4fb5dde9285c7302ecbfa27dd0fb9a627f06596818c'
- scripts/pre-commit-ledger-counts.py#bug_files sha256:bad9068a58a61731df95deea95e246126a8e5a70ee77c0ff38fcf48a46bbfb3b
confidence: med
created: 2026-11-23
entry_kind: decision
log:
- '2026-11-23 accepted created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-23 accepted confirmed codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-27 accepted confirmed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
source: migrated from docs/adrs/2026-10-16-the-reasoning-for-a-class-member-lives-in-the-members-own-bug-file.md on 2026-11-23
status_since: 2026-11-27
---

**Decision:** The reasoning for why a bug belongs to a defect class lives in the bug's own file, as a `## Class fit` section of at least 40 letters or digits, not on the class file's shared `**Members:**` line; the requirement is generic mechanism plus local policy: `src/librarian/requirements.rs` enforces whatever `.codescout/requirements.toml` declares, and this repository's file declares the `cluster/` tag and the `## Class fit` section for artifacts of kind `bug`.

**Scope:** Legacy bug files only: files of `kind: bug` under `docs/issues/` (and `docs/issues/archive/`) that gain a `cluster/<slug>` tag, by filing or by retag. Not covered: entries of the `bugs` box (`docs/boxes/quality/bugs/`), which are `kind: entry`; the server's check keys on the artifact kind and the commit hook's population is `git ls-files docs/issues`, so the requirement never applies to them. Not covered either: the existing `**Members:**` entries of the class files, which are frozen, not migrated; the quality of a section, which the 40-character floor does not judge.

**Context:** Decided 2026-10-16 and implemented 2026-10-17 (`0da91b3d`, `9c4609c8`, `ff186ccf`, `20c1a2d9`). `CHECK 3` of `scripts/pre-commit-ledger-counts.py` refused a commit in which a class gained a member unless the class's `**Members:**` field named it. The gate is why the per-member reasoning exists at all: when an older count gate was removed, nothing asked for it. The carrier was the problem: the reasoning is written once per member, at filing, but it sat in one hand-edited, ever-growing paragraph shared by every session. Measured on 2026-10-16: the largest fields were 88,932 bytes (`IC-18`) and 75,248 (the `cluster/unclassified` roster), and 94,039 bytes of continuation text lay outside the first line the gate reads; the gate reads the git index and the harness has no per-hunk staging, so one session's unstaged edit to a class file blocked every other session's filing in that class (five sessions for about four hours on 2026-09-02, and again on 2026-10-09 and 2026-10-13); for `IC-18`, 69 bug files carried the tag and 8 were named nowhere; of 534 commits that changed a field since 2026-08-31, 86% only inserted text. On 2026-10-17 the owner dropped the first draft's content rule (compare with earlier members, place the class boundary) as too much work for a rule specific to this repository: the floor is the whole rule, and the guidance is the policy's `section_hint`.

**Alternatives considered:**
- A wrapping form for the shared line. Lost: it keeps the shared write, the unbounded growth and the member list, and it touches every parser.
- One note file per member under the class directory. Lost: the bug file is already the filer's own file at filing time; this adds a second artifact per bug.
- A frontmatter field in the bug file. Lost, with low confidence: multi-paragraph prose in YAML is hostile to read and to diff.
- Drop the gate. Lost: the reasoning exists only because the gate asks for it.
- Migrate the existing entries into their bug files. Lost for now: it rewrites history in about 22 class files at once, and the frozen entries stay correct.
- A `codescout check-requirements --staged` command, so the hook reads the policy file. Lost for now (2026-10-17): a binary-backed hook fails open on a machine without a build, and plain Python runs everywhere; a test pins the hook's two constants to the policy instead.

**Consequences:** Now easier: parallel filing in one class, because each session edits only its own new file; one enforced entry shape; a class file that stops growing; a check that reads one file and needs no comparison against `HEAD` in CI. Now harder: no single page shows a class's members and their reasoning; two conventions coexist until the old lines age out; the section parser must ignore headings inside code fences; the floor is satisfiable by a placeholder, as the old gate was; the policy is held twice (the policy file and the hook's constants), kept equal by a test.

**Change scenarios absorbed:** Two sessions file bugs in one class. A class grows to hundreds of members. A member is retagged or archived: the reasoning travels with the file. Another project requires a section on another artifact kind: a policy file, no code change.

**Revisit-when:** Readers need a per-class overview (then generate it from the `## Class fit` sections by a tag query). The sections turn out empty or placeholder in practice. The hook cannot read the staged bug blob reliably. A second project adopts `.codescout/requirements.toml` and wants a commit-time check (then build the `--staged` command, failing open). Bugs move entirely into the `bugs` box: then this requirement guards a population that no longer grows, and the question of class fit for box entries is open. The bug [[2026-11-23-the-class-fit-requirement-never-applies-to-bugs-box-entries]] tracks that gap: since 2026-11-22 bugs are filed in the box, and the requirement does not reach a bug filed there. *(Settled by operator on 2026-11-26 in [[2026-11-23-the-class-fit-requirement-never-applies-to-bugs-box-entries]], commit `e35d141fb`: the rule ends with legacy `docs/issues/` and does not apply to `docs/boxes/quality/bugs/`.)*

**Evidence:** As of 2026-11-23:
- `.codescout/requirements.toml:16-26`: `kind = "bug"`, `tag_prefix = "cluster/"`, `sections = ["Class fit"]`, `min_section_chars = 40`, and the `section_hint`.
- `src/librarian/requirements.rs:252-263` (`enforce_on_create`): applies each requirement whose `kind` equals the artifact's kind; a project with no policy file is untouched, a malformed one is an error. Called from `doc(create)` at `src/librarian/tools/create.rs:639-644` with `art.kind`, before the file and the catalog row are written.
- `scripts/pre-commit-ledger-counts.py:1086-1087` (`CLASS_FIT_TITLE = "Class fit"`, `CLASS_FIT_MIN = 40`); `CHECK 3` (`:1614` on) reads the section from the staged bug file (`:1656`); its population is `bug_files()` (`:300`), which lists `git ls-files docs/issues` (`:319`). Every entry of `docs/boxes/quality/bugs/` has `kind: entry` and lives outside `docs/issues`, so neither the server check nor the hook reaches it. On 2026-11-23, before the class-fit bug was filed, the folder held 77 entry files (its Markdown files, the readme left out), and none had a `## Class fit` section (`grep -l '^## Class fit'` over them found none).
- `src/librarian/requirements.rs:729` (`the_commit_hook_and_the_requirements_file_agree_on_the_class_fit_policy`) and `:845` (`every_bug_filed_since_the_class_fit_rule_carries_one`, over bug files dated from `2026-10-17`, `:767`, under `docs/issues` and `docs/issues/archive`).

**Confidence basis:** Medium-high for moving the check off the shared line, on the measured contention and growth. Medium for the content requirement. Not established: whether writers who read per-class files study sibling entries, and whether written sections are useful; the grounding measurement was a vocabulary-overlap proxy on one class.

## Reaffirmed

2026-11-23: The anchored code changed only in a comment or a message that cited a moved `docs/adrs/` path; commit 595199368 repointed that citation to the adr box. The decision, and the code it rests on, are unchanged; the anchors are re-hashed.

2026-11-27: Checked at the bytes on 2026-11-28. The decision holds. The only change to .codescout/requirements.toml since 2026-11-23 is a comment block (e35d141fb, 2026-11-26) that records the scope: the requirement covers the legacy kind: bug files of docs/issues/ and nothing else, which the Scope paragraph here already says. The policy values are unchanged (kind bug, tag prefix cluster/, section Class fit, 40 characters). enforce_on_create is unchanged. The hook still holds CLASS_FIT_TITLE and CLASS_FIT_MIN, and bug_files() still lists git ls-files docs/issues. The test that pins the scope, the_live_policy_does_not_apply_to_a_bugs_box_entry, and the agreement test both exist.
