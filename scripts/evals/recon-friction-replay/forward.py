#!/usr/bin/env python3
"""The Haiku forward test of semantic search: per-run funnel from a stream transcript, plan guard, runner.

Design: docs/superpowers/specs/2026-12-14-haiku-forward-test-design.md
"""
import importlib.util
import json
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent


def _replay():
    spec = importlib.util.spec_from_file_location("recon_friction_replay", HERE / "replay.py")
    mod = importlib.util.module_from_spec(spec)
    sys.modules.setdefault(spec.name, mod)
    spec.loader.exec_module(mod)
    return mod


replay = _replay()


def _text(content) -> str:
    if isinstance(content, str):
        return content
    return "\n".join(c.get("text", "") for c in content if isinstance(c, dict)) if isinstance(content, list) else ""


def funnel(stream: Path, truth: str) -> dict:
    """Four steps of one run, read from tool calls: searched, truth in a search result (a buffer read of a
    search envelope counts), truth read after a tool first returned it, final text names the truth."""
    uses: dict[str, tuple[str, dict]] = {}
    handles: set[str] = set()
    out = {"searched": False, "truth_in_results": False, "truth_read_after": False, "reported": False,
           "error": True, "usd": 0.0, "turns": 0}
    seen = False
    final = None
    for line in Path(stream).read_text(encoding="utf-8", errors="ignore").splitlines():
        try:
            ev = json.loads(line)
        except ValueError:
            continue
        if ev.get("type") == "result":
            final = ev
            continue
        content = (ev.get("message") or {}).get("content")
        if not isinstance(content, list):
            continue
        for item in content:
            if not isinstance(item, dict):
                continue
            if item.get("type") == "tool_use":
                name, inp = item.get("name", ""), item.get("input") or {}
                uses[item["id"]] = (name, inp)
                if replay.classify_call(name, inp) == "semantic":
                    out["searched"] = True
                if seen and name.split("__")[-1] == "read_file" and inp.get("path") == truth:
                    out["truth_read_after"] = True
            elif item.get("type") == "tool_result":
                name, inp = uses.get(item.get("tool_use_id"), ("", {}))
                text = _text(item.get("content"))
                from_search = replay.classify_call(name, inp) == "semantic" or inp.get("path") in handles
                if from_search:
                    m = re.search(r'"output_id"\s*:\s*"([^"]+)"', text)
                    if m:
                        handles.add(m.group(1))
                if truth in text:
                    seen = True
                    out["truth_in_results"] = out["truth_in_results"] or from_search
    if final is not None:
        out.update(error=bool(final.get("is_error")), usd=final.get("total_cost_usd", 0.0),
                   turns=final.get("num_turns", 0), reported=truth in (final.get("result") or ""))
    else:
        out.update(searched=False, truth_in_results=False, truth_read_after=False, reported=False)
    return out


def plan_leaks(plan: str, truth: str) -> list[str]:
    """What of the truth file a plan gives away: its full path, or its basename as a whole word."""
    leaks = []
    if truth in plan:
        leaks.append("path")
    elif re.search(r"(?<![\w.-])" + re.escape(Path(truth).name) + r"(?![\w-])", plan):
        leaks.append("basename")
    return leaks


def case_sha(repo: Path, friction_file: Path) -> str:
    """Last commit of `experiments` strictly before the commit that first added the friction file."""
    def git(*a: str) -> str:
        return subprocess.run(["git", "-C", str(repo), *a], check=True, capture_output=True, text=True).stdout.strip()

    rel = str(Path(friction_file).resolve().relative_to(Path(repo).resolve()))
    added = git("log", "--diff-filter=A", "--format=%ct", "--", rel).splitlines()[-1]
    return git("rev-list", "-1", f"--before={int(added) - 1}", "experiments")
