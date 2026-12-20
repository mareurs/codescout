"""S2 live measure: what the `anchored-entries` engine delivered, by (session, agent) pair.

Run: python3 -I s2_live_measure.py <repo root> [--since 'YYYY-MM-DD[ HH:MM]'] [--sha SHA ...] [--clean-only]

Reads <root>/.codescout/usage.db (`tool_calls`) and the entry files of
<root>/docs/boxes/<box>/<collection>/*.md (an entry with `archived:` left out). An entry is
named by its collection's address `<box>/<collection>`; a delivery key from a binary that
predates the box layout (`anchored:<collection>/<key>`) is read as that address when exactly
one box holds the collection.

Only the rows of a binary that has the engine count: the history of `codescout_sha`, read in the
codescout clone that holds this script (so <repo root> may be another repository), holds
5d471e3cb (`git merge-base --is-ancestor`) or, because the branch is rebased, a commit with its
patch-id 7cf5d66149d0. A dirty build (`codescout_dirty` set) counts too: the shared checkout always
holds a peer's uncommitted files, so a rule that left every dirty build out counted 8 deliveries
in 0.7 days of 3,300 rows (2026-11-25). The script prints how many counted rows came from a dirty
build; `--clean-only` leaves them out. `--sha` (repeatable, prefix match) accepts a binary that
fails the engine check. The script prints how many rows and pairs it left out, and why. Day 0 of
the window is the restart of the first binary with the engine: pass it with --since (UTC, as
`called_at`). Without --since the window starts at the first counted row with a delivery.
A row whose `project_root` is the checkout or a linked worktree that exists counts, and its edits are
judged against the entry files of that worktree (its branch's entries), as the engine reads them. A
root that is gone is classed by `root_class`: `snapshot` (the script saved a snapshot of it at an
earlier run, in `<root>/.codescout/s2-roots/`, and judges it from that), `unjudged` (gone, under this
repository's path, no snapshot: counted and left out) or `other` (another project, or a gone root
that cannot be shown to be this repository's: left out; a gone worktree of this repository outside its
path, such as `../<repo>-wt/x`, falls here). Each run saves a snapshot of every live
root. The line `roots (counted binaries): ...` gives the rows, pairs and delivery records of each
class, and `snapshots: ...` says what was saved. Design:
docs/superpowers/specs/2026-12-09-s2-measure-keeps-the-rows-of-gone-worktrees-design.md.

A delivery is a record of `deliveries_json` with engine `anchored-entries`. Its `ledger_keys`
hold one `anchored:<box>/<collection>/<key>` per entry shown, and its `blocks` hold the bytes of the one
block it appended (`{"sha256": ..., "bytes": N}`). The bytes come from that field; no line
length is guessed. A pair is one (cc_session_id, agent_id); a row without a cc_session_id is not
counted.
Without the companion's principal stamp (another harness, or Claude Code without the companion) every
row has a NULL agent_id, so a parent and its subagents fall into ONE pair: a delivery to the parent
counts as a delivery to the subagent, and (a), (c) and (d) read high, not low. Codex sends a shared
root sessionId and no principal stamp, and the ledger ignores that native root, so its pairs do not
separate.

Prints:
  (a) of the (pair, entry) combinations at an edit (edit_code, edit_file, create_file on a path
      the entry anchors, outcome success), the share whose entry was delivered on an EARLIER
      call of the same pair. The entry's anchors are those of its file today. This is the ADR
      rule and is printed as it was fixed.
  (a') the same, without the combinations whose entry was created after the pair's last read of
      the file before the edit (after the edit itself when the pair never read it): such an entry
      did not exist when it could have been delivered, so (a) counts it as a miss for a reason the
      engine cannot change. The day comes from `created:` of the entry file, else its key; an entry
      created on the same day stays in. (a') checks (a); it does not replace the rule. (a) has had
      no threshold since the amendment of 2026-12-08.
  (e) use lift, the pass rule of the amendment of 2026-12-08 (fixed before any data of its window;
      run with `--since` set to the time of that amendment): over the combinations of (a'), the
      share in which the pair read the entry before the edit (`box <box> show <key>` or a `memory`
      read of the topic), for entries delivered before the edit minus the share for entries not
      delivered. S2 passes at a lift of at least 15 points, with at least 150 combinations in each
      group and a window of at least 14 days; with fewer it prints NO VERDICT or NO RULING. A
      pair that reads files before editing may be more careful in other ways too, so a lift is
      evidence of use, not proof of cause.
  (e') a check, NOT the rule: (e) with a codescout `read_file` of the entry file
      (`docs/boxes/<box>/<key>.md`) also counted as a read. (e)'s read was fixed before its window
      and misses that path; (e') shows how much, and never decides.
  (b) bytes per pair of the delivered blocks, over the pairs that got at least one delivery (the
      operator's ruling of 2026-12-20 on the rule's denominator): the average, the median, the
      p99 and the max; then the average over all pairs of the window (a pair with no delivery is 0).
  (c) reach: the pairs with at least one delivery, of all pairs of the window.
  (d) use: the pairs that, after a delivery, run `codescout box <box> show <key>` or read the
      `memory` topic <key> for a key delivered to them; then the same with a `read_file` of the
      entry file also counted.
Exit 0, also when there is no counted delivery: before the first one it prints
"no anchored-entries deliveries from a clean binary with the engine (5d471e3cb) yet" and the
left-out line. The ADR rule of S2 (2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a),
as amended on 2026-12-08: (e), a lift of at least 15 points with at least 150 combinations per
group over at least 14 days; and (b), an average of at most 2048 B over the pairs that got a
delivery (denominator ruled 2026-12-20). (a), (a'), (c), (d) and (e') have no threshold.
"""
import collections, datetime, hashlib, json, pathlib, re, sqlite3, subprocess, sys

