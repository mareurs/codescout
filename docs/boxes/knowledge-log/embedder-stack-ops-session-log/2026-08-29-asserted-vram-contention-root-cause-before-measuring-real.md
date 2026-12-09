---
kind: entry
status: done
title: Asserted VRAM-contention root cause before measuring; real cause was a host reboot
closed: 2026-08-29
created: 2026-08-29
entry_kind: friction
status_since: 2026-08-29
archived: 2026-11-30
---

## F-1 — Asserted VRAM-contention root cause before measuring; real cause was a host reboot

**Observed:** 2026-08-29, diagnosing why `semantic_search` failed with "dense embedder unreachable" on `127.0.0.1:48081` despite the stored Qdrant index being fully intact (`index(action="verify")` → complete, 1704/1704 files, 0 missing).

**When:** After finding `docker compose --profile gpu ps -a` showed `codescout-dense-gpu` and `codescout-sparse-gpu` both `Exited (255)` "7 hours ago" while `qdrant` and `reranker-gpu` stayed healthy, and after the user volunteered "this is the laptop not the desktop so we don't have so many resources."

**Expected (my claim):** I asserted, without measuring, that the crash was GPU-VRAM contention — three concurrent CUDA services (`dense-gpu`, `sparse-gpu`, `reranker-gpu`) overcommitting a small laptop GPU's VRAM budget — and wrote a whole "★ Insight" block presenting this as the explanation.

**Got (scouted reality):** Every measurement contradicted it. `nvidia-smi` showed a GTX 1660 Ti with 6GB total VRAM and 5.4GB free even *before* restarting anything. The actual model files are tiny (`CodeRankEmbed-Q4_K_M.gguf` = 90MB, `bge-reranker-v2-m3-Q4_K_M.gguf` = 438MB) — nowhere near a 6GB ceiling. Docker's own `.State.OOMKilled` on the still-crashed `sparse-gpu` container read `false`. No kernel OOM-killer line anywhere in `dmesg`/`journalctl -k` for the whole day. The real cause, found only after the user pushed back and asked me to measure: `journalctl --list-boots` showed the machine had rebooted multiple times that day, and `sparse-gpu`'s own `FinishedAt` (`2026-08-29T08:52:32Z`) landed within 10 seconds of a boot boundary (`08:52:22Z`) in the boot list. Both GPU containers' logs showed no shutdown/crash message at all — consistent with the whole machine going down mid-flight, not a targeted resource kill. Post-reboot, `qdrant`/`reranker-gpu` came back automatically but `dense-gpu`/`sparse-gpu` did not (unconfirmed why — never resolved, treated as out of scope for this session).

**Probable cause:** Host RAM alone (`free -h`: 1.6GB free, 5.4GB swap in use) looked like plausible corroborating evidence for a memory-pressure story, and the coincidence of "small GPU" + "laptop" + "two of four GPU containers down" was enough to write a confident narrative without running `nvidia-smi`, checking model file sizes, or checking `OOMKilled`/`journalctl --list-boots` first. This is exactly the failure CLAUDE.md's "Do not hypothesise but ALWAYS VERIFY" line exists to block, and it happened in a session working inside a project whose own memory (`gotchas`) already documents a near-identical class of mistake (trusting a plausible-sounding config/profile explanation over a runtime probe).

**Workaround:** User explicitly said "I don't think so, memory is quite low, we use small models. check, start gpu stack or measure first if you can" — the only reason the correction happened was direct pushback, not self-catch.

**Severity:** high — the wrong root cause was stated as fact, with a fabricated-sounding "Insight" box giving it false authority, in a codebase whose own operator will act on infra claims like this. Had the user not pushed back, "run bigger/fewer GPU services on the laptop" would have been the takeaway, when the actual fix (`docker compose up -d dense-gpu`, and separately, understanding why it doesn't survive a reboot) has nothing to do with sizing.

**Status:** fixed-verified — corrected in the same session once measurements were run; `dense-gpu` confirmed healthy and `semantic_search` confirmed working end-to-end afterward.

**Valid:** dated 2026-08-29

True of this machine's boot history and container state that day; the underlying "why don't dense-gpu/sparse-gpu restart automatically" question was left open.

**Rests on:** direct measurement — `nvidia-smi`, model file sizes via `ls -la models/`, `docker inspect --format '{{.State.OOMKilled}}'`, `journalctl --list-boots`, and container `FinishedAt` timestamps — not on the plausibility of the VRAM-contention story.

**Fix idea / Pointer:** Before asserting an infra root cause involving resource limits (memory, VRAM, disk), the ordering should be: measure first (`nvidia-smi`/`free -h`/`docker inspect OOMKilled`/`journalctl --list-boots`), THEN hypothesize — never the reverse, even when a plausible narrative is sitting right there (laptop vs desktop, small VRAM budget). Candidate for promotion to the reconnaissance skill's "claim about current state" bullet if this pattern recurs in a second session.

**Index row:** | F-1 | 2026-08-29 | high | infra-diagnosis | fixed-verified | Asserted VRAM-contention root cause before measuring; real cause was a host reboot |
