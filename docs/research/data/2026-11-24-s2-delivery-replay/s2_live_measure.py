"""S2 live measure: what the `anchored-entries` engine delivered, by (session, agent) pair.

Run: python3 -I s2_live_measure.py <repo root> [--since YYYY-MM-DD]

Reads <root>/.codescout/usage.db (`tool_calls`) and the entry files of
<root>/docs/trackers/{ledgers,streams,temp}/<box>/*.md (an `archive/` folder left out).

A delivery is a record of `deliveries_json` with engine `anchored-entries`. Its `ledger_keys`
hold one `anchored:<box>/<key>` per entry shown, and its `blocks` hold the bytes of the one
block it appended (`{"sha256": ..., "bytes": N}`). The bytes come from that field; no line
length is guessed. A pair is one (cc_session_id, agent_id); a row without a cc_session_id is not
counted. Without --since the window starts on the first day with a delivery, or on the first
day of the database when there is none.

Prints:
  (a) of the (pair, entry) combinations at an edit (edit_code, edit_file, create_file on a path
      the entry anchors, outcome success), the share whose entry was delivered on an EARLIER
      call of the same pair. The entry's anchors are those of its file today.
  (b) bytes per pair of the delivered blocks: the average over all pairs of the window (a pair
      with no delivery is 0), the average over the pairs that got one, and the p99.
  (c) reach: the pairs with at least one delivery, of all pairs of the window.
  (d) use: the pairs that, after a delivery, run `codescout box <box> show <key>` or read the
      `memory` topic <key> for a key delivered to them.
Exit 0, also when there are no deliveries ("no anchored-entries deliveries since <date>").
The ADR rule of S2 (2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a): a window of
at least 7 days, (a) >= 80%, (b) average <= 2 KB. (c) and (d) have no threshold.
"""
import collections, datetime, json, pathlib, re, sqlite3, sys

EDIT = {"edit_code", "edit_file", "create_file"}
ENGINE = "anchored-entries"
PREFIX = "anchored:"


def frontmatter(text):
    if not text.startswith("---"):
        return None
    parts = text.split("\n---", 1)
    return parts[0][3:] if len(parts) == 2 else None


def load_entries(root):
    """(box, key) -> anchored paths, for the live entries that anchor at least one file."""
    entries = {}
    for lifecycle in ("ledgers", "streams", "temp"):
        for readme in sorted((root / "docs/trackers" / lifecycle).glob("*/readme.md")):
            fm = frontmatter(readme.read_text())
            if not fm or not re.search(r"^kind: collection$", fm, re.M):
                continue
            box = readme.parent.name
            classes = {}
            if "statuses:" in fm:
                classes = dict(re.findall(r"^  ([\w-]+): (\w+)$", fm.split("statuses:")[1], re.M))
            for f in sorted(readme.parent.rglob("*.md")):
                if f.name == "readme.md" or "archive" in f.relative_to(readme.parent).parts:
                    continue
                efm = frontmatter(f.read_text())
                if not efm:
                    continue
                st = re.search(r"^status: (.*)$", efm, re.M)
                if not st or classes.get(st.group(1).strip(), "open") == "terminal":
                    continue
                if not re.search(r"^anchors:", efm, re.M):
                    continue
                paths = []
                for line in re.split(r"^anchors:\s*\n", efm, maxsplit=1, flags=re.M)[1].splitlines():
                    if not line.startswith("- "):
                        break
                    paths.append(re.match(r"- ['\"]?([^ '\"]+)", line).group(1).split("#")[0])
                if paths:
                    entries[(box, f.stem)] = paths
    return entries


def rel_path(p, project_root, root):
    """The spelling box anchors use, as `anchored_rel_path` in src/tools/core/types.rs."""
    if not isinstance(p, str) or not p or p.startswith("@"):
        return None
    p = p.replace("\\", "/")
    for pre in (project_root, str(root)):
        pre = (pre or "").replace("\\", "/").rstrip("/")
        if pre and p.startswith(pre + "/"):
            p = p[len(pre) + 1:]
            break
    p = p[2:] if p.startswith("./") else p
    if not p or p == "." or p.endswith("/") or p.startswith("/") or ".." in p.split("/"):
        return None
    return p


def pct(n, d):
    return f"{100 * n / d:.1f}%" if d else "n/a"


