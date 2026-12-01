---
id: '59194cab7289f3f8'
kind: bug
status: wontfix
title: Research gate cannot build openssl-sys against host OpenSSL4.1
tags:
- cluster/unclassified
closed: 2026-12-01
opened: 2026-11-11
owner: marius
severity: high
---

# BUG: Research gate cannot build openssl-sys against host OpenSSL4.1

## Recurrence and local readback — 2026-11-12

Research2aa6 current source142 initially reproduced the known unsupported host OpenSSL4.1 gate failure. Python/FMT passed; CLIPPY/LEAN/DEFAULT exited101. Root incorrectly repeated default-host discovery before consulting this existing issue; that failed log is retained. Source bytes were not changed.

The prior local3.5.1 prefix was reopened: all146manifest entries match exact bytes or symlink targets. A fresh C probe was compiled and reports identical3.5.1header/runtime versions. Host pkg-config still reports4.1.0. Raw current evidence is /var/tmp/native-feedback-gate-openssl-readback-20261112/result.json. New full gate uses only per-command OPENSSL_DIR/OPENSSL_STATIC0/LD_LIBRARY_PATH with the same measured prefix; no global library/config/dependency change. Gate is running; no current-source green claim yet.

## Summary

The current-source research gate fails compiling openssl-sys0.9.112. The host pkg-config reports OpenSSL4.1.0; the dependency build aborts as an unsupported version. Protocol/lifecycle/frozen evaluator suites passed before the gate. No model quality result or paid-admission success follows from those green suites.

## Class fit

Unclassified build-environment compatibility defect. A local development gate discovers a host library version outside the locked dependency's supported set. Unlike a Rust source regression, it occurs in an external dependency build script before this experiment's code is compiled.

## Symptom (Effect)

headroom-verification-v2/gate.log contains build-script failures for openssl-sys0.9.112 and the message that only OpenSSL1.1.0/1.1.1/3.x or the listed LibreSSL versions are accepted. OPENSSL_DIR/LIB_DIR/INCLUDE_DIR are unset in the actual build log. Independent `pkg-config --modversion openssl` returns4.1.0.

## Reproduction

Run the research tree gate with the recorded environment in /var/tmp/ep11-01a15/headroom-verification-v2/registration.json. Raw log remains /var/tmp/ep11-01a15/headroom-verification-v2/gate.log. Do not upgrade dependencies or alter global system libraries merely to bypass it.

## Environment

Research cf66 worktree, HEADd7236b843a231b63f39e191ee6d85b27619d75a3 plus experiment WIP. Gate uses the project's leased target pool. The earlier final-verification-v3 gate passed; that does not establish when or why the host OpenSSL discovery changed. Current gate process has not yet been observed terminal.

## Root cause

Observed immediate cause is a host-discovered unsupported library version. Installation provenance and a supported local build prefix are not yet established. This is separate from the phase transport-envelope defect7e84dd9c59e9a780.

## Evidence

Current gate raw log, pkg-config4.1.0 result. Catalog title search found no indexed OpenSSL bug; two files were unindexed, so this is not proof there is no duplicate. A first controlled probe of the minimal fixture image failed because pkg-config is absent; that probe says nothing about other image libraries.

## Fix
**Verified 2026-11-11:** Both isolated-prefix gates v3 and fresh post-test-correction v4 exited0, all5lanes passed. Fresh v4 also reran all three direct Python suites; its192before/after/current source hashes match. No host library, dependency or global setting changed. Local compatibility mitigation is measured; the default-host4.1.0incompatibility remains. Evidence: /var/tmp/ep11-01a15/headroom-verification-v4/verification.json SHA0b70d4e2d618a9f123453e29764b9688c38f9f15b2ef35c6aef2dff03301b0ab. The WIP prose below records the earlier pre-completion checkpoint.


WIP isolated environment mitigation: extracted headers and libraries from the already pinned native imageSHA256b72f902d24c0a54516e4ef242d8218805f0ea3dc1d26ac809140979ba1f51d56 (pkg-config3.5.1) into /var/tmp/ep11-01a15/gate-openssl35-v1/prefix. A compiled C probe reports identical header and runtime OpenSSL3.5.1. Host pkg-config still reports4.1.0. No global/source/dependency update. Hash manifest and raw capture are in gate-openssl35-v1/result.json. Actual gate rerun bg53 uses explicit OPENSSL_DIR/OPENSSL_STATIC0/LD_LIBRARY_PATH; completion not yet verified. Three passed Python executions are reused on exactly unchanged192source bytes, not rerun or relabeled.

## Tests added

None. Environment qualification, rather than a test mirroring a constant, is required.

## Resume
**Current15:29UTC:** Local prefix qualifies a fully green current gate; final target binding/custody remains pending. This is a local environment mitigation, not a repair to unsupported default-host OpenSSL discovery.


2026-11-11: Python suites416protocol(3skips)/108lifecycle/1392exact-evaluator passed. The local header/library pair is qualified; actual project gate under that prefix is still running (bg53), so issue remains WIP. Failed default-host gate and failed minimal-image pkg-config probe are preserved. Fresh scripted qualification bg4f is independent and continues. Paid work remains inadmissible.
