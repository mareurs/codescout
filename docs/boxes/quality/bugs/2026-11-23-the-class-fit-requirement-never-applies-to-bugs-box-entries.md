---
kind: entry
status: wontfix
title: The class-fit requirement never applies to bugs-box entries, which are kind entry
closed: 2026-11-26
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:85b4e250-2773-4d70-a678-6ed309250f04'
- '2026-11-26 open -> wontfix codescout:53f71e3d-995b-49aa-b209-d7250eae3d57'
severity: medium
status_since: 2026-11-26
---

**Summary:** The class-fit requirement (exactly one known `cluster/` tag, and a `## Class fit` section of at least 40 letters or digits) applies only to artifacts of `kind: bug`, and its commit-time and CI readers look only under `docs/issues/`. Bugs filed since 2026-11-22 are entries of the `bugs` box (`docs/boxes/quality/bugs/`), with `kind: entry` and `entry_kind: bug`, so none of the three readers of the policy sees them. The requirement therefore reaches no bug filed in the box, while `.codescout/requirements.toml` reads as in force. Affected: the defect-class ledger (`docs/trackers/issue-clusters/`), which gains no members from new bugs, and anyone who reads the policy file as a description of what new bugs carry.

**Symptom:** No refusal. On 2026-11-23, before this entry was filed, `docs/trackers/ledgers/bugs/` held 77 entries (78 Markdown files, the readme left out; `archive/` is empty), all with `kind: entry`. None has a `## Class fit` section, and none has a `tags:` key, so none carries a `cluster/` tag. Two entries mention `cluster/unclassified` in their body text, as prose imported from `docs/issues/` (`2026-11-22-edit-file-s-heading-grammar-was-reported-writing-to-the-main`, `2026-11-22-read-file-reportedly-returned-file-not-found-on-a-real`); they are not tags.

**Reproduction:** At `82b5f6a1953b6b5ba61f7a53b91337e10615846a` (`git rev-parse HEAD`), in the main checkout:
- `ls docs/trackers/ledgers/bugs/*.md | wc -l` prints 78; the readme is one of them, so there are 77 entries.
- `cd docs/trackers/ledgers/bugs && grep -h '^kind:' -- *.md | sort | uniq -c` prints `1 kind: collection` (the readme) and `77 kind: entry`.
- `grep -l -E '^#+ *Class fit' -- *.md | wc -l` prints 0; `grep -l '^tags:' -- *.md | wc -l` prints 0; `grep -l 'cluster/' -- *.md` lists the two entries above, each with the string once in its body.
- `codescout box bugs add` files an entry with no tag and no `## Class fit` section, and nothing refuses it (this entry is one).

**Root cause:** Each of the three readers of the policy keys on a population that leaves the box out.
- Server: `.codescout/requirements.toml:16-26` declares the requirement for `kind = "bug"`. `enforce_on_create` (`src/librarian/requirements.rs:252-263`) applies only requirements whose kind equals the artifact's kind (`.filter(|r| r.kind == kind)`, `:258`). `write_new` calls it with `art.kind` (`src/librarian/tools/create.rs:639-644`), and a box entry reaches `write_new` from `src/librarian/tools/create_lifecycle.rs:292` with `kind: ENTRY_KIND` (`:281`), which is `"entry"` (`:30`). No requirement matches.
- Commit hook: CHECK 3 of `scripts/pre-commit-ledger-counts.py` (`:1614` on) reads the section at `:1656` and the tags through `tags_by_stem` (`:1070`), over `bug_files_at` (`:1059`) and `bug_files()` (`:300`), which lists `git ls-files docs/issues` (`:319`) only.
- CI test: `every_bug_filed_since_the_class_fit_rule_carries_one` (`src/librarian/requirements.rs:845`) scans `docs/issues` and `docs/issues/archive` only (`:787`).
Measured by the commands under Reproduction and by reading the lines cited, 2026-11-23.

**Evidence:** The counts under Reproduction. The decision entry `[[2026-11-23-the-reasoning-for-a-class-member-lives-in-the-member-s-own]]` states the same scope: legacy `kind: bug` files only, and the question of class fit for box entries is open.

**Fix:** Not decided; it needs an operator decision. Either extend the policy to the box (a requirement that matches `entry_kind: bug`, and the hook's and the CI test's populations widened to `docs/boxes/quality/bugs/`), or end the rule with the legacy population and say so in `.codescout/requirements.toml`, so that the policy file no longer reads as in force for new bugs.

**Tests added:** None; this entry records the gap. A fix adds a case that files a box entry of `entry_kind: bug` with no `## Class fit` section and sees it refused, or a test that pins the policy file's stated scope.

**Resume:** Ask the operator which of the two fixes to take.

## Closed

Decided by the operator on 2026-11-26: the class-fit rule ends with the legacy `kind: bug` population of `docs/issues/`, and the box entries are not brought under it. The policy file now says so (SCOPE comment in `.codescout/requirements.toml`), and the test `the_live_policy_does_not_apply_to_a_bugs_box_entry` (`src/librarian/requirements.rs`) pins it. Commit `e35d141fb` (experiments), patch-id `e303b2745b6ee67893b4ee4e6d76ea7d0a010ae9`. The 24 tests of `librarian::requirements` pass on that tree. The commit hook (CHECK 3 of `scripts/pre-commit-ledger-counts.py`) and `every_bug_filed_since_the_class_fit_rule_carries_one` still read `docs/issues/` only, as before.
