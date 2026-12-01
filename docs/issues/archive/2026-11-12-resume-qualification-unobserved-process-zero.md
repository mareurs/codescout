---
id: f97c3f7b8c1be9c7
kind: bug
status: mitigated
title: Resume qualification draft reports an unobserved initial private-process zero
tags:
- cluster/unclassified
- effort-steering
closed: 2026-11-12
no_fix_commit: Versioned ignored qualification instrument corrected and independently mutation-checked; no commit.
opened: 2026-11-12
owner: marius
severity: medium
unverified: Actual16CLI pending-to-final resume control remains unrun; normal16qualification stopped on disk admission.
---

## Observed

The unrun, readonly v4 qualification draft installs its subprocess.run observer only around resume, then writes private_processes_before_resume: 0 as a constant. Absence of a grades directory and grade fields is evidence about files, not process creation. Independent reviewer also changed an exported audit descriptor without changing frozen_inputs: the draft omits root/audits and records authoritative evidence bytes without modes or symlinks.

## Impact

If executed unchanged, v4 could publish an unsupported process count and an overly broad unchanged-evidence claim. V4 has not been bound, run or used for paid admission. Current source and normal qualification v3 are unchanged.

## Correction and verification

Preserve v4 unrun. Version5 must observe actual subprocess creation across initial and resume phases, calibrate against known real processes and lifecycle client_pid receipts, and snapshot original audit evidence including entry kinds, modes and link targets. Review scratch: /tmp/native-feedback-resume-review-fbu7mdfe/snapshot-probe-results.json. Execution and verification pending.

## Instrument verification — 2026-11-12

The corrected v5 helper/driver use actual parent Popen observations in both phases and snapshot original audits plus authoritative types/modes/link targets. Reviewer reproduced two test gaps on correct helper behavior: skipping the second observer context, and masking an existing symlink's new target. After consuming regressions,7local tests pass and all5exact applied instrument mutants are killed,0survived/0inconclusive. A fresh-backend authorization attribute assertion would have failed before restore; constructor probe reproduced the AttributeError, and v5 now checks unregistered/no-authority via the actual constructor shape. Real frozen CLI version-only calibration observedPID3491059/exit0, matched the returned Popen PID and2.1.309 output. No actor/MCP/private evaluator/provider was launched by that calibration. Actual pending→final16runtime control remains unrun and blocked by capacity/prerequisites; no paid admission.

## Class fit

Unclassified measurement-instrument bug: a literal zero and incomplete snapshot are substituted for the claimed property. It concerns an unexecuted diagnostic producer rather than the production resume guard.
