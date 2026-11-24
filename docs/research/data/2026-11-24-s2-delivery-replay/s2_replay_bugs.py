"""S2 what-if: add anchors to the live bugs (and optionally frictions) from the files their body names,
and replay the delivery rule as built: one line per live entry anchored at the call's file, at most
ANCHORED_SHOWN = 3 not-yet-delivered lines per call, each entry once per (session, agent) pair.

Compares the baseline (the anchors the boxes hold today) with the what-if over the same usage.db rows.

Run: python3 -I s2_replay_bugs.py <repo root> [--frictions] [--summary]
  --summary  take only the files that the title and the `## Summary` section name, not the whole body
"""
import collections, json, pathlib, re, sqlite3, sys

root = pathlib.Path(sys.argv[1]).resolve()
WITH_FRICTIONS = "--frictions" in sys.argv
SUMMARY_ONLY = "--summary" in sys.argv
ROOT = str(root) + "/"
EDIT = {"edit_code", "edit_file", "create_file"}
CAP = 3
PATH_RE = re.compile(r"(?<![\w/.-])((?:src|crates|scripts|tests|docs|\.codescout|bundled)/[A-Za-z0-9_./-]*[A-Za-z0-9_]\.(?:rs|sh|py|md|toml|mjs|json|yml))")


def frontmatter(text):
    if not text.startswith("---"):
        return None, ""
    parts = text.split("\n---", 1)
    return (parts[0][3:], parts[1]) if len(parts) == 2 else (None, "")


base, extra = {}, {}  # (box, stem) -> (title, [files])
per_box_live = collections.Counter()
for readme in sorted(root.glob("docs/trackers/*/*/readme.md")):
    fm, _ = frontmatter(readme.read_text())
    if not fm or not re.search(r"^kind: collection$", fm, re.M):
        continue
    box = readme.parent.name
    classes = dict(re.findall(r"^  ([\w-]+): (\w+)$", fm.split("statuses:")[1].split("\ntemplate:")[0], re.M)) if "statuses:" in fm else {}
    for f in sorted(readme.parent.rglob("*.md")):
        if f.name == "readme.md" or "archive" in f.relative_to(readme.parent).parts:
            continue
        efm, body = frontmatter(f.read_text())
        if not efm:
            continue
        st = re.search(r"^status: (.*)$", efm, re.M)
        t = re.search(r"^title: (.*)$", efm, re.M)
        live = bool(st) and classes.get(st.group(1).strip(), "open") != "terminal"
        if not live:
            continue
        per_box_live[box] += 1
        title = (t.group(1).strip().strip("'\"") if t else f.stem)
        anchors = []
        if re.search(r"^anchors:", efm, re.M):
            block = re.split(r"^anchors:\s*\n", efm, maxsplit=1, flags=re.M)[1]
            for line in block.splitlines():
                m = re.match(r"- ['\"]?([^ '\"]+)", line)
                if not m:
                    break
                anchors.append(m.group(1).split("#")[0])
        if anchors:
            base[(box, f.stem)] = (title, anchors)
        elif box == "bugs" or (WITH_FRICTIONS and box == "frictions"):
            text = body
            if SUMMARY_ONLY:  # the title and the `## Summary` section: the files the bug is about
                m = re.search(r"^## Summary\s*\n(.*?)(?=^## |\Z)", body, re.M | re.S)
                text = title + "\n" + (m.group(1) if m else "")
            named = sorted({p for p in PATH_RE.findall(text) if (root / p).is_file()})
            if named:
                extra[(box, f.stem)] = (title, named)

db = sqlite3.connect(root / ".codescout/usage.db")
rows = db.execute("select cc_session_id, agent_id, tool_name, input_json, project_root from tool_calls "
                  "where cc_session_id is not null order by id").fetchall()


def norm(p, proot):
    if not isinstance(p, str) or not p or p.startswith("@"):
        return None
    for pre in (proot + "/" if proot else None, ROOT):
        if pre and p.startswith(pre):
            p = p[len(pre):]
    return p[2:] if p.startswith("./") else p


pairs = collections.defaultdict(list)
for sid, aid, tool, inp, proot in rows:
    try:
        j = json.loads(inp or "{}")
    except Exception:
        continue
    if isinstance(j, dict):
        pairs[(sid, aid)].append((tool, norm(j.get("path") or j.get("file_path"), proot)))


def replay(entries, label):
    by_path = collections.defaultdict(list)
    for k, (title, files) in sorted(entries.items()):
        for p in files:
            by_path[p].append(k)
    n = len(pairs)
    bytes_, reach, combos, before, lines_by_box = [], 0, 0, 0, collections.Counter()
    edit_anch = 0
    for calls in pairs.values():
        delivered, b, first_seen = {}, 0, {}
        for i, (tool, p) in enumerate(calls):
            if not p or p not in by_path:
                continue
            fresh = [k for k in by_path[p] if k not in delivered][:CAP]
            if not fresh:
                continue
            b += 110 + len(p) + sum(len(f"- {k[0]} {k[1]}: {entries[k][0]}\n") for k in fresh)
            for k in fresh:
                delivered[k] = i
                lines_by_box[k[0]] += 1
        bytes_.append(b)
        reach += bool(delivered)
        first = {}
        for i, (t, p) in enumerate(calls):
            if t in EDIT and p:
                for k in by_path.get(p, ()):
                    first.setdefault(k, i)
        edit_anch += bool(first)
        for k, ei in first.items():
            combos += 1
            # delivered on an earlier call, or on the edit call itself (the edit names the path)
            before += k in delivered and delivered[k] < ei
    srt = sorted(bytes_)
    per_file = sorted((len(v) for v in by_path.values()), reverse=True)
    print(f"== {label}: {len(entries)} entries on {len(by_path)} files; most entries on one file {per_file[0] if per_file else 0}")
    print(f"   pairs reached {reach} of {n} ({100*reach/n:.1f}%); pairs editing an anchored file {edit_anch}")
    print(f"   (pair, entry) at an edit {combos}; delivered before the first edit {before} ({100*before/max(combos,1):.0f}%)")
    print(f"   bytes per pair: avg {sum(bytes_)/n:.0f}, p95 {srt[int(.95*n)]}, p99 {srt[int(.99*n)]}, max {srt[-1]}")
    print(f"   lines delivered by box: {dict(lines_by_box)}")
    return by_path


print(f"live entries by box: {dict(per_box_live)}; bugs/frictions with a named file: "
      f"{collections.Counter(k[0] for k in extra)}")
replay(base, "baseline (anchors today)")
by_path = replay({**base, **extra}, "what-if (+ files the body names)" + (" incl. frictions" if WITH_FRICTIONS else " bugs only"))
print("hottest files in the what-if (entries):")
for p in sorted(by_path, key=lambda p: -len(by_path[p]))[:10]:
    print(f"  {len(by_path[p]):3}  {p}")
UNREACHED = ["CLAUDE.md", "Cargo.toml", ".codescout/system-prompt.md", "src/lsp/client.rs",
             "src/memory/anchors.rs", "src/tools/mod.rs", "src/util/path_security.rs",
             "src/librarian/catalog/audit/mod.rs"]
print("the 8 S1-unreached paths, entries in the what-if:")
for p in UNREACHED:
    print(f"  {len(by_path.get(p, [])):3}  {p}")