def main():
    args = sys.argv[1:]
    since = None
    if "--since" in args:
        i = args.index("--since")
        since = args[i + 1]
        del args[i:i + 2]
        datetime.date.fromisoformat(since)
    root = pathlib.Path(args[0]).resolve()
    db = sqlite3.connect(f"file:{root}/.codescout/usage.db?mode=ro", uri=True)
    if since is None:
        first = db.execute(
            "select min(called_at) from tool_calls where deliveries_json like ?",
            (f'%"{ENGINE}"%',)).fetchone()[0]
        since = (first or db.execute("select min(called_at) from tool_calls").fetchone()[0])[:10]
    rows = db.execute(
        "select id, cc_session_id, ifnull(agent_id, ''), tool_name, outcome, input_json, "
        "project_root, deliveries_json, called_at from tool_calls "
        "where cc_session_id is not null and called_at >= ? order by id", (since,)).fetchall()

    pairs = collections.defaultdict(list)  # pair -> [(id, tool, outcome, input, project_root)]
    delivered = collections.defaultdict(dict)  # pair -> {(box, key): first delivery call id}
    pair_bytes = collections.Counter()
    n_deliveries = 0
    last_day = since
    for cid, sid, aid, tool, outcome, inp, proot, dj, at in rows:
        last_day = at[:10]
        pair = (sid, aid)
        try:
            j = json.loads(inp or "{}")
        except Exception:
            j = {}
        pairs[pair].append((cid, tool, outcome, j if isinstance(j, dict) else {}, proot))
        try:
            records = json.loads(dj) if dj else []
        except Exception:
            records = []
        for r in records if isinstance(records, list) else []:
            if not isinstance(r, dict) or r.get("engine") != ENGINE:
                continue
            keys = [k[len(PREFIX):].split("/", 1) for k in r.get("ledger_keys", [])
                    if k.startswith(PREFIX) and "/" in k]
            if not keys:
                continue
            n_deliveries += 1
            pair_bytes[pair] += sum(b.get("bytes", 0) for b in r.get("blocks", []))
            for box, key in keys:
                delivered[pair].setdefault((box, key), cid)

    if not n_deliveries:
        print(f"no {ENGINE} deliveries since {since}")
        return 0

    days = (datetime.date.fromisoformat(last_day) - datetime.date.fromisoformat(since)).days + 1
    n = len(pairs)
    print(f"window {since}..{last_day} ({days} days{'' if days >= 7 else ', UNDER 7 days: no ruling'}); "
          f"pairs {n}; deliveries {n_deliveries}")

    # (a) combinations at an edit
    entries = load_entries(root)
    by_path = collections.defaultdict(set)
    for k, paths in entries.items():
        for p in paths:
            by_path[p].add(k)
    combos = before = 0
    for pair, calls in pairs.items():
        first_edit = {}
        for cid, tool, outcome, j, proot in calls:
            if tool in EDIT and outcome == "success":
                p = rel_path(j.get("path"), proot, root)
                for k in by_path.get(p, ()):
                    first_edit.setdefault(k, cid)
        for k, eid in first_edit.items():
            combos += 1
            before += k in delivered[pair] and delivered[pair][k] < eid
    print(f"(a) (pair, entry) at an edit: {combos}; delivered on an earlier call: {before} "
          f"({pct(before, combos)}); rule >= 80%")

    # (b) bytes per pair
    per = sorted(pair_bytes.get(p, 0) for p in pairs)
    reached = [b for b in per if b]
    print(f"(b) bytes per pair: average {sum(per) / n:.0f} over all pairs, "
          f"{sum(reached) / max(len(reached), 1):.0f} over the pairs that got one; "
          f"p99 {per[min(int(0.99 * n), n - 1)]}; max {per[-1]}; rule average <= 2048")

    # (c) reach
    got = [p for p in pairs if delivered[p]]
    print(f"(c) reach: {len(got)} of {n} pairs ({pct(len(got), n)})")

    # (d) use
    used_pairs = used_entries = total_entries = 0
    for pair in got:
        used = set()
        for cid, tool, outcome, j, proot in pairs[pair]:
            for (box, key), did in delivered[pair].items():
                if cid <= did:
                    continue
                if tool == "run_command":
                    cmd = str(j.get("command", ""))
                    if re.search(rf"\bbox\s+{re.escape(box)}\s+show\s+{re.escape(key)}(\s|$|;|\|)", cmd):
                        used.add((box, key))
                elif tool == "memory" and j.get("action") == "read" and j.get("topic") == key:
                    used.add((box, key))
        total_entries += len(delivered[pair])
        used_entries += len(used)
        used_pairs += bool(used)
    print(f"(d) use: {used_pairs} of {len(got)} pairs with a delivery read a delivered entry "
          f"({pct(used_pairs, len(got))}); {used_entries} of {total_entries} (pair, entry) deliveries; "
          "a floor: a native read of the entry file is not seen")
    return 0


if __name__ == "__main__":
    sys.exit(main())
