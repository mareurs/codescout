"""CAP-17 sizing, second pass: writes and reads through run_command (codescout box,
codescout call doc) joined with the file tools.  A target is the stem of its file name:
the entry key of a box entry, the doc id of a ledger, the stem of a path.
DAYS=7 limits the window to the days before the newest row (0 or unset: all)."""
import collections, json, os, re, sqlite3, sys

DAYS = int(os.environ.get("DAYS", "0"))
db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
win = f"and called_at >= datetime((select max(called_at) from tool_calls), '-{DAYS} days') " if DAYS else ""
rows = db.execute(
    "select called_at, tool_name, cc_session_id, input_json from tool_calls "
    "where cc_session_id is not null and cc_session_id != '' and client_name='claude-code' "
    "and tool_name in ('read_file','edit_file','edit_code','create_file','symbols','references','run_command') "
    + win + "order by called_at, id"
).fetchall()

FILE_READS = {"read_file", "symbols", "references"}
FILE_WRITES = {"edit_file", "edit_code", "create_file"}
BOX = re.compile(r"codescout box (?:--project \S+ )?([\w./-]+)\s+(show|read|edit|close|promote|reaffirm|supersede)\s+(?:--\S+\s+)*([0-9A-Za-z][\w-]{12,})")
DOC_CALL = re.compile(r"codescout call doc\s+(?:'(\{.*?\})'|-\s*<<'?(\w+)'?\n(.*?)\n\2)", re.S)

ROOT = "/home/marius/work/claude/codescout/"

def stem(path):
    """docs/ markdown is joined with box and doc calls by its stem (entry key, doc id);
    every other path keeps its full relative path, so two mod.rs never collide."""
    if path.startswith(ROOT):
        path = path[len(ROOT):]
    if path.startswith("docs/") and path.endswith(".md"):
        return path.rsplit("/", 1)[-1][:-3]
    return path

import shlex
HEREDOC = re.compile(r"<<-?\s*(['\"]?)(\w+)\1[^\n]*\n.*?\n\s*\2\b", re.S)
READERS = ("cat", "head", "tail", "less", "wc", "nl")

def repo_path(tok, cwd):
    """a path of the repository, or None (scratch, home, variables, flags)"""
    if not tok or tok.startswith("-") or "$" in tok or "`" in tok or "*" in tok or tok in ("/dev/null", "-"):
        return None
    if tok.startswith(ROOT):
        tok = tok[len(ROOT):]
    elif tok.startswith("/") or tok.startswith("~"):
        return None
    if cwd:
        tok = cwd.strip("/") + "/" + tok if not tok.startswith("./") else cwd.strip("/") + tok[1:]
    tok = tok[2:] if tok.startswith("./") else tok
    return tok if "." in tok.rsplit("/", 1)[-1] else None

def shell_events(cmd, cwd):
    body = HEREDOC.sub(" ", cmd)
    for stmt in re.split(r"&&|\|\||;|\n|\|", body):
        stmt = stmt.strip()
        if not stmt:
            continue
        m = re.search(r"(?<![<>&0-9])(>>?)\s*(\S+)\s*$", stmt) or re.search(r"(?<![<>&0-9])(>>?)\s*(\S+)", stmt)
        redirect = repo_path(m.group(2), cwd) if m else None
        try:
            toks = shlex.split(stmt.split(">")[0] if m else stmt, comments=True)
        except ValueError:
            toks = stmt.split()
        if not toks:
            continue
        head = toks[0]
        if redirect and head in ("cat", "echo", "printf", "python3", "python", "sed", "tee"):
            yield ("sh redirect", "w", stem(redirect)); continue
        if head == "sed" and any(t.startswith("-") and "i" in t[1:] and not t.startswith("--") for t in toks[1:]) or (head == "sed" and "--in-place" in toks):
            for t in toks[1:]:
                p = repo_path(t, cwd)
                if p and t != toks[1]: yield ("sh sed -i", "w", stem(p))
            continue
        if head == "tee":
            for t in toks[1:]:
                p = repo_path(t, cwd)
                if p: yield ("sh tee", "w", stem(p))
            continue
        if head in ("cp", "mv") and len(toks) >= 3:
            p = repo_path(toks[-1], cwd)
            if p: yield ("sh " + head, "w", stem(p))
            continue
        if head == "git" and len(toks) > 3 and toks[1] in ("checkout", "restore") and "--" in toks:
            for t in toks[toks.index("--") + 1:]:
                p = repo_path(t, cwd)
                if p: yield ("sh git " + toks[1], "w", stem(p))
            continue
        if head in READERS or (head == "sed" and "-n" in toks):
            for t in toks[1:]:
                p = repo_path(t, cwd)
                if p: yield ("sh read", "r", stem(p))

