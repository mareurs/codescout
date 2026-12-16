"""Measure how Claude Code sessions on a repository see and use `codescout box`.

Reads the transcripts of every Claude Code profile (`~/.claude*/projects/<slug>`) and prints
counts only: no prompt text, no path, no session id.

    python3 box_usage.py [--repo DIR] [--since YYYY-MM-DD] [--until YYYY-MM-DDTHH:MM]
                         [--exclude-session ID]...

A session is in the window when its first record is (UTC, `--until` excluded). A box call is
`codescout box` written in a shell command; a call made from a script is not seen.
"""
import argparse
import collections
import datetime
import glob
import json
import os
import re
import statistics
import subprocess

# Verbs of the root box. Another first word is the address of a box or a collection.
ROOT_VERBS = {"add", "check", "close", "decisions", "edit", "end", "find", "help", "list", "now",
              "promote", "reaffirm", "show", "supersede", "timeline", "new", "changes", "flush",
              "migrate", "mv", "at", "measure", "repoint", "lessons", "recent", "compose"}
SCRATCH_VERBS = {"add", "list", "show", "close", "open", "promote", "edit"}
READ_VERBS = {"list", "show", "open"}
# The core write verbs, then the verbs of the typed collections (bug, task, decision, law).
WRITE_VERBS = {"add", "note", "edit", "close", "now", "record", "promote", "end", "supersede", "reaffirm",
               "take", "fix", "mitigate", "wontfix", "block", "done", "drop", "accept", "adopt", "enforce"}
CALL = re.compile(r"(?:^|[\s;&|(`$'\"])codescout box(?![\w-])([^\n;&|<>)`]*)")
# The texts of the session-start block, as the companion plugin writes them.
BLOCK_MARKS = ("HOT VIEW (codescout hot-view", "Scratch box of this session")
MAP_MARK = "BOXES (what each takes"


def parse(command):
    """Return `(address, verb)` for every `codescout box` call in one shell command."""
    out = []
    for tail in CALL.findall(command):
        words = [w.strip("'\"") for w in tail.split()]
        words = [w for w in words if w and not w.startswith("-") and not w.isdigit() and w[0] not in "$\\/.*"]
        if not words:
            out.append(("index", "open"))
        elif words[0] == "scratch":
            out.append(("scratch", next((w for w in words[1:] if w in SCRATCH_VERBS), "?")))
        elif words[0] in ROOT_VERBS:
            out.append(("root", words[0]))
        else:
            out.append((words[0], words[1] if len(words) > 1 else "open"))
    return out


def scan(path):
    s = {"entry": None, "start": None, "id": os.path.basename(path)[: -len(".jsonl")], "calls": [],
         "tools": 0, "block": False, "map": False, "guide": False, "operator_said_box": False}
    with open(path, errors="replace") as fh:
        for line in fh:
            d = json.loads(line)
            s["entry"] = s["entry"] or d.get("entrypoint")
            s["start"] = s["start"] or d.get("timestamp")
            if d.get("type") == "attachment":
                a = d.get("attachment") or {}
                c = a.get("content")
                text = "\n".join(x for x in c if isinstance(x, str)) if isinstance(c, list) else str(c or "")
                if a.get("type") == "hook_additional_context":
                    s["block"] |= any(m in text for m in BLOCK_MARKS)
                    s["map"] |= MAP_MARK in text
            content = (d.get("message") or {}).get("content")
            if d.get("type") == "user" and isinstance(content, str) and not d.get("isMeta") \
                    and d.get("promptSource") != "system" \
                    and not content.startswith(("<command-", "<task-", "<local-", "Stop hook")):
                s["operator_said_box"] |= bool(re.search(r"\bbox(es|uri)?\b|\bboxuri", content, re.I))
            if d.get("type") == "assistant" and isinstance(content, list):
                for b in content:
                    if b.get("type") != "tool_use":
                        continue
                    s["tools"] += 1
                    name, inp = b.get("name", ""), b.get("input") or {}
                    if name == "Bash" or name.endswith("run_command"):
                        s["calls"] += parse(str(inp.get("command", "")))
                    if name.endswith("get_guide") and inp.get("topic") == "box":
                        s["guide"] = True
    return s