EDIT = {"edit_code", "edit_file", "create_file"}
ENGINE = "anchored-entries"
PREFIX = "anchored:"
ENGINE_SHA = "5d471e3cb"
ENGINE_PATCH_ID = "7cf5d66149d0"
ENGINE_SUBJECT = "anchored-entries: a box entry anchored at a file arrives"
NONE_LINE = f"no {ENGINE} deliveries from a clean binary with the engine ({ENGINE_SHA})"
LIFT_POINTS = 15  # (e): the amendment of 2026-12-08, fixed before any data of its window
MIN_GROUP = 150
MIN_DAYS = 14


def frontmatter(text):
    if not text.startswith("---"):
        return None
    parts = text.split("\n---", 1)
    return parts[0][3:] if len(parts) == 2 else None


def status_classes(fm):
    """status -> class, from `statuses:` as an indented block or an inline `{a: b, ...}` map."""
    m = re.search(r"^statuses:[ \t]*(.*)$", fm, re.M)
    if not m:
        return {}
    inline = m.group(1).strip()
    if inline.startswith("{"):
        return dict(re.findall(r"([\w-]+)\s*:\s*(\w+)", inline))
    classes = {}
    for line in fm[m.end():].splitlines()[1:]:
        if not line[:1].isspace():
            break  # the first line that is not indented ends the block
        kv = re.match(r"\s+([\w-]+):\s*(\w+)\s*$", line)
        if kv:
            classes[kv.group(1)] = kv.group(2)
    return classes


def load_entries(root):
    """(address, key) -> anchored paths, for the live entries that anchor at least one file."""
    entries = {}
    for readme in sorted((root / "docs/boxes").glob("*/*/readme.md")):
        fm = frontmatter(readme.read_text())
        if not fm or not re.search(r"^kind: collection$", fm, re.M):
            continue
        box = f"{readme.parent.parent.name}/{readme.parent.name}"
        classes = status_classes(fm)
        for f in sorted(readme.parent.glob("*.md")):
            if f.name == "readme.md":
                continue
            efm = frontmatter(f.read_text())
            if not efm or re.search(r"^archived:", efm, re.M):
                continue
            st = re.search(r"^status: (.*)$", efm, re.M)
            if not st or classes.get(st.group(1).strip(), "open") == "terminal":
                continue
            if not re.search(r"^anchors:", efm, re.M):
                continue
            paths = []
            for line in re.split(r"^anchors:\s*\n", efm, maxsplit=1, flags=re.M)[1].splitlines():
                if not line.lstrip().startswith("- "):
                    break  # the list ends at the first line that is not an item
                m = re.match(r"\s*- ['\"]?([^ '\"]+)", line)
                if m:  # an odd item line is skipped, not fatal
                    paths.append(m.group(1).split("#")[0])
            if paths:
                entries[(box, f.stem)] = paths
    return entries


