"""Price per run of Run 7 from the `usage` of each subagent transcript.

Usage: python3 price7.py <subagents_dir>
Prices: Claude Haiku 5.5, prompts up to 100,000 tokens, USD per million tokens
(https://platform.claude.com/docs/en/about-claude/pricing, read 2026-12-14).
A request over 100,000 prompt tokens uses the higher prices; none did in Run 7.
"""
import glob
import json
import os
import sys

LO = dict(i=0.10, w5=0.125, w1=0.20, r=0.01, o=0.50)
HI = dict(i=0.50, w5=0.625, w1=1.00, r=0.05, o=2.50)


def run_cost(path):
    seen, cost = set(), 0.0
    for line in open(path):
        try:
            d = json.loads(line)
        except ValueError:
            continue
        msg = d.get("message") or {}
        u = msg.get("usage")
        if not u or msg.get("role") != "assistant" or msg.get("id") in seen:
            continue
        seen.add(msg.get("id"))
        i, o = u.get("input_tokens") or 0, u.get("output_tokens") or 0
        cw, cr = u.get("cache_creation_input_tokens") or 0, u.get("cache_read_input_tokens") or 0
        e1 = (u.get("cache_creation") or {}).get("ephemeral_1h_input_tokens") or 0
        p = HI if i + cw + cr > 100_000 else LO
        cost += (i * p["i"] + (cw - e1) * p["w5"] + e1 * p["w1"] + cr * p["r"] + o * p["o"]) / 1e6
    return cost


per = {}
for meta in sorted(glob.glob(os.path.join(sys.argv[1], "*.meta.json"))):
    text = open(meta).read()
    if "Run7" not in text:
        continue
    arm = "H0C" if "context-miner" in text else "E"
    per.setdefault(arm, []).append(run_cost(meta.replace(".meta.json", ".jsonl")))
for arm, v in per.items():
    print(arm, len(v), "total %.4f" % sum(v), "mean %.4f" % (sum(v) / len(v)),
          "min %.4f max %.4f" % (min(v), max(v)))
