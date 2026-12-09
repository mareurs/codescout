---
kind: entry
status: done
title: Boot-time systemd unit's clean environment surfaced a masked .env config bug
closed: 2026-08-29
created: 2026-08-29
entry_kind: win
status_since: 2026-08-29
archived: 2026-11-30
---

## W-1 — Boot-time systemd unit's clean environment surfaced a masked .env config bug

**Observed:** 2026-08-29, immediately after adding `~/.config/systemd/user/codescout-retrieval-stack.service` (to auto-start the GPU embedder profile on login/boot) and testing it live via `systemctl --user start`.

**Pattern:** Bring up infrastructure via the exact mechanism that will run it in production (a clean systemd unit environment), not by re-running the same manual shell command that has been "working" all session — an interactive shell's accumulated ambient environment variables can silently paper over a real config bug that a clean environment immediately exposes.

**Counterfactual:** Without testing through the actual unit (vs. just trusting my earlier manual `docker compose --profile gpu up -d dense-gpu` success), the project-root `.env`'s stale `CODESCOUT_MODEL_DIR=/home/marius/models` would have stayed invisible indefinitely — every interactive debugging session this machine has ever had was shielded by an ambient `CODESCOUT_MODEL_DIR=./models` export that happens to override `.env` (Docker Compose precedence: process env > `.env` file > inline default). The bug would have first bitten in some future genuinely-clean context (CI, a fresh terminal, another machine, or exactly this systemd unit on the very first real reboot after enabling it) — at a moment with far less context loaded than right now, likely reading as a fresh, confusing GPU/VRAM-looking crash-loop (dense-gpu AND reranker-gpu both failing simultaneously) rather than the one-line fix it actually was.

**Confirming data points:**
1. This session (2026-08-29) — `dense-gpu`/`reranker-gpu` crash-looped only via the systemd unit path, not via my earlier manual restart, and the root cause (`docs/issues/archive/2026-08-29-stale-model-dir-env-masked-by-shell.md`) was found and fixed within minutes once the clean-env log evidence was read directly (`No such file or directory` + an empty root-owned host directory with a matching mtime) rather than re-guessing a resource-contention story.
2. Pending: any future "add automation for X" task on this machine that previously only ran interactively.

**Impact:** high — this was a real, previously-invisible defect in a live config file that would have blocked the exact automation just built, on its very first real trigger (next reboot), with no advance warning.

**Promote-when:** A second instance of "testing new automation via its real invocation path (not a manual shell re-run) surfaces a bug that manual testing had been silently masking." At 2 datapoints, promote to CLAUDE.md / the reconnaissance skill: "When adding a boot/CI/cron-triggered automation for an existing manual workflow, test it via that exact clean-environment mechanism before declaring it done — a manual shell re-run inherits ambient state the automation will not have."

**Status:** validated — single datapoint, drift caught and fixed before the unit's first real unattended boot.

**Valid:** dated 2026-08-29

One confirmed datapoint; promote-when threshold (2 datapoints) not yet reached.

**Rests on:** `docs/issues/archive/2026-08-29-stale-model-dir-env-masked-by-shell.md` — the bug file this win's counterfactual is built on.

**Index row:** | W-1 | 2026-08-29 | high | test-via-real-invocation-path | .env's stale CODESCOUT_MODEL_DIR would have stayed masked indefinitely, first breaking on the unit's own first real boot | validated |
