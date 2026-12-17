"""Replay of the near-miss merge on what usage.db already records (the shadow run of the ADR
2026-12-17-a-near-miss-old-string-is-applied-as-a-merge-of-the-agent-s, without a new column or file).

A refused edit_file call is stored with its input_json (old_string, new_string, path) and its error_msg,
and error_msg carries the text of the nearest window of the file ("Nearest content at lines S-E:"). That
window is the file's own text at the refusal. For each refusal whose old_string is at least 0.9 similar to
the window (a one-line old_string: to the closest part of the line), the script merges the agent's change
onto the window with the heuristics H1 to H3 and compares the result with what the agent wrote on its retry.

Comparable rows: the retry's successful edit of the same file (same session, within 10 minutes) has an
old_string equal to the window text, and its new_string is at least 0.85 similar to the first new_string (a
retry that rewrote the text is not a test of the merge). Agreement: the merge result equals the retry's
new_string. Read-only. Usage: python3 -I near_miss_replay.py <usage.db> [--since YYYY-MM-DD]
"""
import difflib
import json
import re
import sqlite3
import sys
from datetime import datetime, timezone

def ops_of(a, b):
    return [(i1, i2, b[j1:j2]) for tag, i1, i2, j1, j2 in difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes() if tag != "equal"]


def merge3(base, ours, theirs):
    """Apply the agent's change (base->ours) and the file's text (base->theirs) onto base.
    Returns (merged or None on conflict, number of slips)."""
    ch, sl = ops_of(base, ours), ops_of(base, theirs)
    for c1, c2, _ in ch:
        for s1, s2, _ in sl:
            if s1 <= c2 and c1 <= s2:  # overlap or touch
                return None, len(sl)
    allops = sorted(ch + sl)
    out, pos = [], 0
    for i1, i2, rep in allops:
        out.append(base[pos:i1]); out.append(rep); pos = i2
    out.append(base[pos:])
    return "".join(out), len(sl)


def merge_ours_wins(base, ours, theirs):
    """H1: a slip that overlaps or touches a change is dropped (the agent's change wins there); other slips are kept."""
    ch, sl = ops_of(base, ours), ops_of(base, theirs)
    keep = [s for s in sl if not any(s[0] <= c2 and c1 <= s[1] for c1, c2, _ in ch)]
    out, pos = [], 0
    for i1, i2, rep in sorted(ch + keep):
        out.append(base[pos:i1]); out.append(rep); pos = i2
    out.append(base[pos:])
    return "".join(out)


def propagate_line_prefix(merged, base, theirs):
    """H2: if every slip at the start of a line is the same substitution a->b, a line the agent added that starts
    with a takes b too (the file writes its comment or list marker that way)."""
    subs = set()
    for i1, i2, rep in ops_of(base, theirs):
        ls = base.rfind("\n", 0, i1) + 1  # start of the line of the slip
        if i1 - ls <= 4 and i2 > i1 and len(rep) == i2 - i1:  # a same-length swap in the line's opening marker (//! for ///)
            subs.add((base[ls:i2], base[ls:i1] + rep))
    if len(subs) != 1:
        return merged
    a, b = next(iter(subs))
    if not a or not b:
        return merged
    known = set(base.split("\n"))
    return "\n".join(b + ln[len(a):] if ln.startswith(a) and ln not in known else ln for ln in merged.split("\n"))


def escape_adapt(new, base, theirs):
    """H3: if base and theirs differ only in the length of their backslash runs, give the runs of new the same
    lengths (the file escapes one level less or more than the agent did)."""
    run = re.compile(r"\\+")
    flat = lambda x: run.sub(lambda m: "\\", x)
    rb, rt = run.findall(base), run.findall(theirs)
    if flat(base) != flat(theirs) or len(rb) != len(rt) or rb == rt:
        return new
    mp = {}
    for a, b in zip(rb, rt):
        if mp.setdefault(len(a), len(b)) != len(b):
            return new  # the runs of one length map two ways: no single reading
    return run.sub(lambda m: "\\" * mp.get(len(m.group()), len(m.group())), new)



def best_fragment(needle, hay):
    """Sellers: (distance, start, end) of the closest part of hay to needle."""
    n, m = len(needle), len(hay)
    prev = [(0, j) for j in range(m + 1)]
    for i in range(1, n + 1):
        cur = [(i, 0)] + [None] * m
        for j in range(1, m + 1):
            sub = (prev[j - 1][0] + (needle[i - 1] != hay[j - 1]), prev[j - 1][1])
            dele = (prev[j][0] + 1, prev[j][1])
            ins = (cur[j - 1][0] + 1, cur[j - 1][1])
            cur[j] = min((sub, dele, ins), key=lambda c: c[0])
        prev = cur
    return min(((d, s, j) for j, (d, s) in enumerate(prev)), key=lambda t: (t[0], abs((t[2] - t[1]) - n)))


