---
id: b5f9f8b45703e0fa
kind: bug
status: wontfix
title: Fresh Ironclaw image lacks a dependency required by the registered offline workspace check
tags:
- cluster/unclassified
- effort-steering
- evaluation-infrastructure
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-12
owner: marius
severity: medium
unverified: Only the exact public offline preparation failure is reproduced. Cache population, lockfile provenance, private/native controls and repair outcomes are not yet qualified.
---

# BUG: Registered offline workspace checks need dependencies absent from a task image

## Summary

The original-source Ironclaw ordinary compile preparation is complete/resource-valid but exits101 before compiling project code: Cargo offline resolution cannot find rcgen, required by ironclaw_host_runtime. An image/reference and canonical Git parity are insufficient readiness evidence for broader registered Cargo checks.

## Class fit

Unclassified: this is an evaluator preparation dependency-population mismatch. It differs from cache file permissions because the resolver reports an unavailable package rather than an unreadable existing source file. No existing-class causal fit has been established.

## Symptom (Effect)

Actual stderr: `error: no matching package named rcgen found`; crates.io index; required by `ironclaw_host_runtime v0.1.0 (/testbed/crates/ironclaw_host_runtime)`. This is a pre-actor environment preparation stop, not a measured model repair failure.

## Reproduction

Run the registered ordinary `cargo check --offline --workspace` through run_public_controls.py on unchanged exported source using the volume-free c0a3218f3b689265e265443c69dd67487de926fc1f897d902aad52907dbc260c image. baseline-public-v1/ordinary/result.json reports complete:true,resource_valid:true,exit_code:101.

## Environment

Task nearai__ironclaw-6724, base8e49628c6b993588dd5956ad3be2d3ac6c688dba. Owned preparation root /home/marius/.cache/codescout-resident/codescout/native-feedback-preparation-20261112/nearai__ironclaw-6724. No-network unprivileged cargo-v2 public runtime. Volume-free canonical Git archive readback is byte-identical, SHA c0e0c93b05efd12e032ba0d8bd9409ce56459d994bbd36be50711a8fa8c13a0d, cleanup complete.

## Root cause

The original canonical Cargo.lock exists, SHA8f1373fae20f7eede79b26d6ada0c895a09755cefc10f98d836549bb85dffd96, and already fixes rcgen0.14.8 with registry checksum57f6d249aad744e274e682777a50283a225a32705394ee6d5fcc01efa25e4055. The public offline resolver cannot find that package in the image cache. The total missing-dependency population remains unmeasured. No Cargo.lock update is needed or authorized by this finding.

A separate preparation-context seam is now reproduced: same canonical source in/testbed uses Rust/Cargo1.96.0(directory override), while/dependency-source uses1.90.0(default). V2cache producer's exact version guard stops before fetch. V3uses the measured installed1.96.0toolchain path for fetch-only subprocesses. Do not attribute these preparation stops to a model outcome.

## Evidence
**Next actual public stop:** V2ordinary offline check on63431edc... is complete/resource-valid/exit101. Rust dependencies now compile past the previous missing rcgen stop. The ironclaw_webui build script invokes corepack pnpm install --frozen-lockfile and tries downloading pinned pnpm11.7.0 from registry.npmjs.org, which fails with EAI_AGAIN in the intentionally no-network runtime. Original frontend package.json pins pnpm11.7.0 and pnpm-lock.yaml is present. Read main/build_frontend_dist/run_pnpm in original build.rs: frontend build is unconditional by default; SKIP_FRONTEND_BUILD changes embedded SPA behavior, so it is not applied as a casual workaround. This extends the same offline preparation dependency-closure gap to build-script tooling.

baseline-public-v1/ordinary/commands/public-ordinary/stderr and receipt.json under the preparation root; original failed control retained. The canonical source/image are not rewritten. Main producer log is .superpowers/sdd/2026-11-11-native-public-feedback-transfer/ironclaw-baseline-public-v1.log.

## Hypotheses tried

Removing empty temporary VOLUME metadata preserves Git bytes and avoids anonymous volumes, but does not provide missing Cargo registry entries. No candidate, population substitution, model call or private regrade was used.

## Fix

V3dependency-cache preparation completes with original canonical source unchanged, exact original Cargo.lock SHA8f1373fae20f7eede79b26d6ada0c895a09755cefc10f98d836549bb85dffd96 unchanged, and actual Rust/Cargo1.96.0 before/after equality. Fetch-only environment selects the concrete installed path measured from/testbed; image/config/source originals are not changed. New image63431edcd7daa8800e96a28759c18e227a4b60647a27422102aaef3e1f4b7b3b. Actual ordinary/broader offline controls remain pending, so issue stays taken.

## Tests added

Actual exact offline baseline control is the reproducer. No product-code regression test or passing correction is claimed yet.

## Workarounds

Keep this task unadmitted while preparing its original environment; retain the failed receipt and do not drop/resample the task by model outcome.

## Resume

Both original baseline Cargo scopes now pass under generic cargo-v3/default frontend, with sourceRO and declared dependency/cache state. A separate process reopens both registered-descriptor receipts and fresh absence; see report1b19850c2d811bf8 and evidence/native-feedback-preparation-20261112/ironclaw-public-cargo-v3-baseline-audit.json in the experiment folder. This diagnostic registration lacks full transitive producer bindings; do not use it for paid admission. Finish remaining descriptor path-shadow/alias tests, native/readiness/lifecycle/artifact/paid readers, final source-frozen reference controls, single Ironclaw onboarding and protected original-label private controls. No frontend skip or efficacy claim.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
