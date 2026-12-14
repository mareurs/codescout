---
kind: entry
status: dropped
title: Fable tuning work stream
closed: 2026-12-13
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-13
---

**Moved from the topic `fable-tuning` on 2026-12-14.**

Closed record. Goal was to recover "early-`claude-fable-5`" quality in codescout via prompts, tools and trackers. It ran 2026-07-07 to 2026-07-10. Single-turn inspection hit a ceiling: every probe returned "fable fine locally". The four trackers were archived on 2026-11-24 and are read-only history:

- `docs/trackers/archive/fable-tuning-index-2026-11-24.md`: the index and the session passover.
- `docs/trackers/archive/fable-tuning-findings.md`: FND-1..18.
- `docs/trackers/archive/fable-tuning-tasks.md`: FT-N with closure notes.
- `docs/trackers/archive/fable-tuning-research-2026-11-24.md`: sources and local-trace evidence.

Headline (all point one way: parity, not degradation):
- Silent Opus fallback REFUTED locally (FND-14, full-corpus JSONL).
- Anti-tidying snippet NOT shipped: the base arm was 10/10 surgical at ceiling (FND-16).
- Foot-gun sweep CLEAN (FND-15). CLAUDE.md diet HELD.
- FND-17: local agent tool use shows no fable degradation (fable 83% tool_use vs opus 82%). The cohort is thin (2 sessions, 89 calls).
- FND-18: fable held a once-stated formatting rule across 5 filler turns (2/2). Anti-decay snippet NOT shipped, per the pre-registered rule.
- Still UNTESTED: autonomous multi-step task quality (FT-6). The harness exists in prompt-tdd (`anthropic_mcp` adapter, `max_turns`), so it is scenario authoring only.

Standing guard: `llm-mismatch-watch.timer` (systemd `--user`, daily) runs the served-model mismatch scan from the llm-proxy repo. A reroute leaves the oneshot `llm-mismatch-watch.service` in `failed` state, and that is the alert. The timer is enabled and active (checked 2026-11-27). The llm-proxy repo is not on this machine path, so its commits (`678778c`, `481b31e`, `40f1645`) do not resolve from here.

Method: new prompt-surface changes enter through the subtract-and-measure protocol (`docs/research/2026-11-25-prompt-hamsa-protocol.md`; `src/prompts/README.md` § "Measure before shipping"; audits in the box `prompt-hamsa`). They do not enter as new fable tasks.

## Closed

Archived 2026-12-14 at the operator's word. The topic called itself a closed record (work ran 2026-07-07 to 2026-07-10) and its four trackers were archived on 2026-11-24; it had 0 reads in 30 days.
