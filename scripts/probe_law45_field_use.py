#!/usr/bin/env python3
"""Do agents read and edit markdown the way laws 4 and 5 taught, and what happens when the laws leave the prompt?

Usage: python3 -I scripts/probe_law45_field_use.py [--since YYYY-MM-DD] [--until YYYY-MM-DD]
       (defaults: the last 14 days; the window is on the timestamp of each tool call)

It counts, in the transcripts of this repository (all profiles, subagent transcripts left out), the tool calls
on a `.md` path, by route, deduplicated by `tool_use` id:

  read heading     `read_file` with `heading` or `headings` (law 4)
  read bare        `read_file` with no range and no heading (the tool answers with a heading map)
  read range       `read_file` with a line range, and not `force`
  read force       `read_file` with `force=true` (raw lines, the escape of law 4)
  edit heading     `edit_file` with `heading` (law 5)
  edit old_string  `edit_file` with `old_string`
  edit edits[]     `edit_file` with `edits` and no `old_string` and no `heading` at the top level
  edit insert      `edit_file` with `insert`; outside the edit shares, as in the baseline of A-69
  native           `Read` or `Edit` of a `.md` file; `native Read` and `native Edit` are its two parts

It prints three tables: the sessions of the main checkout, those of the linked worktrees
(`.worktrees/<name>`, which have their own transcript folders), and both. A replayed call counts once,
in the main table when it is there. The rule of A-69 reads `native Read / (native Read + read_file)`.

WHY IT EXISTS. Audit A-69 in the `prompt-hamsa` box removed laws 4 and 5 from the served
`server_instructions` slice. Compare a window before the marker with a window after the release
that carries it. Read the share of `read bare` and `read range`/`read force` first: they show
whether agents open whole markdown files when the law is gone.

WHAT IT DOES NOT SHOW. A call is not a need. The sessions are those of the people who build
codescout. A `read range` or `read force` call may read 10 lines or 3,000: the probe does not
see the size. A markdown file is not always read to learn from it. A worktree outside `.worktrees/`,
a session started in a subdirectory of the main checkout or in a scratchpad, and markdown read through
the shell is not read.
"""
import argparse, collections, datetime, glob, json, os

ap = argparse.ArgumentParser()
ap.add_argument("--since")
ap.add_argument("--until")
args = ap.parse_args()
UTC = datetime.timezone.utc
now = datetime.datetime.now(UTC)
until = (
    datetime.datetime.fromisoformat(args.until).replace(tzinfo=UTC) + datetime.timedelta(days=1)
    if args.until
    else now
)
since = (
    datetime.datetime.fromisoformat(args.since).replace(tzinfo=UTC)
    if args.since
    else now - datetime.timedelta(days=14)
)
RANGE_KEYS = ("start_line", "end_line", "offset", "limit")

MAIN = "-home-marius-work-claude-codescout"
GROUPS = [("main checkout", MAIN), ("linked worktrees", MAIN + "--worktrees-*")]
PROFILES = ["~/.claude", "~/.claude-kat", "~/.claude-stef", "~/.claude-albert", "~/.claude-sdd", "~/.claude-codemode"]

# `seen` is shared and the main checkout is read first: a replayed call counts once, and there.
seen = set()


def scan(folder):
    files = []
    for d in PROFILES:
        files += sorted(glob.glob(f"{os.path.expanduser(d)}/projects/{folder}/*.jsonl"))
    files = [f for f in files if datetime.datetime.fromtimestamp(os.path.getmtime(f), UTC) >= since]
    calls = collections.Counter()
    sessions = collections.defaultdict(set)
    active = set()
    for f in files:
        for line in open(f, errors="replace"):
            if '"tool_use"' not in line:
                continue
            try:
                m = json.loads(line)
                when = datetime.datetime.fromisoformat(m["timestamp"].replace("Z", "+00:00"))
            except (ValueError, KeyError):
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
                i = b.get("input") or {}
                path = str(i.get("path") or i.get("file_path") or "")
                if not path.endswith(".md"):
                    continue
                kind = None
                if name == "read_file":
                    if i.get("heading") or i.get("headings"):
                        kind = "read heading"
                    elif i.get("force"):
                        kind = "read force"
                    elif any(k in i for k in RANGE_KEYS):
                        kind = "read range"
                    else:
                        kind = "read bare"
                elif name == "edit_file":
                    if i.get("heading"):
                        kind = "edit heading"
                    elif i.get("old_string"):
                        kind = "edit old_string"
                    elif i.get("edits"):
                        kind = "edit edits[]"
                    elif i.get("insert"):
                        kind = "edit insert"
                elif name in ("Read", "Edit"):
                    kind = "native " + name
                if kind:
                    calls[kind] += 1
                    sessions[kind].add(f)
                    if kind.startswith("native "):
                        calls["native"] += 1
                        sessions["native"].add(f)

    return calls, sessions, active


def report(name, calls, sessions, active):
    n = len(active)
    reads = sum(calls[k] for k in ("read heading", "read bare", "read range", "read force"))
    edits = sum(calls[k] for k in ("edit heading", "edit old_string", "edit edits[]"))
    print(f"\n== {name} ==   sessions with a tool call: {n}")
    print(f"{'route':16} {'calls':>7} {'sessions':>9} {'share':>8}")
    for k in ["read heading", "read bare", "read range", "read force", "edit heading", "edit old_string", "edit edits[]",
              "edit insert", "native", "native Read", "native Edit"]:
        base = reads if k.startswith("read") else edits if k.startswith("edit") and k != "edit insert" else 0
        share = f"{100 * calls[k] / base:7.1f}%" if base else f"{'':>8}"
        print(f"{k:16} {calls[k]:7d} {len(sessions[k]):9d} {share}")
    print(f"markdown reads (read_file): {reads}; markdown edits (edit_file): {edits}")
    for label, native in (("native Read / (native Read + read_file)", calls["native Read"]),
                          ("native (Read + Edit) / (native + read_file)", calls["native"])):
        if native + reads:
            print(f"{label}: {100 * native / (native + reads):.1f}%")


print(f"window: {since:%Y-%m-%d} .. {(until - datetime.timedelta(days=1) if args.until else now):%Y-%m-%d}")
both_calls, both_sessions, both_active = collections.Counter(), collections.defaultdict(set), set()
for name, folder in GROUPS:
    calls, sessions, active = scan(folder)
    report(name, calls, sessions, active)
    both_calls.update(calls)
    both_active |= active
    for k, v in sessions.items():
        both_sessions[k] |= v
report("main + linked worktrees", both_calls, both_sessions, both_active)