def address_of(box, addresses):
    """The address `<box>/<collection>` of a delivery's box: as given when it has one, else the
    one address whose collection has that name (a key from a binary before the box layout)."""
    if "/" in box:
        return box
    named = [a for a in addresses if a.rsplit("/", 1)[1] == box]
    return named[0] if len(named) == 1 else box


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


_CREATED = {}


def _reads_entry(tool, j, box, key):
    """True when the call reads the entry: `codescout box <box> show <key>`, or a `memory` read of
    the topic <key>. This is the read of the (e) rule, fixed on 2026-12-08: a codescout `read_file`
    of the entry file is not counted here (see `_reads_entry_file`), a native read is not seen."""
    if tool == "run_command":
        cmd = str(j.get("command", ""))
        shown = rf"(?:{re.escape(box)}|{re.escape(box.rsplit('/', 1)[-1])})"
        return bool(re.search(rf"\bbox\s+{shown}\s+show\s+{re.escape(key)}(\s|$|;|\|)", cmd))
    return tool == "memory" and j.get("action") == "read" and j.get("topic") == key

def _reads_entry_file(tool, j, box, key):
    """True when the call is a codescout `read_file` of the entry file
    `docs/boxes/<box>/<key>.md`. Counted only by the (e') check and the wider (d) count, never by
    the (e) rule: the rule's read was fixed on 2026-12-08, before its window's data."""
    if tool != "read_file":
        return False
    path = str(j.get("path", "")).replace("\\", "/")
    want = f"docs/boxes/{box}/{key}.md"
    return path == want or path.endswith("/" + want)


def window_note(days):
    """The header's warning when the window is shorter than the rule's minimum."""
    return "" if days >= MIN_DAYS else f", UNDER {MIN_DAYS} days: no ruling"


def bytes_line(per):
    """The (b) line from the bytes of every pair of the window (0 for a pair with no delivery).
    The rule averages over the pairs that got one (operator ruling of 2026-12-20), so the median,
    the p99 and the max are taken over those pairs too; the all-pairs average is printed last."""
    n = len(per)
    reached = sorted(b for b in per if b)
    k = len(reached)
    at = lambda q: reached[min(int(q * k), k - 1)] if k else 0
    return (f"(b) bytes per pair that got a delivery: average {sum(reached) / max(k, 1):.0f} over "
            f"the {k} pairs that got one (the rule: <= 2048, denominator ruled 2026-12-20); "
            f"median {at(0.5)}; p99 {at(0.99)}; max {reached[-1] if k else 0}; "
            f"average over all {n} pairs {sum(per) / max(n, 1):.0f}")


def created_day(home, box, key):
    """The day an entry was created: `created:` of its file, else the date its key starts with."""
    k = (home, box, key)
    if k not in _CREATED:
        day = ""
        f = home / "docs/boxes" / box / f"{key}.md"
        try:
            m = re.search(r"^created: *['\"]?(\d{4}-\d{2}-\d{2})", frontmatter(f.read_text()) or "", re.M)
            day = m.group(1) if m else ""
        except OSError:
            pass
        _CREATED[k] = day or (key[:10] if re.match(r"\d{4}-\d{2}-\d{2}", key) else "")
    return _CREATED[k]

SNAP_DIR = ".codescout/s2-roots"


def root_key(home):
    """The file stem of a root's snapshot: a hash of its resolved path, so two worktrees with one
    directory name under different parents do not share a file."""
    return hashlib.sha1(str(home).encode()).hexdigest()[:16]


def save_snapshot(root, home, today):
    """Writes what the script knows of the entries of `home` to `<root>/SNAP_DIR/<key>.json`: the
    anchor map and each entry's creation day. The folder holds a `.gitignore` of `*`, so a snapshot
    is never committed by a broad `git add`. False when the folder cannot be written or an entry
    file cannot be read (an `OSError`, or a `ValueError` such as a bad encoding)."""
    try:
        anchors = collections.defaultdict(list)
        created = {}
        for (box, key), paths in load_entries(home).items():
            created[f"{box}\t{key}"] = created_day(home, box, key)
            for p in paths:
                anchors[p].append([box, key])
        folder = root / SNAP_DIR
        folder.mkdir(parents=True, exist_ok=True)
        (folder / ".gitignore").write_text("*\n")
        data = {"home": str(home), "taken": today,
                "anchors": {p: sorted(v) for p, v in anchors.items()}, "created": created}
        (folder / f"{root_key(home)}.json").write_text(json.dumps(data, sort_keys=True))
        return True
    except (OSError, ValueError):
        return False


