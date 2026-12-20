import json, glob, os, subprocess, sys, collections
roots = [os.path.expanduser(p) for p in ("~/.claude/projects", "~/.claude-sdd/projects", "~/.claude-kat/projects")]
files = []
for r in roots:
    files += glob.glob(os.path.join(r, "-home-marius-work-claude-codescout*", "*.jsonl"))
total = len(files)
cand = []
for i in range(0, len(files), 400):
    out = subprocess.run(["grep", "-l", "harness\\.md", *files[i:i+400]], capture_output=True, text=True).stdout.split()
    cand += out
opened = collections.Counter(); months = collections.Counter(); sessions = set(); first = {}
for f in cand:
    hit = False
    for line in open(f, errors="ignore"):
        if "harness.md" not in line or '"tool_use"' not in line: continue
        try: d = json.loads(line)
        except Exception: continue
        c = d.get("message", {}).get("content")
        if not isinstance(c, list): continue
        for b in c:
            if b.get("type") == "tool_use":
                inp = b.get("input", {}) or {}
                p = inp.get("file_path") or inp.get("path") or ""
                if isinstance(p, str) and p.endswith(".codescout/harness.md") and b.get("name") in ("Read", "mcp__codescout__read_file"):
                    hit = True; opened[b["name"]] += 1; months[(d.get("timestamp") or "")[:7]] += 1
    if hit: sessions.add(f)
print("transcripts scanned:", total, "| mention harness.md:", len(cand), "| sessions that opened it:", len(sessions))
print("opens by tool:", dict(opened)); print("opens by month:", dict(sorted(months.items())))
