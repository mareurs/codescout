#!/usr/bin/env python3
"""Do agents read source the way law 1 teaches, and what happens to that when the law leaves the prompt?

Usage: python3 -I scripts/probe_law1_field_use.py [--since YYYY-MM-DD] [--until YYYY-MM-DD]
       (defaults: the last 14 days; the window is on the timestamp of each tool call)

It counts, in the main-session transcripts of this repository (subagent transcripts are left out),
the tool calls that read a source file, by route:

  shell    a `sed -n`, `cat`, `head`, `tail` or `awk` command over a source file, through `run_command` or Bash
  whole    `read_file` or `Read` of a source file with no line range (the form law 1 forbids)
  range    `read_file` or `Read` of a source file with a line range (the form law 1 allows)
  symbols  `symbols` calls (the form law 1 teaches)

Calls are deduplicated by `tool_use` id, because a resumed session replays its messages. A session
counts in a window when it makes at least one tool call in that window.

WHY IT EXISTS. Audit A-68 in the `prompt-hamsa` box removed law 1 from the always-served
`server_instructions` slice (marker in A-68). The proposal-layer arms of A-65, A-66 and A-67 found
the law does not change what a plain agent does there; this probe reads the field. Compare a window
before the marker with a window after the release that carries it. The shell-read change of
`8ba5da906` (a shell read of source now delivers anchored context) ships in the same release and moves
the `shell` row in the same direction: it confounds that row, so read `whole` and `symbols` first.

WHAT IT DOES NOT SHOW. A call is not a need. The sessions are those of the people who build
codescout; they know the rules by heart. A session in a worktree names the worktree path, which the
probe counts like any other path. The regex for a shell read is shallow: a source file read through
a variable or a `$(...)` is missed, and a `cat` of a file with a source extension that is not
source (a fixture) is counted. Read the numbers as a rate over many sessions, not as a call-by-call truth.
"""
import argparse, collections, datetime, glob, json, os, re

ap = argparse.ArgumentParser()
ap.add_argument("--since")
ap.add_argument("--until")
args = ap.parse_args()
now = datetime.datetime.now(datetime.timezone.utc)
until = (
    datetime.datetime.fromisoformat(args.until).replace(tzinfo=datetime.timezone.utc) + datetime.timedelta(days=1)
    if args.until
    else now
)
since = (
    datetime.datetime.fromisoformat(args.since).replace(tzinfo=datetime.timezone.utc)
    if args.since
    else now - datetime.timedelta(days=14)
)

SRC = r"\.(?:rs|py|ts|tsx|js|jsx|go|java|kt|c|cc|cpp|h|hpp|rb|sh)"
SRC_PATH = re.compile(SRC + r"$")
SHELL_SEGMENT = re.compile(r"^\s*(?:sudo\s+)?(sed\s+-n|cat|head|tail|awk)\b")
TOKEN_SRC = re.compile(r"(?:^|\s)[^\s'\"|;&<>]*" + SRC + r"(?=['\"\s]|$)")
SPLIT = re.compile(r"\|\||&&|[|;\n]")
RANGE_KEYS = ("start_line", "end_line", "offset", "limit")
SHELL_TOOLS = ("run_command", "Bash")


def shell_reads(cmd):
    for seg in SPLIT.split(cmd):
        m = SHELL_SEGMENT.match(seg)
        if m and TOKEN_SRC.search(seg):
            yield m.group(1).split()[0]


dirs = ["~/.claude", "~/.claude-kat", "~/.claude-stef", "~/.claude-albert", "~/.claude-sdd", "~/.claude-codemode"]
files = []
for d in dirs:
    files += glob.glob(os.path.expanduser(d) + "/projects/-home-marius-work-claude-codescout/*.jsonl")

# A transcript last written before the window holds no call of the window: skip it unread.
files = [f for f in files if datetime.datetime.fromtimestamp(os.path.getmtime(f), datetime.timezone.utc) >= since]

seen = set()
calls = collections.Counter()
sessions = collections.defaultdict(set)
active = set()
for f in files:
    for line in open(f, errors="replace"):
        try:
            m = json.loads(line)
        except ValueError:
            continue
        ts = m.get("timestamp")
        if not ts:
            continue
        try:
            when = datetime.datetime.fromisoformat(ts.replace("Z", "+00:00"))
        except ValueError:
            continue
        if not (since <= when < until):
            continue
        content = (m.get("message") or {}).get("content")
        if not isinstance(content, list):
            continue
        for b in content:
            if not isinstance(b, dict) or b.get("type") != "tool_use" or b["id"] in seen:
                continue
            seen.add(b["id"])
            active.add(f)
            name = b.get("name", "").split("__")[-1]
            inp = b.get("input") or {}
            kind = None
            if name in SHELL_TOOLS:
                for verb in shell_reads(str(inp.get("command", ""))):
                    calls["shell"] += 1
                    sessions["shell"].add(f)
                    if verb == "sed":
                        calls["shell: sed -n"] += 1
                        sessions["shell: sed -n"].add(f)
            elif name in ("read_file", "Read"):
                p = str(inp.get("path") or inp.get("file_path") or "")
                if SRC_PATH.search(p):
                    kind = "range" if any(k in inp for k in RANGE_KEYS) else "whole"
            elif name == "symbols":
                kind = "symbols"
            if kind:
                calls[kind] += 1
                sessions[kind].add(f)

n = len(active)
print(f"window: {since:%Y-%m-%d} .. {(until - datetime.timedelta(days=1) if args.until else now):%Y-%m-%d}   main sessions with a tool call: {n}")
total = sum(calls[k] for k in ("shell", "whole", "range", "symbols"))
print(f"{'route':16} {'calls':>7} {'sessions':>9} {'sessions %':>11} {'share of calls':>15}")
for k in ["shell", "shell: sed -n", "whole", "range", "symbols"]:
    pct = 100 * len(sessions[k]) / n if n else 0
    share = f"{100 * calls[k] / total:14.1f}%" if total and ":" not in k else f"{'':>15}"
    print(f"{k:16} {calls[k]:7d} {len(sessions[k]):9d} {pct:10.0f}% {share}")
print(f"source-read calls (shell + whole + range + symbols): {total}")
