---
id: '482d36eb64f47818'
kind: bug
status: wontfix
title: Closed experiment build caches remain in home snapshots after live-tree cleanup
tags:
- cluster/unclassified
- storage
- evaluation
closed: 2026-12-08
opened: 2026-11-06
severity: low
---

# BUG: Closed-run Cargo cache placement lets home snapshots retain disposable build output

## Class fit

A storage-lifecycle boundary mismatch: mutable, regenerable build caches live inside snapshot-covered experiment project copies. Live-tree cleanup removes directory entries while retained filesystem snapshots still contain the cache. This differs from losing source evidence: raw outputs, candidates, source, cost records and verified archives are intentionally preserved; compiled caches need a separately disposable lifetime.

## Symptom (Effect)

During operator-authorized cleanup, six closed project copies had24 Cargo debug cache directories removed after archive/source/process/container checks. Their directory allocated-size sum was37439565824bytes, but immediately observed filesystem free space did not increase by that amount. Root and home share a Btrfs device. Two existing home snapshots2794/2795 retain complete-workflow-action-budget-20261105, with the previously deleted workflow-0-low/project/target/debug/deps still present in both.

## Evidence

Actual `sudo btrfs filesystem du -s` on that one experiment root in each snapshot reports Total16.31GiB, Exclusive0.00B, Set shared12.60GiB. Those are the tool's extent-accounting columns, not a measurement of unique physical bytes that deleting either snapshot would free. Root listing and command logs retained in this thread. Cleanup evidence BASE=/home/marius/.cache/codescout-resident/codescout/disk-cleanup-20261106; closed-cache-result.json verifies141162 non-target regular-file/link records unchanged and four historical archive SHAs unchanged. Gate cache is a separate Btrfs subvolume and its cleanup used the existing exclusive lease.

## Root cause

Observed placement is an ordinary directory beneath the snapshotted home tree, while the gate pool already has a separate subvolume boundary. At least the inspected closed-run build cache remains referenced by two backups. Compression, sharing and concurrent machine activity also affect df; the exact contribution of each to the aggregate free-space delta was not isolated. Do not retroactively attribute older cleanup measurements to this finding.

## Workaround

Keep the backup snapshots and all important run information. Reclaim only positively disposable live caches; report actual df separately from removed directory allocation. No snapshot deletion or mutation is authorized by this finding. No change to current active experiment paths or frozen resource/cache policy.

## Resume

After the active matched cohort closes, design a generic cache-location policy that keeps run evidence backed up and regenerable Cargo targets outside snapshot retention. Register any changed warm/cold cache policy before future measurements. Existing snapshot retirement requires a separately reviewed preservation/retention decision; do not treat it as a routine cache delete.

## Triage (2026-12-08)

Historical storage incident. The subsequent disk-pressure investigation records removal of the snapshots that retained these build outputs, and both Snapper timers were disabled when checked on 2026-12-08. The broader experiment-artifact reclaim problem is tracked in [[2026-12-01-the-root-filesystem-is-96-full-again-and-no-component-owns]]. No filesystem cleanup was part of this triage.