def load_snapshot(root, home):
    """The snapshot of `home`, or None when it is absent, not JSON, or lacks a field."""
    try:
        data = json.loads((root / SNAP_DIR / f"{root_key(home)}.json").read_text())
    except (OSError, ValueError):
        return None
    ok = isinstance(data, dict) and all(k in data for k in ("taken", "anchors", "created"))
    return data if ok else None


def root_class(home, root, roots, snapshot):
    """How a row's `project_root` is judged: `live` (the checkout or a linked worktree that exists),
    `snapshot` (gone, with a snapshot), `unjudged` (gone, under this repository's path, no
    snapshot) or `other` (anything else: another project, or a gone root that cannot be shown to be
    this repository's)."""
    if home in roots and home.is_dir():
        return "live"
    if snapshot is not None:
        return "snapshot"
    return "unjudged" if str(home).startswith(str(root) + "/") else "other"


def count_deliveries(dj):
    """The number of `anchored-entries` records in a row's `deliveries_json`; 0 when it has none."""
    try:
        records = json.loads(dj) if dj else []
    except ValueError:
        return 0
    return sum(1 for r in records if isinstance(r, dict) and r.get("engine") == ENGINE) \
        if isinstance(records, list) else 0

ROOT_CLASSES = ("live", "snapshot", "unjudged", "other")
# The reason a row of each class is left out of the measure; None when it counts.
ROOT_REASON = {"live": None, "snapshot": None, "unjudged": "gone worktree without a snapshot",
               "other": "another or gone project root"}


def roots_line(stats):
    """One line: the rows, pairs and delivery records of the rows of counted binaries, by root class."""
    return "roots (counted binaries): " + "; ".join(
        f"{c} {stats[c]['rows']} rows, {len(stats[c]['pairs'])} pairs, "
        f"{stats[c]['deliveries']} deliveries" for c in ROOT_CLASSES)






def pct(n, d):
    return f"{100 * n / d:.1f}%" if d else "n/a"


def git(root, *args, data=None):
    return subprocess.run(["git", "-C", str(root), *args], input=data, capture_output=True)


def has_engine(root, sha):
    """Whether the history of `sha` holds the engine commit, by ancestry or by patch-id."""
    if git(root, "merge-base", "--is-ancestor", ENGINE_SHA, sha).returncode == 0:
        return True
    log = git(root, "log", "--format=%H", "--fixed-strings", f"--grep={ENGINE_SUBJECT}", sha)
    for c in log.stdout.decode().split() if log.returncode == 0 else []:
        pid = git(root, "patch-id", "--stable", data=git(root, "show", c).stdout)
        if pid.stdout.decode().startswith(ENGINE_PATCH_ID):
            return True
    return False


class Binaries:
    """Classifies the binary of a row: None when it counts, else the reason it is left out."""

    def __init__(self, root, allow, clean_only=False):
        self.root, self.allow, self.clean_only, self.cache = root, allow, clean_only, {}

    def reason(self, sha, dirty):
        k = (sha, dirty)
        if k not in self.cache:
            self.cache[k] = self._reason(sha, dirty)
        return self.cache[k]

    def _reason(self, sha, dirty):
        if sha and any(sha.startswith(a) or a.startswith(sha) for a in self.allow):
            return None
        if not sha or sha == "unknown":
            return "no sha"
        if dirty and self.clean_only:
            return "dirty build"
        if git(self.root, "cat-file", "-e", f"{sha}^{{commit}}").returncode != 0:
            return "sha not in this clone"
        return None if has_engine(self.root, sha) else "history without the engine"


def parse_since(s):
    s = s.strip().replace("T", " ")
    for fmt in ("%Y-%m-%d %H:%M", "%Y-%m-%d"):
        try:
            return datetime.datetime.strptime(s, fmt).strftime(fmt)
        except ValueError:
            pass
    sys.exit(f"--since {s!r}: expected YYYY-MM-DD or 'YYYY-MM-DD HH:MM' (UTC)")


