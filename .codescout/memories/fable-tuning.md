# Fable tuning work stream

Recovering "early-`claude-fable-5`" quality in codescout via prompts/tools/trackers. Ran 2026-07-07 (2 sessions) + 2026-07-10 continuation. **High-priority backlog complete; single-turn inspection has hit ceiling — every probe returns "fable fine locally."**

Trackers (docs/trackers/fable-tuning-*.md — query via `codescout call doc '{"action":"find","filter":{"tags":{"contains":"fable"}}}'`, never raw read):
- index    `1b9ce66a1d84c9a1` — start here; § Session passover has full state
- findings `a54abaec32f18717` — FND-1..18
- tasks    `e5cf7e07989cf3d8` — FT-N with closure notes (renamed from T-N in `d3282868`; the prefix collided with two other ledgers)
- research `823096ae1791fbe9` — sources + local-trace evidence

Headline (all point one way — parity, not degradation):
- Silent Opus fallback REFUTED locally (FND-14, full-corpus JSONL).
- Anti-tidying snippet NOT shipped — base arm 10/10 surgical at ceiling (FND-16/A-14).
- Foot-gun sweep CLEAN (FND-15/A-13); CLAUDE.md diet HELD (A-2).
- **FND-17 (self-reflection lane, 2026-07-10):** bucket traces by `served_model`; local agent tool-use shows NO fable degradation — engagement parity (fable 83% tool_use / 15.5% end_turn vs opus 82%/9.6%), codescout tool discipline intact in a clean 62-call fable window (0 native Bash). Cohort thin (2 sessions, 89 calls).
- **FND-18 (FT-6 latent-directive decay):** fable held a once-stated formatting rule across 5 filler turns, 2/2 on scenario `F-nr-far` — anti-decay snippet NOT shipped, per the pre-registered rule. Extends the FND-16 ceiling along the turn axis. Still UNTESTED: autonomous multi-step task quality (the `anthropic_mcp` `max_turns` adapter).

Observability (the standing guard):
- llm-proxy logs requested vs served model per call (llm-proxy:678778c).
- `lf.py mismatches [--check]` — `--check` adds exit-code contract (exit 2 on mismatch).
- **Standing watch LIVE: `llm-mismatch-watch.timer` (systemd --user, daily) runs `lf.py mismatches --check`; a reroute leaves the oneshot in `failed` state = the alert. Shipped llm-proxy:481b31e, verified both paths. `systemctl --user status llm-mismatch-watch.service` to check.**

Durable method: subtract-and-measure protocol (P-1..P-8, `docs/research/2026-11-25-prompt-hamsa-protocol.md`; the audits are the box `prompt-hamsa`; README § Measure before shipping; Hamsa SKILL.md H12). New prompt-surface changes enter via the protocol (base-arm-first, pre-registered decision rule), NOT new fable tasks.

Open: FT-3..FT-6 (medium, priors weakened by FND-16/17; FT-6's scripted-history decay facet was run as FND-18 and held; the FT-6 row stays `open` only for the one untested regime, autonomous multi-step quality, and its note says so since 2026-10-20. The harness for that regime already exists in prompt-tdd, so it is scenario authoring, not harness work). FT-10 (cc.py --config-dir) — root cause + a second path-encoding bug filed in the llm-proxy repo as `llm-proxy:docs/issues/2026-07-10-ccpy-config-dir-hardcoded-and-path-encoding.md` (llm-proxy:40f1645) — cross-repo, does not resolve from here.
