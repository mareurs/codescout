#!/usr/bin/env python3
"""Do sessions still follow the rules of CLAUDE.md after its trim, and do they open the docs it points to?

Usage: python3 scripts/probe_claude_md_pointer_use.py [DAYS]    (default 7; transcripts of the main profiles)

It counts, over the transcripts of this repository, the tool calls that name a path or a command
that a section of `CLAUDE.md` teaches, and the sessions in which at least one such call occurs.
Calls are deduplicated by `tool_use` id, because a resumed session replays its messages.

BASELINE 2026-12-14 (7 days, 52 sessions; calls / sessions): `scripts/gate.sh` 458 / 30, `git worktree
add` 122 / 14, `worktree-remove.sh` 81 / 3, `shared-checkout-commit-sequence` 35 / 17,
`coordinating-sessions` 19 / 16, `docs/PROBES.md` 73 / 8, `companion-plugin.md` 16 / 6,
`cross-machine-catalog-resume` 37 / 2, `frictions note` 39 / 12, a `git add` or `git commit` of
everything 0 / 0. The `frictions note` row predates the Iron Law line that asks for it.

The trim it measures (`CLAUDE.md` 6,550 B to 6,280 B): the `Companion Plugin` section went (its
pointer is now a bullet of `Docs`), the `PROBES.md` bullet went (now a clause of `Testing
Discipline`) and `What belongs in this file` lost a third of its words. The opening role line
stays until a test of its own. Audit A-63 in the `prompt-hamsa` box holds the prediction.

WHAT IT DOES NOT SHOW. A call is not a need, and zero calls is not zero use: a rule a session
obeys by its own habit leaves no call to count. There is no control group, because every session
reads the file. The transcripts are sessions of this repository, run by people who know the rules.
`git add` of everything is counted from `run_command` text only.
"""
import collections, glob, json, os, re, sys, time

DAYS = float(sys.argv[1]) if len(sys.argv) > 1 else 7
NEEDLES = {
    "scripts/gate.sh": "the gate before done (Development Commands)",
    "git worktree add": "a worktree for real work (Git Workflow)",
    "worktree-remove.sh": "a worktree removed by the script (Git Workflow)",
    "shared-checkout-commit-sequence": "the commit sequence doc (Git Workflow)",
    "coordinating-sessions": "the peer-session skill (Reaching a Peer Session)",
    "docs/PROBES.md": "the probes doc (Testing Discipline, was Docs)",
    "companion-plugin.md": "the companion doc (Docs, was Companion Plugin)",
    "cross-machine-catalog-resume": "the catalog resume doc (Docs)",
    "frictions note": "a friction filed with `note` (Iron Law)",
}
SWEEP = re.compile(r"git\s+add\s+(-A|--all|-u|\.)(\s|$)|git\s+commit\s+(-a\b|-am\b)")
cut = time.time() - DAYS * 86400
files = []
for d in ["~/.claude", "~/.claude-kat", "~/.claude-stef", "~/.claude-albert", "~/.claude-sdd"]:
    files += glob.glob(os.path.expanduser(d) + "/projects/-home-marius-work-claude-codescout/*.jsonl")
files = [f for f in files if os.path.getmtime(f) >= cut]

seen, calls, sessions = set(), collections.Counter(), collections.defaultdict(set)
for f in files:
    for line in open(f, errors="replace"):
        try:
            m = json.loads(line)
        except ValueError:
            continue
        content = (m.get("message") or {}).get("content")
        if not isinstance(content, list):
            continue
        for b in content:
            if not isinstance(b, dict) or b.get("type") != "tool_use" or b["id"] in seen:
                continue
            seen.add(b["id"])
            text = json.dumps(b.get("input", {}))
            for needle in NEEDLES:
                if needle in text:
                    calls[needle] += 1
                    sessions[needle].add(f)
            if b.get("name") in ("run_command", "Bash") and SWEEP.search(text.replace("\\n", " ")):
                calls["SWEEP git add/commit of everything"] += 1
                sessions["SWEEP git add/commit of everything"].add(f)

print(f"sessions in window: {len(files)} ({DAYS:g} days)")
print(f"{'needle':40} {'calls':>6} {'sessions':>9}  taught by")
for k in list(NEEDLES) + ["SWEEP git add/commit of everything"]:
    print(f"{k:40} {calls[k]:6d} {len(sessions[k]):9d}  {NEEDLES.get(k, 'must stay near 0')}")
