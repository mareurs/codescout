"""Would a merge of the agent's change onto the file's text have written what the agent wrote on its retry?

Population: the stale rows of copied_text.py (retry changed the failing edit beyond whitespace) whose failing
old_string is at least 0.9 similar to the text the retry matched. For each row, a 3-way merge on characters:
base = the failing old_string, ours = its new_string (the agent's change), theirs = the text the retry matched
(the file's text). A slip (base to theirs) that overlaps or touches a change (base to ours) is a conflict.
A clean merge is compared with the new_string of the retry's best-matching edit. The file text is the retry's
matched text, so window uniqueness is checked only against the last committed revision (a rough guide).
Three heuristics are measured on top of the strict merge: H1 (on a conflict the agent's change wins),
H2 (a same-length swap in a line's opening marker is applied to the lines the agent added), H3 (backslash
run lengths of the file are applied to new_string). The helpers above the marker line are copied from
copied_text.py. Result of 2026-12-17: near_miss_merge.out.

Read-only. Usage: python3 -I near_miss_merge.py <usage.db> <repo-root>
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


# ---- near-miss merge simulation (appended; the part above is copied_text.py's helpers) ----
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


def window_ratios(text, bad, best):
    """Ratio of bad against every window of the same line count in text; returns (best, second) or None."""
    k = bad.count("\n") + 1
    lines = text.split("\n")
    if len(lines) < k:
        return None
    rs = []
    for s in range(len(lines) - k + 1):
        w = "\n".join(lines[s:s + k])
        sm = difflib.SequenceMatcher(None, bad, w, autojunk=False)
        if sm.real_quick_ratio() < 0.8 or sm.quick_ratio() < 0.8:
            continue
        rs.append((sm.ratio(), s))
    rs.sort(reverse=True)
    if not rs:
        return None
    return rs[0][0], (rs[1][0] if len(rs) > 1 else 0.0)


rows_out = []
for sid, rs in by_sid.items():
    for i, (rid, at, _, tool, outcome, fam, p, ws, raw, err) in enumerate(rs):
        if not (tool == "edit_file" and fam == "edit_stale_match"):
            continue
        t = ts(at); f = absf(p, ws); nxt = None
        for (rid2, at2, _s, tool2, out2, fam2, p2, ws2, raw2, _e) in rs[i + 1:]:
            if ts(at2) - t > WINDOW:
                break
            if absf(p2, ws2) != f:
                continue
            if tool2 in ("edit_file", "edit_code") and out2 == "success":
                nxt = (tool2, raw2); break
        if nxt is None or nxt[0] != "edit_file":
            continue
        mode, fitems = edit_list(raw); _, ritems = edit_list(nxt[1])
        fo = [x["old_string"] for x in fitems if isinstance(x.get("old_string"), str)]
        ro = [x for x in ritems if isinstance(x.get("old_string"), str)]
        if mode is None or not fo or not ro:
            continue
        m = re.match(r"edits?\[(\d+)\]", err or ""); k = int(m.group(1)) if m else 0
        if k >= len(fitems) or not isinstance(fitems[k].get("old_string"), str):
            continue
        bad = fitems[k]["old_string"]; new = fitems[k].get("new_string")
        bestitem = max(ro, key=lambda x: difflib.SequenceMatcher(None, bad, x["old_string"]).ratio())
        best = bestitem["old_string"]
        if classify(bad, best) in ("identical", "whitespace only"):
            continue
        rel = relpath(f)
        if rel is None:
            continue
        ratio = difflib.SequenceMatcher(None, bad, best, autojunk=False).ratio()
        if ratio < 0.9 or not isinstance(new, str):
            continue
        merged, nsl = merge3(bad, new, best)
        same_lines = bad.count("\n") == best.count("\n")
        c = last_commit_before(rel, t); text = blob_at(c, rel) if c else None
        wr = window_ratios(text, bad, best) if text and best in text else None
        rnew = bestitem.get("new_string")
        h1 = merge_ours_wins(bad, new, best)
        h2 = propagate_line_prefix(h1, bad, best)
        h3 = propagate_line_prefix(merge_ours_wins(bad, escape_adapt(new, bad, best), best), bad, best)
        rows_out.append(dict(id=rid, mode=mode, ratio=round(ratio, 3), slips=nsl, lines_eq=same_lines,
                             merge="conflict" if merged is None else "clean",
                             agrees=(merged == rnew) if merged is not None else None,
                             win=wr, new_eq_retry_new=(new == rnew), h1=(h1 == rnew), h2=(h2 == rnew), h3=(h3 == rnew)))

print(f"rows with ratio >= 0.9 and a new_string: {len(rows_out)}")
for lo in (0.9, 0.95):
    sel = [r for r in rows_out if r["ratio"] >= lo]
    cl = [r for r in sel if r["merge"] == "clean"]
    cl_eq = [r for r in cl if r["lines_eq"]]
    ag = [r for r in cl_eq if r["agrees"]]
    print(f"\nratio >= {lo}: {len(sel)} rows; merge clean {len(cl)}, conflict {len(sel)-len(cl)}; clean with same line count {len(cl_eq)}; "
          f"merged text == the retry's new_string: {len(ag)} of {len(cl_eq)}")
    print("   by slips:", dict(Counter((r['slips'], r['merge']) for r in sel)))
    wc = [r for r in cl_eq if r["win"]]
    print(f"   clean+same lines with a window check (file text from git): {len(wc)}; "
          f"second-best window within 0.05 of the best: {sum(1 for r in wc if r['win'][0]-r['win'][1] < 0.05)}")
print("\nheuristics, rows with the same line count (agreement = text equals the retry's new_string):")
for lo in (0.9, 0.95):
    sel = [r for r in rows_out if r["ratio"] >= lo and r["lines_eq"]]
    print(f"ratio >= {lo}: {len(sel)} rows; strict merge applies {sum(1 for r in sel if r['merge']=='clean')} agrees {sum(1 for r in sel if r['agrees'])}; "
          f"H1 (change wins on overlap) applies {len(sel)} agrees {sum(1 for r in sel if r['h1'])}; H1+H2 (line prefix) agrees {sum(1 for r in sel if r['h2'])}; H1+H2+H3 (escape level) agrees {sum(1 for r in sel if r['h3'])}")
print("\nper row (id, mode, ratio, slips, same lines, merge, merged==retry new_string, (best, second) window):")
for r in sorted(rows_out, key=lambda r: -r["ratio"]):
    print("  ", r["id"], r["mode"], r["ratio"], r["slips"], r["lines_eq"], r["merge"], r["agrees"], "H1" if r["h1"] else "-", "H2" if r["h2"] else "-", "H3" if r["h3"] else "-",
          tuple(round(x, 2) for x in r["win"]) if r["win"] else None)