def norm(x):
    return "\n".join(l.strip() for l in x.strip("\n").split("\n"))


def ts(s):
    return datetime.fromisoformat(s).replace(tzinfo=timezone.utc).timestamp()


def edits_of(raw):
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


db = sys.argv[1]
since = sys.argv[sys.argv.index("--since") + 1] if "--since" in sys.argv else "0000"
con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
rows = con.execute("""select id, called_at, session_id, tool_name, outcome, err_family,
  json_extract(input_json,'$.path'), input_json, error_msg from tool_calls
  where tool_name='edit_file' and session_id is not null and called_at >= ? order by called_at, id""", (since,)).fetchall()
by_sid = {}
for r in rows:
    by_sid.setdefault(r[2], []).append(r)

out = []
stats = {"stale rows": 0, "with a window": 0, "near miss (>=0.9)": 0, "retry matched the window text": 0, "comparable (retry kept the text)": 0}
for sid, rs in by_sid.items():
    for i, (rid, at, _, tool, outcome, fam, path, raw, err) in enumerate(rs):
        if fam != "edit_stale_match":
            continue
        stats["stale rows"] += 1
        m = re.search(r"Nearest content at lines (\d+)-(\d+):\n", err or "")
        if not m:
            continue
        stats["with a window"] += 1
        s, e = int(m.group(1)), int(m.group(2))
        body = (err[m.end():]).split("\n")
        window_lines = body[: e - s + 1]
        if len(window_lines) != e - s + 1:
            continue
        mode, items = edits_of(raw)
        mi = re.match(r"edit\[(\d+)\]", err or "")
        k = int(mi.group(1)) if mi else 0
        if mode is None or k >= len(items) or not isinstance(items[k].get("old_string"), str) or not isinstance(items[k].get("new_string"), str):
            continue
        old, new = items[k]["old_string"], items[k]["new_string"]
        old_lines = old.split("\n")
        if len(old_lines) > 1 and old_lines[-1] == "":
            old_lines.pop()
        if len(old_lines) != len(window_lines):
            continue
        if len(old_lines) == 1:
            needle, hay = old_lines[0].strip(), window_lines[0].strip()
            if len(needle) < 10 or len(needle) > 200 or not hay:
                continue
            d, st, en = best_fragment(needle, hay)
            if d == 0 or d > len(needle) // 10:
                continue  # d == 0: only the indentation differs, which the recovery ladder repairs
            old_c, theirs = needle, hay[st:en]
            new_c = new.strip() if old.strip() == old else new  # a stripped needle is compared with the stripped new text
        else:
            old_c, theirs, new_c = "\n".join(old_lines), "\n".join(window_lines), new
            if norm(old_c) == norm(theirs):
                continue  # only the indentation differs
            if difflib.SequenceMatcher(None, old_c, theirs, autojunk=False).ratio() < 0.9:
                continue
        stats["near miss (>=0.9)"] += 1
        h = propagate_line_prefix(merge_ours_wins(old_c, escape_adapt(new_c, old_c, theirs), theirs), old_c, theirs)
        strict, _ = merge3(old_c, new_c, theirs)
        # the retry
        t0 = ts(at)
        retry = None
        for (rid2, at2, _s, tool2, out2, fam2, p2, raw2, e2) in rs[i + 1:]:
            if ts(at2) - t0 > 600:
                break
            if p2 != path or out2 != "success":
                continue
            _, ritems = edits_of(raw2)
            for it in ritems:
                if isinstance(it.get("old_string"), str) and norm(it["old_string"]) == norm(theirs) and isinstance(it.get("new_string"), str):
                    retry = it
                    break
            break
        if retry is None:
            continue
        stats["retry matched the window text"] += 1
        rnew = retry["new_string"]
        if len(old_lines) == 1:
            rnew = rnew.strip()
        if difflib.SequenceMatcher(None, new_c, rnew, autojunk=False).ratio() < 0.85:
            continue
        stats["comparable (retry kept the text)"] += 1
        out.append((rid, len(old_lines), round(difflib.SequenceMatcher(None, old_c, theirs, autojunk=False).ratio(), 3),
                    strict == rnew if strict is not None else None, h == rnew))

for k, v in stats.items():
    print(f"{v:4d}  {k}")
print()
for lo in (0.9, 0.95):
    sel = [r for r in out if r[2] >= lo]
    print(f"ratio >= {lo}: {len(sel)} comparable rows; strict merge agrees {sum(1 for r in sel if r[3])}; H1+H2+H3 agrees {sum(1 for r in sel if r[4])}"
          f" ({(100 * sum(1 for r in sel if r[4]) // max(1, len(sel)))}%)")
print("one-line rows:", len([r for r in out if r[1] == 1]), "agree", len([r for r in out if r[1] == 1 and r[4]]))
print("disagreeing rows (id, lines, ratio):", [(r[0], r[1], r[2]) for r in out if not r[4]])
