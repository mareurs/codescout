---
id: '2622024ed547c915'
kind: bug
status: wontfix
title: Shared checkout gate fails onboarding block-count and librarian path assertions during hint-authority audit
tags:
- cluster/unclassified
- verification
closed: 2026-12-01
opened: 2026-11-04
owner: marius
severity: medium
unverified: Observed on a changing shared checkout, not reproduced on an isolated commit. Root causes, persistence and authorship are not established. No association with the cs-hint declaration is demonstrated.
---

# BUG: Shared checkout gate is red during hint-authority audit

## Class fit

Unclassified: this is a recorded gate failure observation with multiple test families while the shared source tree changes. No common root cause or stable product regression has been isolated; do not assign this to the authority declaration from timing alone.

## Summary

Committed evidence path: [full gate log](../research/data/2026-11-04-hint-authority-gate.log.gz), SHA3af6944bca3f2c255cf99229de56ab4b623d6260c922441ded45927260c07a4a. Gzip was independently decompressed and matched the original1896902bytes/15996lines. This is a log-line count, not a failure count.

During a read-only instruction/evaluation audit plus documentation/input preservation, `./scripts/gate.sh --check` exited1. Background job `@bg_00000005`, server455879, record `/tmp/codescout-bg/455879-a720241d-bg_00000005.json`. Full retained log: `/home/marius/.cache/codescout-resident/codescout/hint-authority-effort-20261104/gate.log`.

## Observed failures

- Python-light exit0, clippy exit0. Final gate: FMT=1, LEAN=100, DEFAULT=100, FMT_STATE=differences. The leased gate completed in502s.
- Formatter reports differences in src/server.rs and src/tools/onboarding.rs.
- In both test lanes, onboarding call-content tests fail. One exact example: `tools::run_command::tests::onboarding_call_content_force_delivers_instructions` at tests.rs821 asserts one structured block but observes2. Other onboarding content/file/workspace tests also fail. No unique failure count is inferred from duplicated FAIL/summary lines.
- Default lane additionally reports `librarian::tools::link_dir_tests::a_row_whose_directory_became_a_link_out_of_the_repo_is_reclaimed_by_a_reindex`: stale row was not reclaimed; `an_escaping_row_whose_only_history_is_an_event_is_kept`: observed empty ids vs expected one; and `door_table::door_layout_table_round6`: X1d normalization/admission expectation mismatch.

## Environment and attribution limits

The checkout is shared and changed during the audit. At the first status, server.rs and update.rs were already modified; new peer commits5e211b0d9 and d7f7ca3a4 landed during the turn. The audit did not change product source. This describes observed state, not ownership or proof that those commits cause these failures. The semantic catalog search of open issues did not identify an exact matching active failure; that is not proof none exists.

## Reproduction

The command and actual log above reproduce the observation only for that changing tree. Before fixing, inventory the intended HEAD and source diff, establish the relevant owner/ongoing work, and reproduce each family in an isolated source state. Do not format, revert or amend another session's source from this report.

## Fix

Not attempted as part of the instruction audit. Separate failing families if isolated reproduction shows independent causes.

## Resume

Inspect the preserved full log, qualify the source state, and route the onboarding and path-resolution assertions separately as evidence warrants. Do not claim a green gate for the instruction comparison or spend on a new functional campaign while its relevant runtime/task admission is unresolved.
