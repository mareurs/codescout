"""Did the agent copy text that was never in the file? (edit_stale_match, retries that changed the text)

For each stale row whose retry changed the failing edit's text beyond whitespace (similar, different,
shorter piece, longer; same population as stale_retry_failing_edit.py), decide where the failing
edit's old_string came from, with git as the record of the file:

  A  in the last committed revision of the path before the failure
  B  not there, but a string this session itself wrote to the file earlier (new_string / content)
  C  in no earlier revision, but in a LATER one (the text the agent was about to write)
  D  in an earlier revision only, removed before the failure (the file moved on)
  E  in no revision and not written by the session: never in the file as far as the record shows

Uncommitted work of other sessions is not in git, so E is an upper bound on "invented". The retry's
best-matching string gets the same test A for comparison.

Read-only. Usage: python3 -I copied_text.py <usage.db> <repo-root>
"""
import difflib
import json
import re
import sqlite3
import subprocess
import sys
from collections import Counter, defaultdict
from datetime import datetime, timezone

db, ROOT = sys.argv[1], sys.argv[2].rstrip("/")
con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
WINDOW = 600

Q = """
SELECT id, called_at, session_id, tool_name, outcome, err_family,
       json_extract(input_json,'$.path'), json_extract(input_json,'$.workspace'), input_json, error_msg
FROM tool_calls
WHERE tool_name IN ('edit_file','edit_code','create_file','read_file') AND session_id IS NOT NULL
ORDER BY called_at, id
"""


def ts(s):
    return datetime.fromisoformat(s).replace(tzinfo=timezone.utc).timestamp()


def absf(p, ws):
    if not p:
        return None
    if p.startswith("/"):
        return p
    return (ws or ROOT).rstrip("/") + "/" + (p[2:] if p.startswith("./") else p)


def relpath(a):
    """Path relative to the repo root; a worktree path maps to the same relative path."""
    if not a or not a.startswith(ROOT + "/"):
        return None
    r = a[len(ROOT) + 1:]
    m = re.match(r"\.worktrees/[^/]+/(.*)", r)
    return m.group(1) if m else r


def edit_list(raw):
    try:
        j = json.loads(raw)
    except Exception:
        return None, []
    e = j.get("edits")
    if isinstance(e, str):
        try:
            e = json.loads(e)
        except Exception:
            e = None
    if isinstance(e, list):
        return "batch", [x for x in e if isinstance(x, dict)]
    if isinstance(j.get("old_string"), str):
        return "single", [j]
    return None, []


def written_texts(raw, tool):
    """Strings a call wrote: edit new_string(s), create_file content, edit_code body."""
    try:
        j = json.loads(raw)
    except Exception:
        return []
    out = []
    if tool == "create_file" and isinstance(j.get("content"), str):
        out.append(j["content"])
    if tool == "edit_code" and isinstance(j.get("body"), str):
        out.append(j["body"])
    if tool == "edit_file":
        _, items = edit_list(raw)
        out += [x["new_string"] for x in items if isinstance(x.get("new_string"), str)]
    return out


def collapse(s):
    return re.sub(r"\s+", " ", s).strip()


def classify(a, b):
    r = difflib.SequenceMatcher(None, a, b).ratio()
    if a == b:
        return "identical"
    if collapse(a) == collapse(b):
        return "whitespace only"
    if b in a:
        return "shorter piece"
    if a in b:
        return "longer"
    return "similar" if r >= 0.6 else "different"


def git(*args):
    p = subprocess.run(["git", "-C", ROOT, *args], capture_output=True, text=True, errors="replace")
    return p.returncode, p.stdout


def last_commit_before(rel, t):
    rc, out = git("log", "--all", f"--before=@{int(t)}", "-1", "--format=%H", "--", rel)
    out = out.strip()
    return out if rc == 0 and out else None


def blob_at(c, rel):
    rc, out = git("show", f"{c}:{rel}")
    return out if rc == 0 else None


def pickaxe(rel, s):
    """Commit times (epoch) of the revisions of the path in which the count of s changed."""
    rc, out = git("log", "--all", "--format=%ct", f"-S{s}", "--", rel)
    return [int(x) for x in out.split()] if rc == 0 else []


rows = [r for r in con.execute(Q)]
by_sid = defaultdict(list)
for r in rows:
    by_sid[r[2]].append(r)

