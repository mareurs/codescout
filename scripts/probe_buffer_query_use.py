#!/usr/bin/env python3
"""What do sessions do with a buffer handle after the `Reading a buffer` guide section reaches them?

Usage: python3 scripts/probe_buffer_query_use.py [DAYS]    (default 7; transcripts of the main profiles)

Per session, from the first delivery of `get_guide('progressive-disclosure') § Reading a buffer`
(a tool_result of a user line), it counts every later `read_file`, `run_command` or `grep` call
that names an `@cmd_*`, `@tool_*` or `@file_*` handle, labels the form (`json_path` shape, line
range, `grep`/`jq`/`sed` on the handle) and counts the calls whose answer was an error.

BASELINE 2026-12-14 (7 days, 23 sessions, 274 queries, text of 2,411 B per delivery): 160 line
ranges, ~71 shell commands on a handle, 8 jq, 18 `json_path` on `@tool` (8 `.key`, 8 `[N]`, 2 one
`[*]`), 0 nested `[*]`, 0 negative index, 0 `["key"]`, 0 filter or slice; 5 errors (1.8%), none
about the path grammar.

WHAT IT DOES NOT SHOW. A call is not a need: a model that does not know a form does not try it, so
zero uses of `[-N:]` does not prove the grammar line useless. There is no control group: every
session gets the section. The transcripts are the sessions of this repository, run by people who
know the handles. The residual that cites this script sets the threshold that a trim must hold.
"""
import json, re, sys, glob, os, time, collections

DAYS = float(sys.argv[1]) if len(sys.argv) > 1 else 7
cut = time.time() - DAYS * 86400
files = []
for d in ["~/.claude", "~/.claude-kat", "~/.claude-stef", "~/.claude-albert", "~/.claude-sdd"]:
    files += glob.glob(os.path.expanduser(d) + "/projects/-home-marius-work-claude-codescout/*.jsonl")
files = [f for f in files if os.path.getmtime(f) >= cut]

MARK = "auto-injected get_guide('progressive-disclosure') § Reading a buffer"
REF = re.compile(r"@(cmd|tool|file)_[0-9a-f]+")
sessions = 0
shape = collections.Counter(); err = collections.Counter(); ex_err = []
seen = set()

def flat(c):
    if isinstance(c, str): return c
    if isinstance(c, list): return "".join(x.get("text", "") for x in c if isinstance(x, dict))
    return ""

def classify(name, inp):
    """Return a label for a buffer query, or None when the call does not touch a buffer handle."""
    if name == "mcp__codescout__read_file":
        p = str(inp.get("path", ""))
        m = REF.match(p)
        if not m: return None
        kind = m.group(1)
        jp = inp.get("json_path")
        if jp:
            tags = []
            if jp.count("[*]") >= 2: tags.append("nested[*]")
            elif "[*]" in jp: tags.append("one[*]")
            if re.search(r"\[-\d+(:)?\]", jp): tags.append("neg-index")
            if re.search(r"\[\d+\]", jp): tags.append("[N]")
            if re.search(r"\[\"", jp): tags.append('["key"]')
            if re.search(r"\[\?|\[\d*:\d*\]", jp) and "[-" not in jp: tags.append("UNSUPPORTED(filter/slice)")
            if not tags: tags.append("plain .key")
            return "read_file@%s json_path %s" % (kind, "+".join(tags))
        if "start_line" in inp or "end_line" in inp or "offset" in inp:
            return "read_file@%s lines" % kind
        return "read_file@%s whole" % kind
    if name == "mcp__codescout__run_command":
        c = str(inp.get("command", ""))
        m = REF.search(c)
        if not m: return None
        first = c.strip().split()[0] if c.strip() else ""
        for tool in ("grep", "jq", "head", "tail", "wc", "sed", "awk", "sort", "cut"):
            if re.match(r"^" + tool + r"\b", c.strip()): return "run_command %s @%s" % (tool, m.group(1))
        return "run_command other @%s" % m.group(1)
    if name == "mcp__codescout__grep":
        if REF.search(str(inp.get("path", ""))): return "grep tool on @ref"
    return None

pending = {}
for f in files:
    delivered = False; counted = False; pending.clear()
    with open(f, errors="replace") as fh:
        for line in fh:
            if (not delivered) and MARK in line and '"type":"user"' in line and '"tool_result"' in line:
                delivered = True; continue
            if not delivered: continue
            if '"tool_use"' in line and '"type":"assistant"' in line:
                try: m = json.loads(line)
                except Exception: continue
                for b in (m.get("message") or {}).get("content") or []:
                    if isinstance(b, dict) and b.get("type") == "tool_use" and b["id"] not in seen:
                        lab = classify(b.get("name", ""), b.get("input") or {})
                        if lab:
                            seen.add(b["id"]); shape[lab] += 1; pending[b["id"]] = lab
                            if not counted: sessions += 1; counted = True
            elif '"tool_result"' in line and '"type":"user"' in line and pending:
                try: m = json.loads(line)
                except Exception: continue
                for b in (m.get("message") or {}).get("content") or []:
                    if isinstance(b, dict) and b.get("type") == "tool_result" and b.get("tool_use_id") in pending:
                        lab = pending.pop(b["tool_use_id"]); t = flat(b.get("content"))
                        if re.search(r'"ok":\s*false|"error":', t[:400]) or b.get("is_error"):
                            err[lab] += 1
                            if len(ex_err) < 6: ex_err.append((lab, t[:160].replace("\n", " ")))

print("files", len(files), "| sessions with a 'Reading a buffer' delivery and a later buffer query:", sessions)
tot = sum(shape.values()); print("buffer queries after delivery:", tot)
for lab, n in shape.most_common(20): print("  %4d  err %3d  %s" % (n, err[lab], lab))
print("errors:", sum(err.values()))
for lab, t in ex_err: print("  ERR", lab, "|", t)
