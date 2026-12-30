#!/usr/bin/env python3
"""reread.py <tag> [--calls]: reads of source that repeat lines already asked for, per run and arm (A-79)."""
import collections as C, json, pathlib, random, re, statistics as st, sys

SED = re.compile(r"sed\s+-n\s+(?:-e\s+)?('[^']*'|\"[^\"]*\"|[^\s;|&'\"]+)\s+([^\s|;&<>]+\.rs)\b")
WHOLE = re.compile(r"(?:^|[;&\n]\s*)cat\s+([^\s|;&<>]+\.rs)\b")
CUT = re.compile(r"--- \d+ lines omitted ---|bytes shown; all of it")


def calls(path):
    c, order = {}, []
    for line in open(path):
        m = json.loads(line)
        if m.get("type") == "assistant":
            for b in m["message"]["content"]:
                if b.get("type") == "tool_use":
                    c[b["id"]] = dict(name=b["name"].split("__")[-1], arg=b["input"], out="", turn=m["message"]["id"])
                    order.append(b["id"])
        elif m.get("type") == "user" and isinstance(m["message"]["content"], list):
            for b in m["message"]["content"]:
                if b.get("type") == "tool_result" and b["tool_use_id"] in c:
                    x = b["content"]
                    c[b["tool_use_id"]]["out"] = x if isinstance(x, str) else "".join(y.get("text", "") for y in x)
        elif m.get("type") == "result":
            cost, ok = m.get("total_cost_usd", 0.0), m.get("subtype") == "success"
    return [c[i] for i in order], cost, ok


def spans(c):
    """(file, first, last, by shell) of every range the call asks for."""
    base = lambda p: str(p).split("/")[-1]
    if c["name"] == "run_command":
        cmd = str(c["arg"].get("command", ""))
        out = [(base(f), int(a), int(b), True) for ex, f in SED.findall(cmd) for a, b in re.findall(r"(\d+),(\d+)p", ex)]
        return out + [(base(f), 1, 99999, True) for f in WHOLE.findall(cmd)]
    if c["name"] == "read_file" and str(c["arg"].get("path", "")).endswith(".rs"):
        a = int(c["arg"].get("start_line") or 1)
        return [(base(c["arg"]["path"]), a, int(c["arg"].get("end_line") or (a + 49 if c["arg"].get("start_line") else 99999)), False)]
    return []


def score(cs):
    seen, r = C.defaultdict(list), C.Counter()
    for c in cs:
        r["calls"] += 1
        r["bytes"] += len(c["out"])
        if c["name"] in ("edit_file", "edit_code"):
            seen.pop(str(c["arg"].get("path", "")).split("/")[-1], None)
        new = spans(c)
        if any(s[3] for s in new):
            r["shell"] += 1
            r["cut"] += bool(CUT.search(c["out"]))
            r["paged"] += '"stdout_shown"' in c["out"]
        r["next_call"] += c["name"] == "read_file" and str(c["arg"].get("path", "")).startswith("@cmd_")
        for f, a, b, _ in new:
            asked = max((min(b, y) - max(a, x) + 1 for x, y in seen[f]), default=0)
            r["reads"] += 1
            r["repeats"] += asked >= 0.6 * (b - a + 1)
        for f, a, b, _ in new:
            seen[f].append((a, b))
    r["turns"] = len({c["turn"] for c in cs})
    return r


def perm(rows, key, n=20000, seed=7):
    tasks = sorted({r["task"] for r in rows})
    def eff(lab):
        return st.mean(st.mean(r[key] for r, l in zip(rows, lab) if r["task"] == t and l == "page") - st.mean(r[key] for r, l in zip(rows, lab) if r["task"] == t and l == "old") for t in tasks)
    lab = [r["arm"] for r in rows]
    obs, rng, hit = eff(lab), random.Random(seed), 0
    for _ in range(n):
        new = lab[:]
        for t in tasks:
            i = [k for k, r in enumerate(rows) if r["task"] == t]
            v = [lab[k] for k in i]
            rng.shuffle(v)
            for k, x in zip(i, v):
                new[k] = x
        hit += abs(eff(new)) >= abs(obs) - 1e-12
    return obs, (hit + 1) / (n + 1)


def selftest():
    sh = lambda cmd, out="": dict(name="run_command", arg={"command": cmd}, out=out, turn="1")
    rd = lambda a, b: dict(name="read_file", arg={"path": "src/a.rs", "start_line": a, "end_line": b}, out="", turn="2")
    cut = "x\n--- 370 lines omitted ---\ny"
    assert score([sh("sed -n 1,400p src/a.rs", cut), rd(1, 200)])["repeats"] == 1
    assert score([sh("sed -n 1,400p src/a.rs", cut), rd(1, 200)])["cut"] == 1
    assert score([sh("sed -n 1,200p src/a.rs"), rd(201, 400)])["repeats"] == 0
    assert score([sh("sed -n 1,200p src/a.rs; sed -n 1,200p src/b.rs")])["repeats"] == 0
    edit = dict(name="edit_file", arg={"path": "src/a.rs"}, out="", turn="3")
    assert score([rd(1, 200), edit, rd(1, 200)])["repeats"] == 0
    assert score([sh("sed -n '1,90p;200,300p' src/a.rs")])["reads"] == 2
    print("selftest ok")


if __name__ == "__main__":
    if "--selftest" in sys.argv:
        sys.exit(selftest())
    rows = []
    for d in sorted(pathlib.Path(__file__).resolve().parent.joinpath("runs", sys.argv[1]).iterdir()):
        if not (d / "stream.jsonl").exists():
            continue
        cs, cost, ok = calls(d / "stream.jsonl")
        arm, task, _ = d.name.split("-")
        rows.append(dict(score(cs), arm=arm, task=task, cost=cost, ok=ok, run=d.name, patch=(d / "diff.patch").stat().st_size))
        if "--calls" in sys.argv:
            r = rows[-1]
            print(d.name, ok, {k: r.get(k, 0) for k in ("reads", "repeats", "shell", "cut", "paged", "next_call", "calls", "turns", "bytes", "patch")}, round(cost, 3))
    for r in rows:
        for k in ("reads", "repeats", "shell", "cut", "paged", "next_call"):
            r.setdefault(k, 0)
    keys = ("repeats", "reads", "shell", "cut", "paged", "next_call", "calls", "turns", "bytes", "cost")
    for arm in sorted({r["arm"] for r in rows}):
        for t in sorted({r["task"] for r in rows}) + [None]:
            q = [r for r in rows if r["arm"] == arm and t in (None, r["task"])]
            if q:
                print(f"{arm:5} {t or 'all':4} n={len(q):2} " + " ".join(f"{k}={st.mean(r[k] for r in q):.2f}" for k in keys))
    if {r["arm"] for r in rows} == {"old", "page"}:
        for k in keys:
            print(f"{k:10} page - old = %+.3f  p=%.4f" % perm(rows, k))
    print("not ok:", [r["run"] for r in rows if not r["ok"]], "total USD", round(sum(r["cost"] for r in rows), 2))
