#!/usr/bin/env python3
"""Extract every semantic_search call from Claude Code transcripts, with context.

Pipeline (2026-11-26, see the horizon entry `runtime/skills`):
  1. python3 -I extract.py <out_dir>        -> <out_dir>/calls.jsonl  (136 calls on 2026-11-26)
  2. Add id, n_results, n_archive, archive_paths, mode_eff to each call; sort by (file, line);
     split into shards of 17 calls, grouped by transcript.
  3. One haiku agent per shard, briefed with brief.txt; each writes out_<k>.json.
  4. Merge into classified.jsonl (metadata and verdicts only), then: python3 -I aggregate.py classified.jsonl

calls.jsonl and the shards hold raw transcript text (user messages, agent replies), so they are
not kept in the repository. classified.jsonl is the durable result.
Traps met: the same session copied into two profiles (dedupe by file name + line); an agent
verdict needs a spot-check against the raw transcript.

Output: one JSON object per call, into <out_dir>/calls.jsonl (all) -- sharding is a later step.
Each record: profile, session, file, line, ts, input, result_paths, result_total,
result_is_error, pre_user, pre_assistant, post (next tool calls + assistant text).
"""
import glob, json, os, re, sys

OUT = sys.argv[1]
PROFILES = ["~/.claude", "~/.claude-sdd", "~/.claude-kat", "~/.claude-stef"]
PROJ = "projects/-home-marius-work-claude-codescout"
TOOL = re.compile(r'semantic_search')


def text_of(content, limit):
    if isinstance(content, str):
        return content[:limit]
    out = []
    for c in content or []:
        if isinstance(c, dict) and c.get("type") == "text":
            out.append(c.get("text", ""))
    return "\n".join(out)[:limit]


def parse(line):
    try:
        return json.loads(line)
    except Exception:
        return None


def result_kind(raw):
    """results | empty | buffered | rejected | refused-or-error.

    `buffered`: the result passed the inline budget, so the transcript holds only an
    `output_id` envelope and its paths are NOT visible (any count of paths is a lower bound).
    `refused-or-error` covers a refusal (limit 0, empty query, detail_level) and an error text.
    """
    s = raw.replace("\n", "")
    if '"output_id"' in s:
        return "buffered"
    if '"results": []' in s or '"results":[]' in s:
        return "empty"
    if '"file_path"' in s:
        return "results"
    if "doesn't want to proceed" in s:
        return "rejected"
    return "refused-or-error"


def result_info(rec, tid):
    """Return (paths, total, is_error, raw_len) when rec holds the tool_result for tid."""
    msg = rec.get("message") or {}
    content = msg.get("content")
    if not isinstance(content, list):
        return None
    for c in content:
        if isinstance(c, dict) and c.get("type") == "tool_result" and c.get("tool_use_id") == tid:
            body = c.get("content")
            raw = body if isinstance(body, str) else "\n".join(
                x.get("text", "") for x in body if isinstance(x, dict)) if isinstance(body, list) else ""
            paths = re.findall(r'"file_path":\s*"([^"]+)"', raw)
            m = re.search(r'"total":\s*(\d+)', raw)
            return paths, int(m.group(1)) if m else None, bool(c.get("is_error")), result_kind(raw)
    return None


calls = 0
with open(os.path.join(OUT, "calls.jsonl"), "w") as out:
    for prof in PROFILES:
        base = os.path.join(os.path.expanduser(prof), PROJ)
        files = [f for f in glob.glob(base + "/**/*.jsonl", recursive=True) if "/tool-results/" not in f]
        for f in sorted(files):
            try:
                with open(f, errors="replace") as fh:
                    lines = fh.readlines()
            except Exception:
                continue
            idx = [i for i, l in enumerate(lines) if '"type":"tool_use"' in l.replace('": "', '":"') and TOOL.search(l)]
            for i in idx:
                rec = parse(lines[i])
                if not rec:
                    continue
                msg = rec.get("message") or {}
                content = msg.get("content")
                if not isinstance(content, list):
                    continue
                for c in content:
                    if not (isinstance(c, dict) and c.get("type") == "tool_use" and str(c.get("name", "")).endswith("semantic_search")):
                        continue
                    tid = c.get("id")
                    r = {"profile": prof, "file": f.replace(os.path.expanduser("~"), "~"), "line": i,
                         "ts": rec.get("timestamp"), "sidechain": rec.get("isSidechain"), "input": c.get("input"),
                         "result_paths": None, "result_total": None, "result_is_error": None, "result_kind": "no-result",
                         "pre_user": "", "pre_assistant": "", "post": []}
                    # preceding context: nearest user text and assistant text before the call
                    for j in range(i - 1, max(i - 40, -1), -1):
                        p = parse(lines[j]) if len(lines[j]) < 400000 else None
                        if not p:
                            continue
                        pm = p.get("message") or {}
                        role = pm.get("role")
                        t = text_of(pm.get("content"), 700)
                        if role == "assistant" and not r["pre_assistant"] and t.strip():
                            r["pre_assistant"] = t
                        if role == "user" and not r["pre_user"] and t.strip() and not (isinstance(pm.get("content"), list) and any(isinstance(x, dict) and x.get("type") == "tool_result" for x in pm["content"])):
                            r["pre_user"] = t
                        if r["pre_assistant"] and r["pre_user"]:
                            break
                    # result + following steps
                    nxt = 0
                    for j in range(i + 1, min(i + 25, len(lines))):
                        if len(lines[j]) > 4_000_000:
                            continue
                        p = parse(lines[j])
                        if not p:
                            continue
                        ri = result_info(p, tid)
                        if ri and r["result_paths"] is None:
                            r["result_paths"], r["result_total"], r["result_is_error"], r["result_kind"] = ri
                            continue
                        pm = p.get("message") or {}
                        if pm.get("role") == "assistant" and nxt < 4 and isinstance(pm.get("content"), list):
                            for x in pm["content"]:
                                if x.get("type") == "text" and x.get("text", "").strip():
                                    r["post"].append({"say": x["text"][:500]})
                                elif x.get("type") == "tool_use":
                                    inp = json.dumps(x.get("input"))[:300]
                                    r["post"].append({"tool": x.get("name"), "input": inp})
                            nxt += 1
                    out.write(json.dumps(r) + "\n")
                    calls += 1
print("calls", calls)
