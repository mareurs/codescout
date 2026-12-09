"""Grade the pin A/B from Claude Code's own subagent transcripts (the ground truth).

Per run: the subagent's tool calls in order, its model requests, its input tokens, and the
answer it handed back with SubagentHandback.
"""
import glob
import json
import re
import sys
from collections import defaultdict

S = "/home/marius/.cache/cc-tmp/claude-1000/s/012825479895/scratchpad/ab"
PROJ = "/home/marius/.claude-kat/projects/-home-marius-work-claude-codescout"
TARGET = {"mem": "mcp__codescout__memory", "tree": "mcp__codescout__tree"}


def correct(task, ans):
    if task == "mem":
        return "Primary-source findings (fetched 2026-11-04)" in ans
    return re.fullmatch(r"\D*18\D*", ans.strip()) is not None and "18" in re.findall(r"\d+", ans)


rows = []
for f in sorted(glob.glob(f"{S}/runs/*.json")):
    task, arm, variant, i = re.match(r".*/(\w+)-(\w+)-(\w+)-(\d+)\.json$", f).groups()
    sid = json.load(open(f))[-1]["session_id"]
    subs = glob.glob(f"{PROJ}/{sid}/subagents/agent-*.jsonl")
    if len(subs) != 1:
        rows.append(dict(task=task, arm=arm, variant=variant, i=i, broken=f"{len(subs)} subagent transcripts"))
        continue
    calls, msg_ids, handback, in_tok = [], set(), "", 0
    for line in open(subs[0]):
        e = json.loads(line)
        if e.get("type") != "assistant":
            continue
        m = e["message"]
        if m.get("id") not in msg_ids:
            msg_ids.add(m.get("id"))
            u = m.get("usage") or {}
            in_tok += u.get("input_tokens", 0) + u.get("cache_read_input_tokens", 0) + u.get("cache_creation_input_tokens", 0)
        for b in m.get("content") or []:
            if b.get("type") != "tool_use":
                continue
            if b["name"] == "SubagentHandback":
                handback = b["input"].get("message", "")
                continue
            n = b["name"].replace("mcp__codescout__", "cs:")
            if b["name"] == "ToolSearch":
                n += "(" + b["input"].get("query", "")[:45] + ")"
            calls.append(n)
    rows.append(dict(task=task, arm=arm, variant=variant, i=i, calls=calls, reqs=len(msg_ids), tok=in_tok,
                     reached=TARGET[task].replace("mcp__codescout__", "cs:") in calls,
                     toolsearch=any(c.startswith("ToolSearch") for c in calls),
                     ok=correct(task, handback), ans=handback[:50]))

for r in rows:
    if "broken" in r:
        print(r)
        continue
    print(f"{r['task']:4} {r['arm']:5} {r['variant']:8} #{r['i']} reqs={r['reqs']} tok={r['tok']:6d} "
          f"target={'Y' if r['reached'] else 'n'} ok={'Y' if r['ok'] else 'n'} calls={r['calls']}"
          + (f" ans={r['ans']!r}" if not r["ok"] else ""))

print("\nSUMMARY: runs, target tool reached, ToolSearch used, correct, mean subagent requests, mean subagent input tokens")
agg = defaultdict(list)
for r in rows:
    if "broken" not in r:
        agg[(r["task"], r["variant"], r["arm"])].append(r)
for k in sorted(agg):
    v = agg[k]
    n = len(v)
    print(f"  {k[0]:4} {k[1]:8} {k[2]:5} n={n} target={sum(x['reached'] for x in v)}/{n} "
          f"toolsearch={sum(x['toolsearch'] for x in v)}/{n} correct={sum(x['ok'] for x in v)}/{n} "
          f"reqs={sum(x['reqs'] for x in v) / n:.1f} tok={sum(x['tok'] for x in v) / n:,.0f}")
