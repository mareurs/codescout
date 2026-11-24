"""S2 replay over every box: deliver one line per LIVE entry of ANY box anchored at a path that a
codescout call reads or edits, once per entry per (session, agent) pair.

Run: python3 -I s2_replay_boxes.py <repo root>
"""
import collections, json, pathlib, re, sqlite3, sys

root = pathlib.Path(sys.argv[1]).resolve()
ROOT = str(root) + "/"
EDIT = {"edit_code", "edit_file", "create_file"}

def frontmatter(text):
    if not text.startswith("---"):
        return None
    parts = text.split("\n---", 1)
    return parts[0][3:] if len(parts) == 2 else None

entries = {}  # (box, stem) -> (title, live, [files])
per_box = collections.Counter(); per_box_anch = collections.Counter(); per_box_live = collections.Counter()
for readme in sorted(root.glob("docs/trackers/*/*/readme.md")):
    fm = frontmatter(readme.read_text())
    if not fm or not re.search(r"^kind: collection$", fm, re.M):
        continue
    box = readme.parent.name
    classes = dict(re.findall(r"^  ([\w-]+): (\w+)$", fm.split("statuses:")[1], re.M)) if "statuses:" in fm else {}
    for f in sorted(readme.parent.rglob("*.md")):
        if f.name == "readme.md" or "archive" in f.relative_to(readme.parent).parts:
            continue
        efm = frontmatter(f.read_text())
        if not efm:
            continue
        st = re.search(r"^status: (.*)$", efm, re.M)
        t = re.search(r"^title: (.*)$", efm, re.M)
        live = bool(st) and classes.get(st.group(1).strip(), "open") != "terminal"
        anchors = []
        if re.search(r"^anchors:", efm, re.M):
            block = re.split(r"^anchors:\s*\n", efm, 1, flags=re.M)[1]
            anchors = re.findall(r"^- ['\"]?([^ \n'\"]+)", block, re.M)
            # stop at the next top-level key
            block_lines = []
            for line in block.splitlines():
                if not line.startswith("- "):
                    break
                block_lines.append(line)
            anchors = [re.match(r"- ['\"]?([^ '\"]+)", l).group(1) for l in block_lines]
        per_box[box] += 1
        per_box_live[box] += live
        if anchors and live:
            per_box_anch[box] += 1
            entries[(box, f.stem)] = ((t.group(1).strip().strip("'\"") if t else f.stem), live, [a.split("#")[0] for a in anchors])

by_path = collections.defaultdict(set)
for k, (_, _, paths) in entries.items():
    for p in paths:
        by_path[p].add(k)

HEADER = 90
def line_len(k):
    return len(f"- [[{k[1]}]] {entries[k][0]}\n")

def norm(p, proot):
    if not isinstance(p, str) or not p or p.startswith("@"):
        return None
    for pre in (proot + "/" if proot else None, ROOT):
        if pre and p.startswith(pre):
            p = p[len(pre):]
    return p[2:] if p.startswith("./") else p

db = sqlite3.connect(root / ".codescout/usage.db")
rows = db.execute(
    "select cc_session_id, agent_id, tool_name, input_json, project_root from tool_calls "
    "where cc_session_id is not null order by id").fetchall()
pairs = collections.defaultdict(list); path_calls = collections.Counter()
for sid, aid, tool, inp, proot in rows:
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

bytes_, reach, combos, before, edit_any, edit_anch = [], 0, 0, 0, 0, 0
lines_by_box = collections.Counter(); max_n = 0
for key, calls in pairs.items():
    seen = {}
    for i, (tool, p) in enumerate(calls):
        for k in by_path.get(p, ()):
            seen.setdefault(k, i)
    files = {calls[i][1] for i in seen.values()}
    bytes_.append(HEADER * len(files) + sum(line_len(k) for k in seen))
    max_n = max(max_n, len(seen)); reach += bool(seen)
    for k in seen:
        lines_by_box[k[0]] += 1
    edits = [(i, p) for i, (t, p) in enumerate(calls) if t in EDIT and p]
    edit_any += bool(edits)
    first = {}
    for i, p in edits:
        for k in by_path.get(p, ()):
            first.setdefault(k, i)
    edit_anch += bool(first)
    for k, ei in first.items():
        combos += 1; before += seen[k] < ei

n = len(pairs)
srt = sorted(bytes_)
print(f"pairs {n}; boxes {len(per_box)}; live anchored entries {len(entries)}; anchor files {len(by_path)}")
for b in sorted(per_box, key=lambda b: -per_box_anch[b]):
    print(f"  {b:18} entries {per_box[b]:4}  live {per_box_live[b]:4}  live+anchored {per_box_anch[b]:3}  lines delivered {lines_by_box[b]}")
print(f"pairs that get >=1 line: {reach} ({100*reach/n:.1f}%)")
print(f"bytes per pair: avg {sum(bytes_)/n:.0f}, p95 {srt[int(.95*n)]}, p99 {srt[int(.99*n)]}, max {srt[-1]}; entries max {max_n}")
print(f"pairs editing any file {edit_any}; editing an anchored file {edit_anch} ({100*edit_anch/edit_any:.1f}%)")
print(f"(pair, entry) at an edit {combos}; before the first edit {before} ({100*before/max(combos,1):.0f}%)")
print("top anchor files by calls:")
for p in sorted(by_path, key=lambda p: -path_calls[p])[:15]:
    print(f"  {path_calls[p]:5}  {len(by_path[p]):3} entries  {p}")
UNREACHED = ["CLAUDE.md", "Cargo.toml", ".codescout/system-prompt.md", "src/lsp/client.rs",
             "src/memory/anchors.rs", "src/tools/mod.rs", "src/util/path_security.rs",
             "src/librarian/catalog/audit/mod.rs"]
print("the 8 S1-unreached paths:")
for p in UNREACHED:
    print(f"  {path_calls[p]:5}  {p} -> {sorted(by_path.get(p, []))}")
