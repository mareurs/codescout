#!/usr/bin/env python3
"""methods.py <tag> [--calls]: does an agent ask `symbols` for `Type/method` after a type call (A-80)? Needs reread.py beside it."""
import collections as C, pathlib, random, statistics as st, sys
from math import comb
import reread as R

KEYS = ("type_call", "method_call", "line_seen", "lines_after", "reads_after", "edits_ok", "calls", "turns", "bytes", "cost")


def score(cs):
    """Per run: a call for a type, a call for one of its methods, and the source lines asked for by range after the type call."""
    r, seen = C.Counter(), False
    for c in cs:
        name = str(c["arg"].get("name", "")) if c["name"] == "symbols" else ""
        r["calls"] += 1
        r["bytes"] += len(c["out"])
        r["method_call"] |= "/" in name
        r["line_seen"] |= "methods in this file:" in c["out"]
        if seen:
            for _, a, b, _ in R.spans(c):
                r["reads_after"] += 1
                r["lines_after"] += min(b - a + 1, 2200)
        if name[:1].isupper() and "/" not in name:
            r["type_call"] = 1
            seen = True
    r["turns"] = len({c["turn"] for c in cs})
    return r


def fisher(a, n, b, m):
    k, t = a + b, n + m
    p = lambda x: comb(k, x) * comb(t - k, n - x) / comb(t, n)
    return sum(p(x) for x in range(max(0, n - (t - k)), min(k, n) + 1) if p(x) <= p(a) * (1 + 1e-9))


def selftest():
    s = lambda name, out="": dict(name="symbols", arg={"name": name}, out=out, turn="1")
    rd = dict(name="read_file", arg={"path": "src/a.rs", "start_line": 10, "end_line": 19}, out="", turn="2")
    a = score([rd, s("Foo", "-> methods in this file: new 1-2"), rd, s("Foo/new")])
    assert (a["type_call"], a["method_call"], a["line_seen"], a["reads_after"], a["lines_after"]) == (1, 1, 1, 1, 10), a
    b = score([s("retry"), rd])
    assert (b["type_call"], b["method_call"], b["reads_after"]) == (0, 0, 0), b
    assert abs(fisher(5, 12, 0, 12) - 0.0373) < 1e-3 and fisher(4, 12, 0, 12) > 0.05
    print("selftest ok")


if __name__ == "__main__":
    if "--selftest" in sys.argv:
        sys.exit(selftest())
    rows = []
    for d in sorted(pathlib.Path(__file__).resolve().parent.joinpath("runs", sys.argv[1]).iterdir()):
        if (d / "stream.jsonl").exists():
            cs, cost, ok = R.calls(d / "stream.jsonl")
            arm, task, _ = d.name.split("-")
            rows.append(dict({k: 0 for k in KEYS}, **score(cs), arm=arm, task=task, cost=cost, ok=ok, run=d.name, patch=(d / "diff.patch").stat().st_size))
            if "--calls" in sys.argv:
                print(d.name, ok, {k: rows[-1][k] for k in KEYS[:5]}, "patch", rows[-1]["patch"])
    arms = sorted({r["arm"] for r in rows})
    for arm in arms:
        for t in sorted({r["task"] for r in rows}) + [None]:
            q = [r for r in rows if r["arm"] == arm and t in (None, r["task"])]
            print(f"{arm:8} {t or 'all':4} n={len(q):2} " + " ".join(f"{k}={st.mean(r[k] for r in q):.2f}" for k in KEYS if k != "edits_ok"))
    if arms == ["methods", "none"]:
        x, y = ([r["method_call"] for r in rows if r["arm"] == a] for a in arms)
        print(f"Type/method: methods {sum(x)}/{len(x)}, none {sum(y)}/{len(y)}, Fisher p={fisher(sum(x), len(x), sum(y), len(y)):.4f}")
        for k in ("lines_after", "bytes", "calls", "cost"):
            print("%-12s methods - none = %+.2f  p=%.4f" % ((k,) + R.perm([dict(r, arm="page" if r["arm"] == "methods" else "old") for r in rows], k)))
    print("not ok:", [r["run"] for r in rows if not r["ok"]], "total USD", round(sum(r["cost"] for r in rows), 2))
