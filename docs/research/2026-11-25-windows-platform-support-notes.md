---
id: '52451519052d207c'
kind: research
status: reference
title: Windows Platform Support — notes
owners:
- marius
tags:
- windows
- platform
- vdi
- portability
- ci
topic: windows
---

# Windows Platform Support — notes

The scope, rules and background of codescout's Windows support. It was the tracker `windows-platform-support`, which moved into the box `windows` on 2026-11-25. Each issue is an entry of that box (`codescout box windows list --all`), and an entry titled `WIN-N: …` is the issue that the sections below call `WIN-N`. A new issue is a box entry, not a section here.

## Scope & boundary

- **Belongs here:** any Windows-specific defect, portability gap, build/install
  quirk, or platform-gated-code decision — as a one-line WIN-N row pointing at
  the bug file or commit that holds the detail.
- **Does NOT belong here:** full incident detail (→ `docs/issues/<date>-<slug>.md`),
  the scoped narrative of one work stream (→ `docs/trackers/<topic>-session-log.md`),
  or design docs (→ `docs/superpowers/specs|plans/`).
- **Largest contributor:** the VDI reliability work stream (spec + plan +
  session-log under Relationships); its bug files are indexed here as WIN-N rows.

## Status legend

| status | meaning |
|---|---|
| `fixed` | root cause addressed + verified (on `experiments` unless noted) |
| `mitigated` | workaround in place; root cause not fully addressed |
| `open` | known, unaddressed |
| `deferred` | scoped out to its own spec/plan with a re-open trigger |
| `wontfix` | intentionally not fixing |

## Areas

- **process-spawn** — child-process creation/kill under EDR (the core VDI hazard).
- **lsp** — language-server binary resolution + spawn.
- **platform-gated** — code/deps that are Unix-only and must be `cfg(unix)`-gated.
- **path-handling** — canonicalization, 8.3 short names, verbatim `\\?\`, HOME/USERPROFILE.
- **build-install** — building / reloading the live binary on Windows.
- **test-portability** — unit/integration tests that bake in Unix assumptions.
- **companion** — codescout-companion plugin (cross-repo) surfaced on Windows.
- **retrieval-stack** — embedding / semantic-search stack choices on Windows.
- **ci** — the Windows CI lanes (MSVC on `windows-latest`, windows-gnu cross under wine).
- **tooling** — third-party dev tooling on the Windows host (language servers, shims).

## Currently stable on Windows

What works now (post the VDI reliability stream, on `experiments`):

- `cargo build` (lib + bin) compiles clean.
- `run_command` foreground / background / interactive — no hangs, correct
  quoting, `stdin=null` default; all spawns route through
  `platform::shell_command_configured`.
- Process kill/liveness via Win32 (no `taskkill`/`tasklist` spawn).
- Git operations (libgit2 — never shells out, so immune to the spawn hazard).
- LSP binary resolution probes `.cmd`/`.exe`/`.bat` on PATH.

## Open items / next steps

The Issue index holds each row's state; these are the rows not `fixed`.

- **Open:** WIN-18 (EDR quarantines freshly built unsigned binaries), WIN-27 (pre-existing
  failures in the wine suite), WIN-35 (Python LSP unusable on the Windows host).
- **Deferred:** WIN-5 — LSP spawn timeout under EDR; needs a `spawn_blocking` spec before
  implementation.
- **Mitigated:** WIN-8, WIN-10, WIN-13, WIN-16, WIN-22, WIN-30, WIN-36, WIN-37.

**Known minor gaps, not filed (low/info):** (1) `process_alive` uses `GetExitCodeProcess ==
STILL_ACTIVE(259)` (`src/platform/windows.rs`) — ambiguous if a child genuinely exits with code
259; `WaitForSingleObject(h,0)` is more robust. (2) No Windows process-*tree* kill —
`terminate_process` kills only the cmd.exe PID (relates to deferred WIN-5). (3) `is_denied`
comparison stays case-sensitive — a non-canonicalized input with case variation could slip past on
a case-insensitive Windows FS.

**Verification loops.** Off the VDI, `scripts/build-windows.sh` cross-compiles the
`x86_64-pc-windows-gnu` binary with MinGW-w64 and runs its tests under wine; CI runs the same lane
(`windows-gnu` job in `.github/workflows/ci.yml`) next to `cargo test` on `windows-latest` (MSVC).
wine validates logic, not EDR — the VDI stays the EDR-realism gate.

**Embeddings under EDR (WIN-22).** A `local-embed*` build downloads an unsigned
`onnxruntime.dll`, which CrowdStrike quarantines on write, so semantic search drops to the lexical
fallback. On the VDI use the default build plus a remote `[embeddings].url` and reindex. Runbook:
[`configuration/embeddings-edr-windows.md`](../manual/src/configuration/embeddings-edr-windows.md).
## Relationships

- Spec: `docs/superpowers/specs/2026-06-08-vdi-reliability-hardening-design.md`
- Plan: `docs/superpowers/plans/2026-06-08-vdi-reliability-hardening.md`
- Session log: `docs/trackers/archive/vdi-reliability-session-log.md`
- Bug files, all archived (fixes verified):
  `docs/issues/archive/2026-06-06-windows-lsp-binary-hardcoded-cmd-extension.md`,
  `docs/issues/archive/2026-06-08-windows-run-command-child-process-hang.md`,
  `docs/issues/archive/2026-06-09-windows-test-suite-preexisting-failures.md`
- Archived CI-Windows bugs: `docs/issues/archive/2026-05-24-ci-windows-*.md`

## History

The dated change log of this tracker is in git: `git log -p -- docs/trackers/windows-platform-support.md`.
