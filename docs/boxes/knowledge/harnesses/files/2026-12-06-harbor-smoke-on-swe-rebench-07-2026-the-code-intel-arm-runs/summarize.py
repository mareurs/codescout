#!/usr/bin/env python3
"""Summarise Harbor claude-code trials: one row per trial.

    python3 -I scripts/summarize.py <job dir or jobs dir> [...]

Columns: job, task, reward, cost_usd, input/cache/output tokens, agent turns, and tool calls by
name. Tool calls are counted from Claude Code's own session log
(agent/sessions/projects/*/*.jsonl), not from Harbor's trajectory.json, so that every tool keeps
its own name; each tool_use block appears twice in that log (streamed and final), so it is counted
once per id. An exception is shown as EXC:<type> in place of the reward.
"""
import glob
import json
import os
import sys
from collections import Counter


def tool_calls(trial):
    seen, counts = set(), Counter()
    for path in glob.glob(os.path.join(trial, "agent/sessions/projects/*/*.jsonl")):
        with open(path) as fh:
            for line in fh:
                try:
                    rec = json.loads(line)
                except json.JSONDecodeError:
                    continue
                content = (rec.get("message") or {}).get("content")
                if not isinstance(content, list):
                    continue
                for block in content:
                    if isinstance(block, dict) and block.get("type") == "tool_use":
                        if block.get("id") not in seen:
                            seen.add(block.get("id"))
                            counts[block.get("name")] += 1
    return counts


def trials(root):
    if os.path.exists(os.path.join(root, "config.json")) and glob.glob(os.path.join(root, "*/result.json")):
        yield from sorted(os.path.dirname(p) for p in glob.glob(os.path.join(root, "*/result.json")))
    else:
        for job in sorted(glob.glob(os.path.join(root, "*/"))):
            yield from trials(job.rstrip("/"))


def row(trial):
    r = json.load(open(os.path.join(trial, "result.json")))
    agent = r.get("agent_result") or {}
    rewards = (r.get("verifier_result") or {}).get("rewards") or {}
    exc = r.get("exception_info") or {}
    calls = tool_calls(trial)
    cs = sum(n for name, n in calls.items() if name and name.startswith("mcp__codescout__"))
    return {
        "job": os.path.basename(os.path.dirname(trial)),
        "task": r.get("task_name") or os.path.basename(trial).rsplit("__", 1)[0],
        # An exception wins over a reward: Harbor may still run the verifier after the agent
        # failed (smoke-bare-1: NetworkConnectionError, reward 0.0), and that 0 is not a task failure.
        "reward": f"EXC:{exc['exception_type']}" if exc.get("exception_type") else rewards.get("reward", "none"),
        "cost_usd": round(agent.get("cost_usd") or 0, 4),
        "in": agent.get("n_input_tokens"), "cache": agent.get("n_cache_tokens"),
        "out": agent.get("n_output_tokens"),
        "calls": sum(calls.values()), "codescout_calls": cs,
        "tools": dict(calls.most_common()),
    }


def main():
    for root in sys.argv[1:] or ["jobs"]:
        for trial in trials(root):
            print(json.dumps(row(trial)))


if __name__ == "__main__":
    main()
