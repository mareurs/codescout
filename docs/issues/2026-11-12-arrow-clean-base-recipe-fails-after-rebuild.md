---
id: '5ecaa47f27052b33'
kind: bug
status: mitigated
title: Frozen generic clean-base image recipe aborts on fresh Arrow after successful rebuild
tags:
- cluster/unclassified
- effort-steering
- evaluation-infrastructure
topic: effort-steering
closed: 2026-11-12
no_fix_commit: Generic experiment-local Gitlink helper and tests are archived WIP under withheld publication; immutable historical evaluator package is unchanged.
opened: 2026-11-12
owner: marius
severity: medium
unverified: Actual Gitlink-preserving image and complete public source readback pass; private acceptance controls, whole gate and independent applied-mutation review remain open.
---

# BUG: Generic clean-base Arrow image preparation stops after successful rebuild

## Summary

The independently frozen setup-ab-eval image recipe is being reused for the first fresh Arrow candidate. Its canonical reset, package cleanup and baseline rebuild run; cargo build finishes successfully. The combined shell RUN nevertheless exits1 before a usable clean image is emitted. The current log does not identify the exact later shell command. A trace-only repetition with set -eux is running on identical public inputs.

## Class fit

Temporarily unclassified experimental image preparation failure. It is a reused builder boundary not previously qualified by the closed pilot's runtime-only use of this package, rather than a candidate repair failure or test outcome.

## Symptom (Effect)

Fresh private baseline/reference/repeat controls cannot begin on the intended source-aligned clean image. Paid admission remains closed; no later task replaces this candidate around an infrastructure failure.

## Reproduction

Render the frozen multilang_tasks.live_dockerfile for apache__arrow-rs-7783 and canonical base91199c7190f1c5b931f1d0b6bcc6ccdd86a4c5c0 from readable dependency image sha256:7f47d367554a441e75ddea046e2f73ff9ace6a8feaf558524fe4ab1c2273b05a. Add only the shared public lock before reset and common CLAUDE/gitignore overlays after the generic clean stage; cap build jobs4. Build with network none. The effective Dockerfile SHA is5f7189ccc81b8d4e23a02b2ad2df144397ac9714f37e93b6d52a5f116f130918.

## Environment

Managed research source2aa6, canonical evaluator package99files under /var/tmp/ep11-01a15/private-package/evaluator/source/tools/setup-ab-eval, verified unchanged before import. Preparation scratch native-feedback-preparation-20261112/apache__arrow-rs-7783/clean-base-image-v1 holds registration/resource amendment. Docker context contains only the common public source, no private record/gold/test patch.

## Root cause

Established by the full before/after ls-tree trace: generic Git recreation replaces the two canonical160000gitlink records with635blob entries under the same paths(162under parquet-testing,473under testing). No other leaf change is present in the measured complete unified-tree diff. Original commit tree66c1b3a5d34ac198a2046c5e07ce09ef1925d385 becomes42c6ebeef830cb040bc253fcb25e8728111fc39a, so the parity assertion correctly fails. The public git-archive export has empty gitlink directories; a local fixture therefore loses the two links but has no populated data to flatten, explaining why its broken543c... tree did not match Docker's. Its restored160000entries reproduce the original66c1... tree. Adding the physical public Cargo.lock does not change the fixture tree: it remains ignored. Compiler failure, escaping and lock inclusion are not the cause.

## Evidence

Complete traced-tree analysis SHA55f1acde3dc413013760e19b9097c0d42482cb2ca268ab1909aae2c990e4386e:635added blob records,2removed commit records, additions only below those two removed gitlinks. Structured result: clean-base-image-v1/tree-diff-analysis.json in the task scratch. This is an observed whole-diff predicate, not a sample or guessed count. The trace source recipe is distinct and leaves the original failure intact.

Traced shell output identifies test42c6... =66c1... as the failure. Cheap source-only gitlink-parity-probe-v1 and gitlink-lock-probe-v1 results retain both positive canonical-tree restoration and negative failed-builder reproduction. Candidate/model outcomes were not consulted.

arrow-clean-base-build.log: package cleanup removed18095files/13.8GiB; baseline build finishes in22.26s; combined RUN exits1 afterward. Original recipe/log retained in MAIN ignored preparation directory. Both actual ordinary/broader commands already pass on baseline and gold-reference public source using the readable dependency image; those do not replace the missing clean-image/private controls.

## Hypotheses tried

The trace repetition changes only set -eu to set -eux and writes a distinct log/diagnostic tag. Original frozen builder/private grader package and research outcomes are unchanged.

## Fix

Generic feedback_gitlinks.py captures canonical mode160000/path/object records before Git recreation and restores them after git add without removing physical submodule files. The actual repaired Docker recipe passes canonical Git tree equality and emits image5105ac56e8ce1dcf32d41393481e7d90b1d345fad6d3f6c070b807bc633f05fe. Both canonical public submodule archives were exported from their pinned commits and materialized identically for actors/reference. Full UID1000 image readback checks1337public file/link entries with0differences. The later declared member-ignore source overlay has its own derived imagea3816ccc24e238a0c04c9c6617c119692ea10c435345c4c0fcf7425b4e9fe5ff; both public scopes pass on baseline and reference. Private image ownership is a separate known recurrence5f61da17fabfaa11, not a Git tree failure.

## Tests added

Eight actual Gitlink tests observed RED before implementation and GREEN after: populated/unpopulated Gitlinks, physical data/mode/link preservation, unrelated prefix isolation, NUL-safe unusual names, malformed snapshots rejected before writes, unmerged entries, no-links and SHA256 repositories. Current feedback97tests pass; complete effort515tests pass with68explicit runtime/Docker skips. Source custody117members254989bytes SHA5c84b603367a11faaa2936306e11911f1d40825765cad46938169c1f637df07e reopens all102old inputs unchanged. Independent mutation review and final gate are not implied.

## Workarounds

Keep paid admission closed; retain source/old failed attempts; continue same candidate's infrastructure diagnosis.

## Resume

Gitlink/image parity component is verified and frozen failures retained. Continue final identical-image private baseline/reference/repeat controls and the remaining fresh tasks in registered order. All25configured Arrow member namespaces now index/query with CodeRank and actual source-checked hits; final LSP/CLI delivery/full16slot qualification still pending. No paid actor or new model outcome exists.