res = Counter()
tiers = Counter()
ratios = defaultdict(list)
t3_samples = []
near = []
mid = []
classes = Counter()
by_mode = defaultdict(Counter)
samples = defaultdict(list)
retry_in_commit = Counter()
for sid, rs in by_sid.items():
    for i, (rid, at, _, tool, outcome, fam, p, ws, raw, err) in enumerate(rs):
        if not (tool == "edit_file" and fam == "edit_stale_match"):
            continue
        t = ts(at)
        f = absf(p, ws)
        nxt = None
        for (rid2, at2, _s, tool2, out2, fam2, p2, ws2, raw2, _e) in rs[i + 1:]:
            if ts(at2) - t > WINDOW:
                break
            if absf(p2, ws2) != f:
                continue
            if tool2 in ("edit_file", "edit_code") and out2 == "success":
                nxt = (tool2, raw2)
                break
        if nxt is None or nxt[0] != "edit_file":
            continue
        mode, fitems = edit_list(raw)
        _, ritems = edit_list(nxt[1])
        fo = [x["old_string"] for x in fitems if isinstance(x.get("old_string"), str)]
        ro = [x["old_string"] for x in ritems if isinstance(x.get("old_string"), str)]
        if mode is None or not fo or not ro:
            continue
        m = re.match(r"edits?\[(\d+)\]", err or "")
        k = int(m.group(1)) if m else 0
        if k >= len(fitems) or not isinstance(fitems[k].get("old_string"), str):
            continue
        bad = fitems[k]["old_string"]
        best = max(ro, key=lambda x: difflib.SequenceMatcher(None, bad, x).ratio())
        kind = classify(bad, best)
        if kind in ("identical", "whitespace only"):
            continue
        res["population (changed beyond whitespace)"] += 1
        rel = relpath(f)
        if rel is None:
            res["path outside the repo (not tested)"] += 1
            continue
        c = last_commit_before(rel, t)
        text = blob_at(c, rel) if c else None
        own = [w for r2 in rs[:i] if r2[3] in ("edit_file", "create_file", "edit_code")
               and r2[4] == "success" and absf(r2[6], r2[7]) == f
               for w in written_texts(r2[8], r2[3])]
        if text is not None and bad in text:
            cls = "A in the last committed revision before the failure"
        elif any(bad in w for w in own):
            cls = "B written by this session earlier, not in the last commit"
        else:
            times = pickaxe(rel, bad)
            if any(x > t for x in times) and not any(x <= t for x in times):
                cls = "C only in a later revision (text about to be written)"
            elif any(x <= t for x in times):
                cls = "D in an earlier revision only, removed before the failure"
            else:
                cls = "E in no revision and not written by the session"
        classes[cls] += 1
        by_mode[mode][cls] += 1
        known = set()
        for blob in [text or ""] + own + ro:
            known.update(ln.strip() for ln in blob.split("\n") if ln.strip())
        blines = [ln.strip() for ln in bad.split("\n") if ln.strip()]
        cov = sum(1 for ln in blines if ln in known) / max(1, len(blines))
        ratio = difflib.SequenceMatcher(None, bad, best).ratio()
        if cov == 1.0:
            tier = "T1 every line exists elsewhere (block not exact: join, indent, blank lines, order)"
        elif cov >= 0.5:
            tier = "T2 at least half of the lines exist, some never seen"
        else:
            tier = "T3 under half of the lines seen anywhere"
        tiers[(cls[0], tier)] += 1
        tiers[("all", tier)] += 1
        ratios[cls[0]].append(ratio)
        if 0.6 <= ratio < 0.9 and len(mid) < 14:
            mid.append((rid, mode, round(ratio, 2), [(tag, bad[i1:i2][:45], best[j1:j2][:45]) for tag, i1, i2, j1, j2 in
                        difflib.SequenceMatcher(None, bad, best).get_opcodes() if tag != "equal"][:4]))
        if ratio >= 0.9:
            ops = [(bad[i1:i2][:40], best[j1:j2][:40]) for tag, i1, i2, j1, j2 in
                   difflib.SequenceMatcher(None, bad, best).get_opcodes() if tag != "equal"]
            near.append((rid, mode, len(ops), ops[:3]))
        if cls[0] == "E" and tier.startswith("T3") and len(t3_samples) < 6:
            t3_samples.append((rid, mode, rel, round(cov, 2), round(ratio, 2), bad[:110].replace("\n", "\\n"), best[:110].replace("\n", "\\n")))
        if text is not None and best in text:
            retry_in_commit["retry text is in the last commit"] += 1
        elif text is not None:
            retry_in_commit["retry text is not in the last commit"] += 1
        if len(samples[cls]) < 3:
            samples[cls].append((rid, kind, rel, bad[:90].replace("\n", "\\n"), best[:90].replace("\n", "\\n")))

for k, v in res.items():
    print(f"{v:4d}  {k}")
print()
for k in sorted(classes):
    print(f"{classes[k]:4d}  {k}   (batch {by_mode['batch'][k]}, single {by_mode['single'][k]})")
print("\nthe retry's best-matching string, same test A:", dict(retry_in_commit))
print("\nline coverage of the failing text (tested rows):")
for key in sorted(tiers):
    print(f"{tiers[key]:4d}  {key[0]}  {key[1]}")
import statistics
for c in sorted(ratios):
    v = ratios[c]
    print(f"ratio failing-vs-retry, class {c}: n={len(v)} median {statistics.median(v):.2f} min {min(v):.2f} max {max(v):.2f}")
allr = [x for v in ratios.values() for x in v]
print("\nfailing text vs the retry's matching text, all tested rows (n=%d):" % len(allr))
for lo, hi, label in [(0.95, 1.01, "ratio >= 0.95 (a few characters differ)"), (0.9, 0.95, "0.90 to 0.95"),
                      (0.6, 0.9, "0.60 to 0.90 (partly the same text)"), (0.0, 0.6, "< 0.60 (largely other text: another edit or place)")]:
    print(f"{sum(1 for x in allr if lo <= x < hi):4d}  {label}")
print("\nnear misses (ratio >= 0.9): rows %d; by number of separate differences:" % len(near),
      dict(Counter(min(n, 4) for _, _, n, _ in near)))
for r in near[:22]:
    print("   ", r)
print("\nmiddle band 0.6 to 0.9, first rows (row id, mode, ratio, differences):")
for r in mid:
    print("   ", r)
print("\nE rows with T3 (row id, mode, path, coverage, ratio, failing text, retry text):")
for s in t3_samples:
    print("   ", s)
print("\nsamples (row id, change kind, path, failing text, retry text):")
for k in sorted(samples):
    print(k)
    for s in samples[k]:
        print("   ", s)
