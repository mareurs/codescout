---
kind: entry
status: current
title: Count the laws entries that an edit of an anchored file reaches
blind_spot: usage.db sees only codescout MCP calls, so an edit made with a native tool is not counted. A pair is one (session, agent) of Claude Code. The paths are the 26 of the old gotchas sidecar, so a gotcha about a file nobody anchored is never reached. An entry anchors only the paths its text names, so an edit of CLAUDE.md or Cargo.toml reaches none. The count says how many entries a delivery would show, not whether one would have changed the edit.
created: 2026-11-23
entry_kind: recipe
log:
- '2026-11-23 current created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
needs: usage.db of the checkout, the sidecar gotchas.anchors.toml and the laws box; under a second
question: How many entries of the laws box does an edit of a file anchored by the old gotchas topic reach, and how many of the sessions that missed the topic reach none?
run: python3 -I <script of the body> <repository root> gotchas
source: memory-architecture-session-log:F-3 (anchor_use.py)
status_since: 2026-11-23
verified_at: 2026-11-23
---

Counts how many entries of the `laws` box an edit of an anchored file reaches, for the (session, agent) pairs that edited a file anchored by the `gotchas` topic and did not read it. It reuses the anchor join of `memory-architecture-session-log:F-3`. Run it from any directory with the repository root as the first argument.

Result of 2026-11-23 (S1 of `docs/trackers/ledgers/adr/2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a.md`): 56 pairs edited an anchored file, 44 of them missed the topic. No edited path maps to more than 1 entry (pass: at most 3). A missed pair reaches at most 4 entries and 8193 B, against 40957 B for the whole topic. But 8 of the 15 edited paths map to no entry (`CLAUDE.md`, `Cargo.toml`, `.codescout/system-prompt.md`, `src/lsp/client.rs`, `src/memory/anchors.rs`, `src/tools/mod.rs`, `src/util/path_security.rs`, `src/librarian/catalog/audit/mod.rs`), so 20 of the 44 missed pairs reach no entry.

```python
#!/usr/bin/env python3
"""S1 pass rule of the repo-memories ADR: how many `laws` entries does an anchored edit reach?

For each (session, agent) pair that edited a file anchored by the `gotchas` memory topic and did not
read that topic in the same pair (the missed combinations of F-3), count the `laws` entries whose
`anchors` hold each edited path. Pass: no edited path maps to more than 3 entries.

Usage: python3 -I laws_anchor_fanout.py <repo root> [<memory topic anchored before the move>]
Reads: <root>/.codescout/usage.db, <root>/.codescout/memories/**/*.anchors.toml (the sidecar of the
topic is kept after the move, so the anchors are as they stood), <root>/docs/trackers/ledgers/laws/*.md.
"""
import collections, json, os, pathlib, re, sqlite3, subprocess, sys, tomllib

root = pathlib.Path(sys.argv[1])
topic = sys.argv[2] if len(sys.argv) > 2 else "gotchas"
mem = root / ".codescout/memories"

# path -> topics, from the sidecars (the `gotchas` sidecar is read from git when REV is set)
anch = collections.defaultdict(set)
for f in mem.rglob("*.anchors.toml"):
    if ".history" in f.parts:
        continue
    name = str(f.relative_to(mem))[: -len(".anchors.toml")]
    try:
        data = tomllib.loads(f.read_text())
    except Exception:
        continue
    for a in data.get("anchors", []):
        anch[a["path"]].add(name)

# path -> laws entries (frontmatter list lines: `- <path>[#<symbol>] sha256:<hash>`)
laws = root / "docs/trackers/ledgers/laws"
entry_paths = {}
entry_bytes = {}
for f in sorted(laws.glob("*.md")):
    if f.name == "readme.md":
        continue
    text = f.read_text()
    head = text.split("---\n")[1] if text.startswith("---\n") else ""
    paths = set()
    in_list = False
    for line in head.splitlines():
        if line.startswith("anchors:"):
            in_list = True
            continue
        if in_list and line.startswith("- "):
            paths.add(line[2:].split(" sha256:")[0].split("#")[0].strip())
        elif in_list:
            in_list = False
    entry_paths[f.stem] = paths
    entry_bytes[f.stem] = len(text.encode())
by_path = collections.defaultdict(set)
for key, paths in entry_paths.items():
    for p in paths:
        by_path[p].add(key)

db = sqlite3.connect(root / ".codescout/usage.db")
rows = db.execute(
    "select cc_session_id, agent_id, tool_name, input_json from tool_calls "
    "where cc_session_id is not null and tool_name in ('edit_code','edit_file','create_file','memory')"
).fetchall()
reads = collections.defaultdict(set)
edits = collections.defaultdict(set)
for sid, aid, tool, inp in rows:
    key = (sid, aid)
    try:
        j = json.loads(inp or "{}")
    except Exception:
        continue
    if tool == "memory":
        if j.get("topic"):
            reads[key].add(j["topic"])
    else:
        p = j.get("path") or j.get("file_path")
        if p and topic in anch.get(p, ()):
            edits[key].add(p)

missed = {k: ps for k, ps in edits.items() if topic not in reads.get(k, set())}
print(f"pairs that edited a file anchored by `{topic}`: {len(edits)}; of them missed (topic not read): {len(missed)}")
paths = sorted(set().union(*missed.values())) if missed else []
print(f"distinct edited paths in the missed pairs: {len(paths)}")
worst = 0
for p in paths:
    n = len(by_path.get(p, ()))
    worst = max(worst, n)
    print(f"  {n} entries  {p}")
zero = [p for p in paths if not by_path.get(p)]
sizes = []
for k, ps in missed.items():
    got = set().union(*(by_path.get(p, set()) for p in ps))
    sizes.append((len(got), sum(entry_bytes[e] for e in got)))
print(f"entries reached per missed pair: max {max((s[0] for s in sizes), default=0)}, "
      f"bytes delivered: max {max((s[1] for s in sizes), default=0)} B (the whole topic was 40957 B)")
print(f"missed pairs that reach at least one entry: {sum(1 for s in sizes if s[0] > 0)} of {len(sizes)}; "
      f"that reach none: {sum(1 for s in sizes if s[0] == 0)}")
print(f"edited paths that map to no entry (coverage gap): {len(zero)}")
print(f"worst path: {worst} entries; pass (no path over 3): {worst <= 3}")
```
