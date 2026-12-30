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

It prints three tables: the sessions of the main checkout, those of the linked worktrees
(`.worktrees/<name>`, which have their own transcript folders), and both. A replayed call counts once,
in the main table when it is there. A heredoc body, a quoted string and a comment are not read as
commands, and a reader whose stdout goes to a file (`>`, `>>`, `>|`, `1>`, `&>`, also `/dev/null`) or a
`sed -i` is a write and does not count. Numbers taken before 2026-12-31 counted those writes, and only
the main checkout.

WHAT IT DOES NOT SHOW. A call is not a need. The sessions are those of the people who build
codescout; they know the rules by heart. A worktree outside `.worktrees/` is not read, and neither
is a session started in a subdirectory of the main checkout or in a scratchpad. A table follows the
folder of the transcript, not the directory a call ran in. The reading of a shell command is shallow:
a source file read through a variable or a `$(...)` is missed, as is a command in the body of
`bash <<EOF`; a redirect of a whole `{ ...; }` group or of a later pipe stage is not seen; and a `cat`
of a file with a source extension that is not source (a fixture) is counted. Read the numbers as a rate
over many sessions, not as a call-by-call truth.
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
TOKEN_SRC = re.compile(r"(?:^|\s)(['\"]?)[^\s'\"|;&<>]*" + SRC + r"\1(?=\s|$)")
RANGE_KEYS = ("start_line", "end_line", "offset", "limit")
SHELL_TOOLS = ("run_command", "Bash")


# One pass over a command: what is quoted, a comment or a heredoc body is not command text.
LEX = re.compile(
    r"""(?P<arith>\$\(\(.*?\)\)|(?<![^\s;|&])\(\([^;\n]*?\)\))
      | (?P<escape>\\.)
      | (?P<quoted>'[^']*'|"(?:\\.|[^"\\])*")
      | (?P<comment>(?<![^\s;|&(])\#[^\n]*)
      | (?P<heredoc><<-?[\ \t]*\\?(?P<q>['"]?)(?P<end>[A-Za-z_][\w-]*)(?P=q))
      | (?P<sep>\|\||&&|(?<!>)\||;|\n)
      | (?P<other><<<|.)""",
    re.X | re.S,
)
# group 1: the descriptor in front of `>`, group 2: a descriptor after it (`2>&1` copies, it writes no file)
REDIRECT = re.compile(r"(?:(?<!\S)(\d+)|&)?(?:>>|>(?!>))\|?(?![ \t]*/dev/std)(&[\d-])?")
IN_PLACE = re.compile(r"(?<!\S)(?:-[a-zA-Z]*i\S*|--in-place\S*)")


def segments(cmd):
    """The simple commands of `cmd`, each as (text, text with its quoted strings blanked)."""
    text, bare, ends, pos = [], [], [], 0
    while pos < len(cmd):
        m = LEX.match(cmd, pos)
        pos = m.end()
        if m.lastgroup == "sep":
            yield "".join(text), "".join(bare)
            text, bare = [], []
            if m[0] == "\n":
                for end in ends:  # skip the bodies of the heredocs opened on this line
                    last = re.compile(rf"^[ \t]*{re.escape(end)}[ \t]*$", re.M).search(cmd, pos)
                    pos = last.end() + 1 if last else len(cmd)
                ends = []
        elif m.lastgroup != "comment":
            text.append(m[0])
            bare.append("''" if m.lastgroup == "quoted" else m[0])
            if m.lastgroup == "heredoc":
                ends.append(m["end"])
    yield "".join(text), "".join(bare)


def writes(bare, verb):
    """Does this segment send its text to a file, or edit the file in place?"""
    if verb == "sed" and IN_PLACE.search(bare):
        return True
    return any(m.group(1) in (None, "1") and not m.group(2) for m in REDIRECT.finditer(bare))


def shell_reads(cmd):
    for seg, bare in segments(cmd):
        m = SHELL_SEGMENT.match(seg)
        if m and TOKEN_SRC.search(seg):
            verb = m.group(1).split()[0]
            if not writes(bare, verb):
                yield verb


MAIN = "-home-marius-work-claude-codescout"
GROUPS = [("main checkout", MAIN), ("linked worktrees", MAIN + "--worktrees-*")]
PROFILES = ["~/.claude", "~/.claude-kat", "~/.claude-stef", "~/.claude-albert", "~/.claude-sdd", "~/.claude-codemode"]

# `seen` is shared and the main checkout is read first: a replayed call counts once, and there.
seen = set()


def scan(folder):
    files = []
    for d in PROFILES:
        files += sorted(glob.glob(f"{os.path.expanduser(d)}/projects/{folder}/*.jsonl"))
    # A transcript last written before the window holds no call of the window: skip it unread.
    files = [f for f in files if datetime.datetime.fromtimestamp(os.path.getmtime(f), datetime.timezone.utc) >= since]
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

    return calls, sessions, active


def report(name, calls, sessions, active):
    n = len(active)
    print(f"\n== {name} ==   sessions with a tool call: {n}")
    total = sum(calls[k] for k in ("shell", "whole", "range", "symbols"))
    print(f"{'route':16} {'calls':>7} {'sessions':>9} {'sessions %':>11} {'share of calls':>15}")
    for k in ["shell", "shell: sed -n", "whole", "range", "symbols"]:
        pct = 100 * len(sessions[k]) / n if n else 0
        share = f"{100 * calls[k] / total:14.1f}%" if total and ":" not in k else f"{'':>15}"
        print(f"{k:16} {calls[k]:7d} {len(sessions[k]):9d} {pct:10.0f}% {share}")
    print(f"source-read calls (shell + whole + range + symbols): {total}")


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