def events(tool, inp):
    """yield (kind, 'r'|'w', target)"""
    try:
        d = json.loads(inp) or {}
    except Exception:
        return
    if tool in FILE_READS or tool in FILE_WRITES:
        p = d.get("path") or ""
        if p and not p.endswith("/") and "*" not in p:
            yield (tool, "r" if tool in FILE_READS else "w", stem(p))
        return
    cmd = d.get("command") or ""
    yield from shell_events(cmd, d.get("cwd") or "")
    for m in BOX.finditer(cmd):
        verb = m.group(2)
        yield ("box " + verb, "r" if verb in ("show", "read") else "w", m.group(3))
    for m in DOC_CALL.finditer(cmd):
        raw = m.group(1) or m.group(3)
        try:
            j = json.loads(raw)
        except Exception:
            continue
        act, did = j.get("action"), j.get("id")
        if isinstance(did, str) and did:
            yield ("doc " + str(act), "r" if act in ("get", "find", "read") else "w", did)

timeline = collections.defaultdict(list)   # target -> [(at, sid, rw, kind)]
for at, tool, sid, inp in rows:
    for kind, rw, tgt in events(tool, inp):
        timeline[tgt].append((at, sid, rw, kind))

late = collections.Counter(); allw = collections.Counter()
conf = 0; with_read = 0; shell_w = 0; pairs = set()
for tgt, ev in timeline.items():
    for i, (at, sid, rw, kind) in enumerate(ev):
        if rw != "w":
            continue
        known = [t for t, s, r, k in ev[:i] if s == sid]          # own reads and own writes
        if not known:
            continue
        with_read += 1; allw[kind] += 1
        base = max(known)
        others = [(t, s, k) for t, s, r, k in ev[:i] if r == "w" and s != sid and t > base]
        if others:
            conf += 1; late[kind] += 1; pairs.add((tgt, sid))
print(f"window: {'last %d days' % DAYS if DAYS else 'all'}; targets {len(timeline)}")
print(f"writes that follow a read or own write of the same target: {with_read}")
print(f"  of those, a peer wrote the target in between: {conf} ({100*conf/max(1,with_read):.2f}%), {len(pairs)} (target, session) pairs")
print("by kind of the late write:")
for k, v in allw.most_common():
    print(f"  {k:18} {late[k]:4} of {v:5} ({100*late[k]/v:.2f}%)")

# parse coverage: shell commands that name a box write verb or a doc write, against the events found
import itertools
cmds = [json.loads(i).get("command") or "" for at, t, sid, i in rows if t == "run_command"]
verb = re.compile(r"codescout box (?:--project \S+ )?[\w./-]+\s+(edit|close|promote|reaffirm|supersede)\b")
print(f"run_command with a box write verb (edit|close|promote|reaffirm|supersede): {sum(bool(verb.search(c)) for c in cmds)}; parsed with an entry key: {sum(len(BOX.findall(c)) > 0 and bool(verb.search(c)) for c in cmds)}")
print(f"run_command with `codescout call doc`: {sum('codescout call doc' in c for c in cmds)}; parsed with an id: {sum(bool(DOC_CALL.search(c)) for c in cmds)}")
