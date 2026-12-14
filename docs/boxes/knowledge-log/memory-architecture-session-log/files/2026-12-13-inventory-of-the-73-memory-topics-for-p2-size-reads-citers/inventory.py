#!/usr/bin/env python3
"""Inventory of the repo memory topics (read-only).
Run from the repo root: python3 -I docs/research/data/2026-12-13-memory-topic-inventory/inventory.py [days] [--md]
Prints JSON, or with --md the table of the entry. Reads .codescout/usage.db and scans the repo and ../claude-plugins/codescout-companion."""
import json, os, re, sqlite3, subprocess, sys

args = [a for a in sys.argv[1:] if not a.startswith("--")]
DAYS = int(args[0]) if args else 30
ROOT = os.getcwd()
MEM = ".codescout/memories"
PLUGIN = os.path.normpath(os.path.join(ROOT, "../claude-plugins/codescout-companion"))
CAP = 8 * 1024

# --- topics (the .history/ directory is excluded) ---
topics = {}
for dp, dn, fn in os.walk(MEM):
    dn[:] = [d for d in dn if d != ".history"]
    for f in fn:
        if f.endswith(".md"):
            p = os.path.join(dp, f)
            name = os.path.relpath(p, MEM)[:-3]
            topics[name] = p

def first_line(p):
    with open(p, encoding="utf-8") as fh:
        for l in fh:
            if l.strip():
                return l.rstrip("\n")
    return ""

# --- reads from usage.db ---
db = sqlite3.connect("file:./.codescout/usage.db?mode=ro", uri=True)
since = db.execute(f"select date('now','-{DAYS} day')").fetchone()[0]
reads = {}
for t, n, s in db.execute(
    "select json_extract(input_json,'$.topic') t, count(*), count(distinct coalesce(cc_session_id,session_id)) "
    "from tool_calls where tool_name='memory' and json_extract(input_json,'$.action')='read' "
    "and called_at >= ? group by 1", (since,)):
    reads[t] = (n, s)
first_use = db.execute("select min(called_at) from tool_calls where tool_name='memory'").fetchone()[0]

# --- citers ---
CLASSES = {
    "topics": [MEM],
    "boxes": ["docs/boxes"],
    "docs": ["docs"],
    "claude_md": ["CLAUDE.md", "CLAUDE.local.md"],
    "src": ["src", "crates"],
    "hooks": [PLUGIN],
}
CTX = re.compile(r"memor(y|ies)|topic|\[\[")

def files_under(paths, skip=(), md_only=False):
    for base in paths:
        if os.path.isfile(base):
            yield base
            continue
        for dp, dn, fn in os.walk(base):
            dn[:] = [d for d in dn if d not in (".git", "target", "node_modules", ".history", "archive_binary")]
            for f in fn:
                if f.endswith((".md", ".rs", ".mjs", ".js", ".py", ".sh", ".toml", ".json")) and not f.endswith(".anchors.toml"):
                    p = os.path.join(dp, f)
                    if not any(p.startswith(s) for s in skip) and (md_only is False or f.endswith(".md")):
                        yield p

corpus = {}
for cls, paths in CLASSES.items():
    skip = ("docs/boxes",) if cls == "docs" else ()
    for p in files_under(paths, skip, md_only=(cls == "docs")):
        try:
            corpus.setdefault(cls, {})[p] = open(p, encoding="utf-8", errors="replace").read().splitlines()
        except OSError:
            pass

def cite_count(name):
    # strict: the name must stand as a memory topic reference, not as an English word
    pat = re.compile(r"(?:memories/|topic[=:\s\"'`]+|memory[\s(]+(?:action=\"read\",?\s*)?(?:topic=)?[\"'`]*|\[\[)"
                     + re.escape(name) + r"(?![\w/-])")
    out = {}
    for cls, files in corpus.items():
        n = 0
        for p, lines in files.items():
            if cls == "topics" and p == topics[name]:
                continue
            if any(pat.search(l) for l in lines):
                n += 1
        out[cls] = n
    return out

def sidecar(name, ext):
    return os.path.exists(os.path.join(MEM, name + ext))

def tracked(path):
    return subprocess.run(["git", "ls-files", "--error-unmatch", path], capture_output=True).returncode == 0

MEMORY_ROWS = {"development-commands", "gotchas", "architecture", "conventions", "domain-glossary", "project-overview"}

def target(name, nbytes, nreads):
    if name == "gotchas":
        return "moved (stub; laws box since 2026-11-23)"
    if name == "zz-probe-shared":
        return "delete (probe fixture)"
    if name == "onboarding":
        return "stays (the onboarding flow writes it; tests and a prompt cite it)"
    if name in MEMORY_ROWS:
        return "stays until MEMORY_ROWS and map change"
    if name.endswith("-state") or "-state-" in name:
        return "stream box"
    if name.startswith("research/"):
        return "research ledger (reference: deferred)"
    if name.startswith("infra/"):
        return "reference box"
    if nreads == 0 and nbytes < 1500:
        return "delete? (0 reads, small)"
    return "reference box"

rows = []
for name in sorted(topics):
    p = topics[name]
    b = os.path.getsize(p)
    fl = first_line(p)
    h1 = fl.startswith("# ")
    r = reads.get(name, (0, 0))
    c = cite_count(name)
    meta = sidecar(name, ".metadata.toml")
    rows.append(dict(topic=name, bytes=b, over_cap=b > CAP, reads=r[0], sessions=r[1], cites=c,
                     anchors=sidecar(name, ".anchors.toml"), metadata=meta,
                     metadata_tracked=tracked(os.path.join(MEM, name + ".metadata.toml")) if meta else False,
                     h1=h1, title=fl[2:].strip() if h1 else None, target=target(name, b, r[0])))

def code(t):
    for pre, c in (("moved", "M"), ("delete", "X"), ("stays", "S"), ("stream", "L"), ("research", "RL")):
        if t.startswith(pre):
            return c
    return "R"

def md():
    hdr = "|topic|KB|reads/sess|cites T/B/D/C/S/H|side|H1|to|\n|-|-|-|-|-|-|-|"
    for title, pre, sel in (("Root topics", "", lambda r: "/" not in r["topic"]),
                            ("infra/", "infra/", lambda r: r["topic"].startswith("infra/")),
                            ("research/", "research/", lambda r: r["topic"].startswith("research/"))):
        print(f"**{title}**\n{hdr}")
        for r in rows:
            if sel(r):
                c = r["cites"]
                side = ("A" if r["anchors"] else "") + ("M" if r["metadata"] else "")
                print(f"|{r['topic'][len(pre):]}|{r['bytes']/1024:.1f}{'!' if r['over_cap'] else ''}|{r['reads']}/{r['sessions']}|"
                      f"{c['topics']}/{c['boxes']}/{c['docs']}/{c['claude_md']}/{c['src']}/{c['hooks']}|{side}|"
                      f"{'' if r['h1'] else 'no-H1'}|{code(r['target'])}|")
        print()

if __name__ == "__main__":
    if "--md" in sys.argv:
        md()
    else:
        json.dump(dict(since=since, days=DAYS, first_memory_call=first_use,
                       null_topic_reads=reads.get(None), rows=rows), sys.stdout, indent=1)
