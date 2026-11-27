---
kind: entry
status: done
title: The dead-artifact-ids hook refuses a merge that stages experiments' own markdown when the merge direction makes it the committer's
closed: 2026-11-27
created: 2026-11-22
direction: box
entry_kind: finding
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: integration of the box timeline, 2026-11-22
status_since: 2026-11-27
---

**Learned.** Merging `experiments` INTO a feature branch (`git merge experiments`) stages every markdown file experiments changed, and `scripts/pre-commit-dead-artifact-ids.sh` audits the staged files relative to the first parent. 42 citations of 9 artifact ids in those files are dead on experiments itself: each id is `sha256` of a main-checkout path `docs/issues/<file>.md` that was moved into the bugs box. The hook refused the merge commit. `--no-verify` is not allowed here.

What worked: commit the same resolved tree with `experiments` as the first parent (`git checkout -b integ <experiments-sha>`, `git merge --no-ff --no-commit <feature>`, `git read-tree --reset -u <resolved-tree>`, `git commit`); the staged set is then the feature's own files and the hook passes. Fast-forward `experiments` afterwards: a fast-forward stages nothing in the shared index.

Open: repoint the 42 citations (`codescout box repoint`, `scripts/repoint_files.py`) so the next merge in the other direction does not hit the same refusal.

**Measured 2026-11-23** (`codescout audit-doc-refs --no-emit-tracker --fail-on never --json --project .` over the default globs, filtered as the hook filters: `ref_kind` artifact_id, verdict `artifact_missing`, severity high; 27 s). The whole repository holds 31 dead citations of 13 distinct ids in 23 files, not 42 of 9 (that count was for the files one merge changed). One id (the first row of the list below) is cited 11 times (plans, specs and the lifecycle-line tracker of 2026-11-01 to 2026-11-22); the others once to four times. All 13 are bug ids. 11 of the 13 are the sha256 of `/home/marius/work/claude/codescout/docs/issues/<old file>.md` (recovered by hashing every path of `git log --all`); 2 (the rows marked UNTRACED below) match no historic path under that root and have not been traced. None of the 11 old file names exists in the tree today under the same name or the same slug, and the bugs-box entries carry no record of where they came from: the migration retitled them (the old `2026-10-31-eight-lib-tests-fail-under-16-to-1-cpu-...` is `2026-11-22-eight-lib-tests-fail-when-the-suite-runs-on-cores`, which a plan already cites by path). Only 1 of the 11 (the worktree-remove suite) matches by slug prefix. So the repoint is a title match plus a read of each pair, not a mechanical rewrite, and the citing files are other sessions' plans and research notes. The refusal applies only to a commit that stages one of those files, and the merge-into-a-feature-branch case has the workaround above.

**Correction, same day: the 31 above is a lower bound, not the size of the problem.** `audit-doc-refs` shows at most 50 findings of 114,779 (the `overflow` key of its JSON, which that measurement did not read), and the 31 were the dead artifact ids that ranked into those 50. Run in chunks of 25 files (a chunk that hits the cap is split again; the evidence and eval-data folders are left out; 3,263 markdown files; 10 minutes), the audit gives **500 dead artifact-id citations of 249 distinct ids in 195 files**. That is still a lower bound of unknown tightness: 498 single files hit the 50-finding cap by themselves (a file holds findings of every kind, not only ids), so the chunking cannot lift the cap below one file, and the ranking inside the cap is not severity first (after 28 citations were repointed, 6 more dead ids rose into the first 50). What hashing every path of `git log --all` under the main checkout root recovers for the 249 ids: 123 (211 citations) have a file of the same name in the tree today (the archive moves), so a repoint is mechanical for them; 19 (54 citations) have an old path with no same-named successor (retitled, so a title match is needed); 106 (226 citations) match no path under this root (minted elsewhere) and cannot be traced by hashing; 1 (9 citations) is the placeholder of all zeros. 28 citations of 11 ids were repointed on 2026-11-23 in one commit (the first 50 findings by rank); the rest is open and mostly sits in session logs and plans that record history.


The 13 ids, the number of citations of each, and the old file each one hashes to (a fenced block, so the hook reads it as a deliberate mention):

```
20927ccfe293c34e 11  docs/issues/2026-10-31-eight-lib-tests-fail-under-16-to-1-cpu-oversubscription-through-wall-clock-windows.md
b9eec23561e3299b  3  docs/issues/2026-10-16-tracker-conventions-write-sections-are-declared-but-unreachable.md
7579b32b1cd2362f  3  docs/issues/2026-08-27-guide-topics-are-atomic-nodes-in-an-unmodelled-graph.md
5fb6548e80e7ad81  2  docs/issues/2026-11-17-cutover-held-field-rule-counts-a-field-held-when-its-key-and-value-occur-anywhere-in-one-line.md
75cf05ec401150d3  2  docs/issues/2026-11-17-event-also-mutates-and-superseded-by-take-only-hex-ids-and-fail-as-a-foreign-key-error.md
67d5983be664de6a  2  docs/issues/2026-11-14-doc-move-that-renames-a-stem-rewrites-no-oldkey-citation.md
9cc05c1207754967  2  UNTRACED
20227b72a01125b4  1  UNTRACED
c77c2a6e63c3fe86  1  docs/issues/2026-08-14-atomic-write-rename-not-detected-by-file-watchers.md
4e7ec7bfc047ac7b  1  docs/issues/2026-11-10-symbols-stale-ranges-after-source-formatting.md
3c919d925fa383fe  1  docs/issues/2026-11-12-worktree-remove-suite-failed-once-in-the-gate-with-exit-2-before-any-signal.md
24f1f923d02614a6  1  docs/issues/2026-11-14-nested-worktree-routing-fix-for-entry-update-probably-does-not-apply-on-windows-path-spellings.md
47e51f455165c4ed  1  docs/issues/2026-11-18-a-linked-worktrees-language-server-answers-first-after-23-s-and-compiles-the-workspace-into-a-fresh-target.md
```

## Closed

Fixed 2026-11-27: mid-merge the hook audits only files that differ from every parent in MERGE_HEAD (octopus merges included). Tests 9 to 12 pin both sides; a mutant that keeps one side fails them.
