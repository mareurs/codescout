"""S2 replay: deliver one line per `laws` entry anchored at a path that a call reads or edits,
once per entry per (session, agent) pair. Replays every codescout tool call in usage.db.

Run: python3 -I s2_replay.py <repo root>
"""
import collections, json, pathlib, re, sqlite3, sys

root = pathlib.Path(sys.argv[1]).resolve()
ROOT = str(root) + "/"
EDIT = {"edit_code", "edit_file", "create_file"}

# laws entries: key -> (title, live, [anchor file paths])
laws = {}
for f in sorted((root / "docs/trackers/ledgers/laws").glob("*.md")):
    if f.name.lower() == "readme.md":
        continue
    fm = f.read_text().split("---")[1]
    title = re.search(r"^title: (.*)$", fm, re.M).group(1).strip().strip("'\"")
    status = re.search(r"^status: (.*)$", fm, re.M).group(1).strip()
    anchors = []
    if "anchors:" in fm:
        anchors = re.findall(r"^- ([^ \n]+)(?: sha256:\w+)?$", fm.split("anchors:")[1], re.M)
    laws[f.stem] = (title, status, [a.split("#")[0] for a in anchors])
if len(sys.argv) > 2:  # extra anchors: {"entry key": ["path", ...]}, a what-if
    for k, extra in json.loads(pathlib.Path(sys.argv[2]).read_text()).items():
        laws[k][2].extend(extra)
by_path = collections.defaultdict(set)
for k, (_, _, paths) in laws.items():
    for p in paths:
        by_path[p].add(k)

def line_of(k):
    return f"- [[{k}]] {laws[k][0]}\n"
HEADER = "<!-- laws anchored at this file, once per session: codescout box laws show <key> -->\n"

def norm(p, proot):
    if not isinstance(p, str) or not p or p.startswith("@"):
        return None
    for pre in (proot + "/" if proot else None, ROOT):
        if pre and p.startswith(pre):
            p = p[len(pre):]
    return p[2:] if p.startswith("./") else p

db = sqlite3.connect(root / ".codescout/usage.db")
rows = db.execute(
    "select id, cc_session_id, agent_id, tool_name, input_json, project_root from tool_calls "
    "where cc_session_id is not null order by id"
).fetchall()

pairs = collections.defaultdict(list)  # (sid, aid) -> [(tool, path)]
path_calls = collections.Counter()
for _, sid, aid, tool, inp, proot in rows:
    try:
        j = json.loads(inp or "{}")
    except Exception:
        continue
    if not isinstance(j, dict):
        continue
    p = norm(j.get("path") or j.get("file_path"), proot)
    pairs[(sid, aid)].append((tool, p))
    if p:
        path_calls[p] += 1

n_pairs = len(pairs)
sub_pairs = sum(1 for (_, a) in pairs if a)
delivered_bytes = []
delivered_n = []
combos = before = at_edit = 0
pairs_edit_anchored = 0
pairs_edit_any = 0
reach_pairs = 0
for key, calls in pairs.items():
    seen = {}  # entry -> index of first delivering call
    for i, (tool, p) in enumerate(calls):
        for k in by_path.get(p, ()):
            seen.setdefault(k, i)
    b = (len(HEADER) * len({calls[i][1] for i in seen.values()}) if seen else 0) + sum(len(line_of(k)) for k in seen)
    delivered_bytes.append(b)
    delivered_n.append(len(seen))
    reach_pairs += bool(seen)
    edits = [(i, p) for i, (t, p) in enumerate(calls) if t in EDIT and p]
    pairs_edit_any += bool(edits)
    first_edit = {}
    for i, p in edits:
        for k in by_path.get(p, ()):
            first_edit.setdefault(k, i)
    pairs_edit_anchored += bool(first_edit)
    for k, ei in first_edit.items():
        combos += 1
        if seen[k] < ei:
            before += 1
        else:
            at_edit += 1

def avg(xs):
    return sum(xs) / len(xs) if xs else 0
print(f"window rows: {len(rows)}; (session, agent) pairs: {n_pairs} ({sub_pairs} subagent)")
print(f"laws entries: {len(laws)}; anchored: {sum(1 for v in laws.values() if v[2])}; anchor files: {len(by_path)}")
print(f"pairs that receive >=1 line: {reach_pairs} ({100*reach_pairs/n_pairs:.1f}%)")
print(f"bytes per pair: avg {avg(delivered_bytes):.0f}, max {max(delivered_bytes)}; "
      f"avg over receiving pairs {avg([b for b in delivered_bytes if b]):.0f}; entries max {max(delivered_n)}")
print(f"pairs that edit any file: {pairs_edit_any}; that edit a laws-anchored file: {pairs_edit_anchored}")
print(f"(pair, anchoring entry) at an edit: {combos}; delivered before the first edit: {before}; only at the edit: {at_edit}")
print("calls per laws anchor file:")
for p in sorted(by_path, key=lambda p: -path_calls[p]):
    print(f"  {path_calls[p]:6d}  {p}  -> {sorted(by_path[p])}")
UNREACHED = ["CLAUDE.md", "Cargo.toml", ".codescout/system-prompt.md", "src/lsp/client.rs",
             "src/memory/anchors.rs", "src/tools/mod.rs", "src/util/path_security.rs",
             "src/librarian/catalog/audit/mod.rs"]
print("the 8 S1-unreached paths (calls in the window, laws entries anchored):")
for p in UNREACHED:
    print(f"  {path_calls[p]:6d}  {p}  -> {sorted(by_path.get(p, []))}")
