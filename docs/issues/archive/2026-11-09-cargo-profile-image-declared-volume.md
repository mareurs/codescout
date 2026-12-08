---
id: '83592865e19824fc'
kind: bug
status: wontfix
title: Immutable cargo profile does not override an image-declared temporary volume
tags:
- cluster/unclassified
- effort-steering
- runtime
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-09
owner: marius
severity: medium
---

# Cargo runtime image declares an extra temporary volume

## Summary

The generic cargo-v1 profile admits only source/build binds and /tmp. The existing pinned real-project image declares VOLUME /mnt_tmp, so Docker automatically creates an additional writable volume and the executor correctly refuses it. A read-only image alone does not make image-declared volumes read only.

## Class fit

Unclassified execution-adapter portability gap: a real dependency image brings an implicit mount into the runtime. Unlike source drift or insufficient host RAM, this mismatch is an explicit runtime contract failure before evidence command execution.

## Evidence

The real-source executor attempt failed with unexpected runtime mount. docker image inspect reports Config.Volumes with /mnt_tmp. Preliminary direct image controls passed offline metadata/stdx tests but did not validate the same strict mount population, so those controls did not qualify this boundary.

## Skim nested-path recurrence — 2026-11-12

Known class recurrence, not a model outcome: Skim image742c9be8... declares /testbed/mnt_tmp rather than the earlier /mnt_tmp. The strict cargo-v2 baseline-public-v1 ordinary attempt stops before compiler execution: container_profile_mismatch: container profile unexpected runtime mount; raw inspection/failure and owned cleanup retained. Source export separately shadowed that exact declared destination with a bounded read-only tmpfs and completed without anonymous volumes, but did not qualify the public/native/private runtime. No task resampled and no Skim private/model/onboarding call. Investigating generic image metadata normalization versus an explicitly registered mount role; do not broaden the validator to permit arbitrary volumes.

## Skim metadata projection component — 2026-11-12

Separate volume-free image2660681be4995b30482e1fcbddba22f9b9958575ab1b09d960c438afe0bd890d preserves the observed effective Env/Cmd/Labels/WorkingDir/platform, original image retained. Full rootfs export and an independent normalized member scan show the removed volume backing contains only testbed/mnt_tmp directory. Actual new-image canonical Git archive SHA b64e30797afae4965694347d1a78e8aa4d2b1d96629739ae9cd6f02255ca3539 equals the original byte-for-byte; owned cleanup passes/no anonymous volumes. Strict cargo-v2 control now passes profile validation and yields a complete/resource-valid exit1, so the prior mount mismatch is resolved at this boundary. New stderr stops at rustup syncing the source stable channel and attempting to write its readonly image cache, before compilation; source toolchain preparation remains open. Do not count this as model/source code failure or as full readiness.

## Root cause

cargo-v1 did not explicitly cover the image's declared scratch location. The validator must keep rejecting unknown mounts; allowing every image volume would silently introduce unbound writable inputs.

## Fix

Local uncommitted cargo-v1 now explicitly binds /mnt_tmp to build/scratch and sets TMPDIR there. Validation requires that exact writable source/destination; other unexpected mounts remain rejected. The source stays read-only, the build digest includes scratch, and no image was rebuilt.

## Tests added

Actual scratch-write regression first failed with /mnt_tmp/generated absent. Corrected actual profile control verifies its source mapping, environment and writes. V3 real-source metadata/public stdx/read-only/negative controls all produce complete, resource-valid receipts (0/0/0/101). Full protocol suite:154 pass,2 native skips.

## Resume

Local mitigation only; uncommitted, not integrated or paid-admitted. [Qualification and remaining scope](../trackers/effort-steering/reports/2026-11-09-real-project-execution-profiles.md).

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
