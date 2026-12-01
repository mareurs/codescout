---
id: '76f98b5155bc7a84'
kind: bug
status: mitigated
title: Floating source Rust toolchain triggers writes in readonly offline task image
tags:
- cluster/unclassified
- effort-steering
- toolchain
topic: effort-steering
closed: 2026-11-12
no_fix_commit: Image-scoped ENV-only preparation; original source and images retained, no host/global Rust config or frozen grader source changed.
opened: 2026-11-12
owner: marius
severity: medium
unverified: CLEARED 2026-11-12. Both actual unchanged strict public compile commands close successfully on the derived readable image using cached rustc/cargo1.95. Final source/native/private qualification remains in the active experiment plan.
---

# BUG: Floating toolchain selection tries to mutate an immutable task image

## Summary

Skim canonical rust-toolchain.toml selects channel stable and requests rust-analyzer. The first source-aligned strict public control after volume normalization is complete/resource-valid but exits1 before Rust compilation: rustup syncs stable and cannot create a temp file under the readonly /usr/local/rustup/tmp. This is a toolchain preparation error, not a model or source code repair failure.

## Class fit

Unclassified offline prerequisite/configuration mismatch: an immutable runtime is asked to resolve a floating toolchain/component during evidence execution. This differs from a linker crash or bad candidate: no compiler/test status is emitted, and the failure concerns writing the image toolchain cache.

## Symptom (Effect)

Source public compile readiness remains unqualified for the second frozen candidate. Do not resample around the failure or count it as experimental task accuracy.

## Reproduction

Source skim-rs__skim-1044 at canonical e531182a2bf132d3d2aa085a7557580f76ecc578, volume-free derived image2660681be4995b30482e1fcbddba22f9b9958575ab1b09d960c438afe0bd890d, strict unchanged cargo-v2 ordinary cargo check --offline --workspace. rust-toolchain.toml has channel stable/profile default/components rust-analyzer; Cargo package requires Rust1.91.

## Environment

native-feedback-preparation-20261112/skim-rs__skim-1044/baseline-public-v2. No anonymous mounts, public source remains immutable. Image label RUST_VERSION=1.90.0 is not treated as actual compiler version.

## Root cause

Actual stable cache has rustc1.95.0(59807616e,2026-04-14), Cargo and standard library, but no rust-analyzer/rustfmt components. The source rust-toolchain.toml requests floating stable plus rust-analyzer, so the proxy tries to refresh/install while the image is read only/offline. Separate default1.90.0 is below the source's Rust1.91 requirement and must not substitute for stable. Direct cached compiler probes are successful; image-scoped absolute RUSTUP_TOOLCHAIN selection is being tested to bypass floating/component auto-install while reusing the frozen native rust-analyzer runtime.

## Evidence

ordinary/commands/public-ordinary/stderr: info syncing channel updates for stable-x86_64-unknown-linux-gnu; error could not create temp file /usr/local/rustup/tmp/... Read-only file system(os error30). Recorded command receipt complete/resource_valid/exit1. Actual rustup list prints stable and1.90.0(default), but also syncs; direct compiler binaries must establish usable versions independently.

## Hypotheses tried

The prior unexpected mount failure is resolved separately by a source/config-preserving image projection, whose canonical Git archive is byte-equal. This new stop is not relabeled as the old volume error.

## Fix

Separate ENV-only derived image9db77a613aa41f0aace5373b4c4682e6700b608c6715d2582c12a282683593c7 binds RUSTUP_TOOLCHAIN to the already cached absolute stable toolchain path. Actual readonly UID1000 proxy canaries return rustc1.95.0 and cargo1.95.0 with0stderr, equal to the direct cached-version probe. Rootfs layer list is identical to the volume-free parent; every other effective Config field is unchanged. Source rust-toolchain.toml remains untouched, no component downloaded or host/global Rust configuration changed. Both exact strict public scopes are now replaying; actual compilation readiness remains unclaimed until receipts close.

## Tests added

Retained original actual rustup readonly-write failure and direct compiler/component census. Corrected absolute-path environment succeeds in readonly UID1000 proxy rustc/cargo invocations before and after ENV-only image build; filesystem-layer equality and non-target Config parity pass. Actual ordinary/broader public checks running; final private/native controls pending.

## Workarounds

Paid admission stays closed; no Skim onboarding has been repeated or started yet.

## Resume

Both exact public scopes now complete/resource-valid/exit0 in Skim baseline-public-v4 on the readable derived imaged6e877bb..., with source unchanged and owned cleanup. ENV-only parent pin has identical filesystem layers to its source; no source rust-toolchain.toml rewrite, component download or host/global Rust config. Skim native common preparation is starting its one onboarding call. Actual installed compiler is1.95.0, not the image's stale1.90.0label. Its original private nextest is0.9.133 and JUnit-report based; report-stream compatibility/control preparation remains separate and must be frozen/tested before private reference controls or payment.
