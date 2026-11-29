---
id: b23445184fc3dfc8
kind: bug
status: mitigated
title: Native supervisor qualification fails with discarded inspect diagnostics
tags:
- cluster/unclassified
closed: 2026-11-07
no_fix_commit: Compatibility fix is private resident experiment code, preserved in verified archive dc72f66cab884553b7352282c43f773b91add73f3ab1d7edfe48d2b76a50b057; unchanged product hooks committed fe8bb4b34f5e7912f9b16c4c0bf1ff73a3a10a23 on isolated research branch, unmerged.
opened: 2026-11-07
unverified: Private resident fix qualified, not merged into a general product adapter; original discarded inspect diagnostic cannot be reconstructed.
---

# Native supervisor qualification fails with discarded inspect diagnostics

## Class fit

Unclassified pending investigation. The observed boundary is a failed host-side native identity probe whose subprocess return code and stderr are discarded before the saved resource evidence. This differs from a demonstrated actor OOM or model repair failure; neither has been established.

## Observation

The single new actual-CLI common qualification148 exited1 after source commitfe8bb4b34f5e7912f9b16c4c0bf1ff73a3a10a23 and final source gate143 exit0. `campaign.receipt_check` reports Evidence preservation incomplete. Artifact evidence says capture requires a pinned native owner identity. The final supervisor proof has zero cgroup probes, no bound CID and error `ValueError: native identity probe failed`. Background preservation is complete. Raw resource proof has no inspect exit/stderr, so it cannot establish the probe's underlying cause.

The source boundary is ROOT/supervision.py::Supervisor.identify: a nonzero docker inspect result outside its recognized no-such case becomes a generic ValueError without persisting returncode/stdout/stderr. Current read-only daemon state cannot retrospectively establish the earlier failure.

## Evidence and containment

ROOT=/home/marius/.cache/codescout-resident/codescout/semantic-contract-adapter-20261106. Preserve common.log, common-stopped.json, common/receipt.json, common/supervision-final.json, common/resource-samples.jsonl, common/mcp-launch-*.json and the frozen source registration. Exact initial native output and cleanup are being inspected. No hidden retry or paid activation; old cohorts and controls remain unchanged. Concrete reconciliation already saved the scripted rejection and the four old paid-cost overlaps, but this does not qualify the native workflow.


Compatibility delta82c73e8aba7113bd is independently closed: copied v1 source first fails4tests/9behavioral cases; new exact-name/case-insensitive absence recognition plus raw diagnostic persistence passes4new tests, existing12supervisor and19backend suite invocations;4actually applied mutants killed. The single registered actual CLI follow-up14c exits0, continues after genuine public failure and captures a complete candidate with5healthy cgroup observations. Raw native-inspections.jsonl includes actual lowercase missing-object diagnostics before successful live-worker probes. Independent audit proves owned CID/two names absent, all5899 real inputs unchanged. New archive dc72f66cab884553b7352282c43f773b91add73f3ab1d7edfe48d2b76a50b057; old invalid148/archive76d403de... remain unchanged. This mitigates the private adapter boundary without asserting the discarded v1 failure cause.

## Root cause

Unknown for the inspect failure. Diagnostic loss at the source boundary is verified in the implementation and persisted output. No disk, permission, daemon, image or actor attribution is made.

Session: codex:01a15ca9-f939-7603-acb5-01c6b02f68e2.



Read-only controlled reproduction saved ROOT/absence-reproduction.json: on the same two now-absent names, actual Docker returns exit1, stdout[] and lowercase `error: no such object: <name>`. Original Supervisor.identify(required=False) raises native identity probe failed after the first name. Changing only the returned stderr's `no such` to `No such` lets that same unchanged implementation return None without error after querying both names. This verifies a case-sensitive known-absence recognition bug on this host. It does not reconstruct the discarded original probe stderr or prove which containers were live at the original instant. Cleanup records independently contain that same lowercase form. The old source/results stay sealed; a versioned delta will normalize only recognized missing-object/container diagnostics, retain raw probe results, and keep unknown daemon/permission failures invalid.