def box_of(address, collections_by_box):
    """The box of an address as an agent wrote it, or None when it names none or more than one."""
    if address in collections_by_box:
        return address
    found = {box for box, names in collections_by_box.items()
             if address in names or address.split("/")[-1] in names}
    head = address.split("/")[0]
    if head in found:
        return head
    return found.pop() if len(found) == 1 else None


def report(title, sessions, collections_by_box):
    n = len(sessions)
    print(f"\n== {title}: {n} sessions" + (f", median tool calls {statistics.median(s['tools'] for s in sessions):.0f}" if n else ""))
    if not n:
        return

    def share(name, test):
        k = sum(1 for s in sessions if test(s))
        print(f"  {name}: {k}/{n} ({100 * k / n:.0f}%)")

    def did(f):
        return lambda s: any(f(a, v) for a, v in s["calls"])

    share("any box call", did(lambda a, v: True))
    share("any box call except scratch", did(lambda a, v: a != "scratch"))
    share("opened the index", did(lambda a, v: a == "index"))
    share("box find", did(lambda a, v: v == "find"))
    share("read the index, a box or an entry", did(lambda a, v: a != "scratch" and v in READ_VERBS))
    share("wrote to a box", did(lambda a, v: a != "scratch" and v in WRITE_VERBS))
    share("get_guide(box)", lambda s: s["guide"])
    for box in sorted(collections_by_box):
        share(f"addressed box {box}", did(lambda a, v: a not in {"scratch", "index", "root"} and box_of(a, collections_by_box) == box))


def main():
    today = datetime.datetime.now(datetime.timezone.utc).date()
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--repo", default=".")
    ap.add_argument("--since", default=str(today - datetime.timedelta(days=14)))
    ap.add_argument("--until", default="9999")
    ap.add_argument("--exclude-session", action="append", default=[])
    args = ap.parse_args()

    root = subprocess.run(["git", "-C", args.repo, "rev-parse", "--show-toplevel"],
                          capture_output=True, text=True, check=True).stdout.strip()
    slug = re.sub(r"[^A-Za-z0-9]", "-", root)
    collections_by_box = collections.defaultdict(set)
    for readme in glob.glob(os.path.join(root, "docs/boxes/*/**/readme.md"), recursive=True):
        parts = os.path.relpath(os.path.dirname(readme), os.path.join(root, "docs/boxes")).split(os.sep)
        if len(parts) > 1:
            collections_by_box[parts[0]].add("/".join(parts[1:]))

    def load(pattern):
        paths = glob.glob(os.path.join(os.path.expanduser("~"), ".claude*", "projects", slug, pattern))
        # A file last written before the window holds no record inside it.
        first = datetime.datetime.fromisoformat(args.since).replace(tzinfo=datetime.timezone.utc).timestamp()
        out = [scan(p) for p in paths if os.path.getmtime(p) >= first]
        return [s for s in out if s["tools"] and s["start"] and args.since <= s["start"] < args.until]

    main_sessions = [s for s in load("*.jsonl")
                     if s["entry"] in ("cli", "claude-desktop") and s["id"] not in args.exclude_session]
    subagents = load(os.path.join("*", "subagents", "*.jsonl"))
    long_sessions = [s for s in main_sessions if s["tools"] >= 20]

    print(f"window: {args.since} to {args.until} (UTC, by first record); excluded sessions: {len(args.exclude_session)}")
    print(f"interactive sessions with the start block: {sum(s['block'] for s in main_sessions)}/{len(main_sessions)}, "
          f"with the box map: {sum(s['map'] for s in main_sessions)}/{len(main_sessions)}")
    for label, with_map in (("without the map", False), ("with the map", True)):
        group = [s for s in long_sessions if s["map"] == with_map]
        report(f"interactive, 20 or more tool calls, {label}", group, collections_by_box)
    report("interactive, operator never typed 'box'",
           [s for s in main_sessions if not s["operator_said_box"]], collections_by_box)
    report("subagents (all, no start block)", subagents, collections_by_box)


if __name__ == "__main__":
    main()