def left_out_line(rows_out, pairs_all, pairs_kept):
    reasons = ", ".join(f"{r} {n}" for r, n in rows_out.most_common()) or "none"
    gone = len(pairs_all - pairs_kept)
    return (f"left out: {sum(rows_out.values())} rows ({reasons}); "
            f"{gone} of {len(pairs_all)} pairs have no row left")


def main():
    args = sys.argv[1:]
    since, allow = None, []
    while "--since" in args:
        i = args.index("--since")
        since = parse_since(args[i + 1])
        del args[i:i + 2]
    clean_only = "--clean-only" in args
    args = [a for a in args if a != "--clean-only"]
    while "--sha" in args:
        i = args.index("--sha")
        allow += [a for a in args[i + 1].split(",") if a]
        del args[i:i + 2]
    root = pathlib.Path(args[0]).resolve()
    path = root / ".codescout/usage.db"
    db = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        has_rows = db.execute("select 1 from tool_calls limit 1").fetchone()
    except sqlite3.OperationalError as e:
        print(f"no tool_calls in {path} ({e})")
        return 0
    if not has_rows:
        print(f"no tool calls in {path}")
        return 0
    # A row's codescout_sha is a commit of codescout, not of the measured repository: check it in the
    # codescout clone that holds this script, so another repository can be measured.
    binaries = Binaries(pathlib.Path(__file__).resolve().parent, allow, clean_only)
    # The roots of this repository: the checkout and its linked worktrees. The engine reads the box
    # files of the call's own root, so a row is judged against the entries of that root.
    listed = git(root, "worktree", "list", "--porcelain").stdout.decode().splitlines()
    roots = {root} | {pathlib.Path(ln[len("worktree "):]).resolve()
                      for ln in listed if ln.startswith("worktree ")}

    if since is None:
        # The first COUNTED row with a delivery: a dirty or pre-engine build does not set it.
        dropped = collections.Counter()
        for at, sha, dirty in db.execute(
                "select called_at, codescout_sha, codescout_dirty from tool_calls "
                "where cc_session_id is not null and deliveries_json like ? order by id",
                (f'%"{ENGINE}"%',)):
            r = binaries.reason(sha, dirty)
            if r is None:
                since = at[:19]
                break
            dropped[r] += 1
        if since is None:
            reasons = ", ".join(f"{r} {n}" for r, n in dropped.most_common()) or "none"
            print(f"{NONE_LINE} yet; left out: {sum(dropped.values())} rows with a delivery "
                  f"({reasons})")
            return 0

    rows = db.execute(
        "select id, cc_session_id, ifnull(agent_id, ''), tool_name, outcome, input_json, "
        "project_root, deliveries_json, called_at, codescout_sha, codescout_dirty "
        "from tool_calls where cc_session_id is not null and called_at >= ? order by id",
        (since,)).fetchall()

    stats = {c: {"rows": 0, "pairs": set(), "deliveries": 0} for c in ROOT_CLASSES}
    snaps, snap_roots = {}, {}  # home -> its snapshot or None; gone roots judged from a snapshot
    saved = [h for h in sorted(roots) if h.is_dir()]
    today = datetime.date.today().isoformat()
    failed = [h for h in saved if not save_snapshot(root, h, today)]
    pairs = collections.defaultdict(list)  # pair -> [(id, tool, outcome, input, project_root)]
    at_of = {}  # call id -> called_at, for the (a') split
    delivered = collections.defaultdict(dict)  # pair -> {(box, key): first delivery call id}
    pair_bytes = collections.Counter()
    rows_out = collections.Counter()
    pairs_all = set()
    n_deliveries = 0
    counted = counted_dirty = 0
    last_at = since
    for cid, sid, aid, tool, outcome, inp, proot, dj, at, sha, dirty in rows:
        pair = (sid, aid)
        pairs_all.add(pair)
        r = binaries.reason(sha, dirty)
        if r is None:
            # A row of a binary that counts is judged by its root: a live root, a gone root with a
            # snapshot, a gone root of this repository without one (unjudged), or another root.
            cls = "live"
            if proot:
                home = pathlib.Path(proot).resolve()
                if home not in snaps:
                    snaps[home] = load_snapshot(root, home)
                cls = root_class(home, root, roots, snaps[home])
                if cls == "snapshot" and home not in snap_roots:
                    snap_roots[home] = snaps[home]
                    for k, day in snaps[home]["created"].items():
                        _CREATED[(home, *k.split("\t", 1))] = day
            st = stats[cls]
            st["rows"] += 1
            st["pairs"].add(pair)
            st["deliveries"] += count_deliveries(dj)
            r = ROOT_REASON[cls]
        if r is not None:
            rows_out[r] += 1
            continue
        last_at = at
        counted += 1
        counted_dirty += bool(dirty)
        try:
            j = json.loads(inp or "{}")
        except Exception:
            j = {}
        pairs[pair].append((cid, tool, outcome, j if isinstance(j, dict) else {}, proot))
        at_of[cid] = at
        try:
            records = json.loads(dj) if dj else []
        except Exception:
            records = []
        for rec in records if isinstance(records, list) else []:
            if not isinstance(rec, dict) or rec.get("engine") != ENGINE:
                continue
            keys = [k[len(PREFIX):].rsplit("/", 1) for k in rec.get("ledger_keys", [])
                    if isinstance(k, str) and k.startswith(PREFIX) and "/" in k]
            if not keys:
                continue
            n_deliveries += 1
            pair_bytes[pair] += sum(b.get("bytes", 0) for b in rec.get("blocks", [])
                                    if isinstance(b, dict))
            for box, key in keys:
                delivered[pair].setdefault((box, key), cid)

    left = left_out_line(rows_out, pairs_all, set(pairs))
    notes = [roots_line(stats)]
    notes += [f"snapshot used: {h} taken {s['taken']}" for h, s in snap_roots.items()]
    notes.append(f"snapshots: not saved ({len(failed)} of {len(saved)} roots could not be written)"
                 if failed else f"snapshots: {len(saved)} roots saved in {root / SNAP_DIR}")
    if not n_deliveries:
        print(f"{NONE_LINE} since {since}; {left}")
        print("\n".join(notes))
        return 0

    days = (datetime.datetime.fromisoformat(last_at)
            - datetime.datetime.fromisoformat(since)).total_seconds() / 86400
    n = len(pairs)
    print(f"window {since}..{last_at[:19]} ({days:.1f} days"
          f"{window_note(days)}); pairs {n}; deliveries {n_deliveries}")
    print(left)
    print(f"counted: {counted} rows, {counted_dirty} from a dirty build "
          f"({'left out by --clean-only' if clean_only else 'counted; --clean-only leaves them out'})")
    print("\n".join(notes))

    # (a) combinations at an edit
    addresses = {box for box, _ in load_entries(root)} | {
        f"{r.parent.parent.name}/{r.parent.name}" for r in (root / "docs/boxes").glob("*/*/readme.md")}
    for pair in list(delivered):
        merged = {}
        for (box, key), cid in delivered[pair].items():
            k = (address_of(box, addresses), key)
            merged[k] = min(cid, merged.get(k, cid))  # the first delivery of the entry
        delivered[pair] = merged
    by_root = {}  # root -> {path: {(address, key)}}, the anchors of that root's entry files today
    combos = before = 0
    combos2 = before2 = excluded = 0  # (a'): the combinations that could have been delivered
    lift = {True: [0, 0], False: [0, 0]}  # (e): delivered before the edit -> [combinations, read]
    lift_wide = {True: [0, 0], False: [0, 0]}  # (e'): the same, a read_file of the entry also read
    for pair, calls in pairs.items():
        first_edit = {}
        for cid, tool, outcome, j, proot in calls:
            if tool in EDIT and outcome == "success":
                home = pathlib.Path(proot).resolve() if proot else root
                if home not in by_root:
                    by_root[home] = collections.defaultdict(set)
                    if home in snap_roots:
                        for p, keys in snap_roots[home]["anchors"].items():
                            by_root[home][p].update(tuple(k) for k in keys)
                    else:
                        for k, paths in load_entries(home).items():
                            for p in paths:
                                by_root[home][p].add(k)
                p = rel_path(j.get("path"), proot, root)
                for k in by_root[home].get(p, ()):
                    first_edit.setdefault(k, (cid, p, home))
        for k, (eid, p, home) in first_edit.items():
            ok = k in delivered[pair] and delivered[pair][k] < eid
            combos += 1
            before += ok
            # (a'): the last call of the pair that named the file before the edit, else the edit
            # itself, is the latest moment the entry could have been delivered. An entry created
            # after that day did not exist then. The creation day is the `created:` of the entry
            # file, else the date in its key; same-day entries stay in, so (a') is not generous.
            named = [c for (c, _t, _o, jj, pr) in calls
                     if c < eid and rel_path(jj.get("path"), pr, root) == p]
            ref_day = at_of[named[-1] if named else eid][:10]
            if created_day(home, k[0], k[1]) > ref_day:
                excluded += 1
                continue
            combos2 += 1
            before2 += ok
            read = any(c < eid and _reads_entry(t, jj, k[0], k[1])
                       for (c, t, _o, jj, _pr) in calls)
            lift[bool(ok)][0] += 1
            lift[bool(ok)][1] += read
            read_wide = read or any(c < eid and _reads_entry_file(t, jj, k[0], k[1])
                                    for (c, t, _o, jj, _pr) in calls)
            lift_wide[bool(ok)][0] += 1
            lift_wide[bool(ok)][1] += read_wide
    print(f"(a) (pair, entry) at an edit: {combos}; delivered on an earlier call: {before} "
          f"({pct(before, combos)}); reported, no threshold since 2026-12-08")
    print(f"(a') the same without {excluded} combinations whose entry was created after the last "
          f"read of the file before the edit (it could not have been delivered): "
          f"{combos2}; delivered on an earlier call: {before2} ({pct(before2, combos2)}); "
          f"NOT the ADR rule, a check on it")
    # (e) the pass rule of the amendment of 2026-12-08: does delivery raise use?
    (nd, rd), (nn, rn) = lift[True], lift[False]
    rate = lambda r, n: 100 * r / n if n else 0.0
    diff = rate(rd, nd) - rate(rn, nn)
    if days < MIN_DAYS:
        verdict = f"NO RULING: window under {MIN_DAYS} days"
    elif min(nd, nn) < MIN_GROUP:
        verdict = f"NO VERDICT: a group has fewer than {MIN_GROUP} combinations"
    else:
        verdict = "PASS" if diff >= LIFT_POINTS else "FAIL"
    print(f"(e) use lift, of the {nd + nn} combinations of (a'): delivered before the edit {nd}, "
          f"read before the edit {rd} ({pct(rd, nd)}); not delivered {nn}, read {rn} ({pct(rn, nn)}); "
          f"lift {diff:+.1f} points; rule >= +{LIFT_POINTS} points, >= {MIN_GROUP} per group, "
          f">= {MIN_DAYS} days: {verdict}")
    (wd, wrd), (wn, wrn) = lift_wide[True], lift_wide[False]
    print(f"(e') check, NOT the rule: (e) with a read_file of the entry file also counted as a read: "
          f"delivered before the edit {wd}, read {wrd} ({pct(wrd, wd)}); not delivered {wn}, "
          f"read {wrn} ({pct(wrn, wn)}); lift {rate(wrd, wd) - rate(wrn, wn):+.1f} points")

    # (b) bytes per pair
    print(bytes_line([pair_bytes.get(p, 0) for p in pairs]))

    # (c) reach
    got = [p for p in pairs if delivered[p]]
    print(f"(c) reach: {len(got)} of {n} pairs ({pct(len(got), n)})")

    # (d) use
    used_pairs = used_entries = total_entries = 0
    wide_pairs = wide_entries = 0  # the same, a read_file of the entry file also a read
    for pair in got:
        used, wide = set(), set()
        for cid, tool, outcome, j, proot in pairs[pair]:
            for (box, key), did in delivered[pair].items():
                if cid <= did:
                    continue
                if _reads_entry(tool, j, box, key):
                    used.add((box, key))
                    wide.add((box, key))
                elif _reads_entry_file(tool, j, box, key):
                    wide.add((box, key))
        total_entries += len(delivered[pair])
        used_entries += len(used)
        used_pairs += bool(used)
        wide_entries += len(wide)
        wide_pairs += bool(wide)
    print(f"(d) use: {used_pairs} of {len(got)} pairs with a delivery read a delivered entry "
          f"({pct(used_pairs, len(got))}); {used_entries} of {total_entries} (pair, entry) deliveries; "
          f"with a read_file of the entry file also a read: {wide_pairs} pairs "
          f"({pct(wide_pairs, len(got))}), {wide_entries} deliveries; "
          "a floor: a native read of the entry file is not seen")
    return 0


if __name__ == "__main__":
    sys.exit(main())
