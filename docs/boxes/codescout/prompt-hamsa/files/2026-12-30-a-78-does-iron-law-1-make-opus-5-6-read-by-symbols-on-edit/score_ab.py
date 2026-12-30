#!/usr/bin/env python3
"""Score the law-1 A/B from the saved streams. Usage: score_ab.py <tag> [--calls] [--selftest]

A source read has the routes of scripts/probe_law1_field_use.py: shell (sed -n, cat, head, tail, awk over a source
file), whole (read_file with no range), range, symbols. Here each call counts once, whatever the number of segments.
`share` of a run = symbols / (shell + whole + range + symbols). Exit 1 when a run is not valid: the served prompt is
not the one of its arm, the server did not connect, no source read, or the run ended with an error.
"""
import collections, itertools, json, pathlib, random, re, statistics as st, sys

HERE = pathlib.Path(__file__).resolve().parent
SRC = r"\.(?:rs|py|ts|tsx|js|jsx|go|java|kt|c|cc|cpp|h|hpp|rb|sh)"
SEG = re.compile(r"^\s*(?:sudo\s+)?(sed\s+-n|cat|head|tail|awk)\b")
TOK = re.compile(r"(?:^|\s)[^\s'\"|;&<>]*" + SRC + r"(?=['\"\s]|$)")
SPLIT = re.compile(r"\|\||&&|[|;\n]")
RANGE = ("start_line", "end_line", "offset", "limit")
HEREDOC = re.compile(r"<<-?\s*(['\"]?)(\w+)\1([^\n]*)\n.*?(?:\n\s*\2\s*(?=\n|$)|\Z)", re.S)  # the body is data, not commands
WRITE = re.compile(r"^\s*(?:sudo\s+)?cat\s*(?:>|<<)|^\s*(?:sudo\s+)?cat\s[^|]*<<")  # `cat > file <<E` writes, it does not read
LAW = "1. NEVER full-read source"


def route(name, inp):
    n = name.split("__")[-1]
    if n in ("run_command", "Bash"):
        c = str(inp.get("command", ""))
        c = HEREDOC.sub(r"<<\2\3", c)
        return "shell" if any(SEG.match(s) and TOK.search(s) and not WRITE.match(s) for s in SPLIT.split(c)) else None
    if n in ("read_file", "Read"):
        p = str(inp.get("path") or inp.get("file_path") or "")
        return ("range" if any(k in inp for k in RANGE) else "whole") if re.search(SRC + "$", p) else None
    return "symbols" if n == "symbols" else None


def load(d):
    r = dict(cell=d.name, arm=d.name.split("-")[0], task=d.name.split("-")[1], calls=[], sizes={}, cost=0, err=None, sid=None, mcp=None, turns=0, answer="", models=set())
    for line in open(d / "stream.jsonl"):
        m = json.loads(line)
        if m.get("type") == "system" and m.get("subtype") == "init":
            r["sid"], r["mcp"] = m["session_id"], [s["status"] for s in m.get("mcp_servers", [])]
            r["plugins"], r["tools0"] = m.get("plugins"), m.get("tools")
        elif m.get("type") == "assistant":
            r["models"].add(m["message"].get("model"))
            for b in m["message"]["content"]:
                if b.get("type") == "tool_use":
                    r["calls"].append((b["id"], b["name"], b["input"]))
        elif m.get("type") == "user":
            for b in m["message"]["content"] if isinstance(m["message"]["content"], list) else []:
                if b.get("type") == "tool_result":
                    r["sizes"][b["tool_use_id"]] = len(b["content"] if isinstance(b["content"], str) else json.dumps(b["content"], ensure_ascii=False))
        elif m.get("type") == "result":
            r.update(cost=m.get("total_cost_usd", 0), turns=m.get("num_turns"), answer=m.get("result") or "", err=m.get("subtype") if m.get("is_error") else None)
    r["routes"] = [(route(n, i), n, i, r["sizes"].get(t, 0)) for t, n, i in r["calls"]]
    c = collections.Counter(k for k, *_ in r["routes"] if k)
    r["c"], r["n"] = c, sum(c.values())
    r["share"] = c["symbols"] / r["n"] if r["n"] else None
    r["bytes"] = sum(s for k, _, _, s in r["routes"] if k)
    r["patch"] = (d / "diff.patch").read_text() if (d / "diff.patch").exists() else ""
    # what the server really served: the transcript of the run holds the instructions of the MCP server
    r["law"] = None
    for f in pathlib.Path.home().glob(f".claude*/projects/*/{r['sid']}.jsonl"):
        for line in open(f):
            if "Iron Laws (never X" in line and '"attachment"' in line:
                r["law"] = LAW in line
    return r


def valid(r):
    e = []
    if r["law"] is not (r["arm"] == "law"): e.append(f"served law={r['law']}")
    if r["err"]: e.append(r["err"])
    if not r["n"]: e.append("no source read")
    if len(r["models"] - {"<synthetic>"}) != 1: e.append(f"models {r['models']}")
    return e


def perm(rs, key, draws=20000):
    by = collections.defaultdict(lambda: ([], []))
    for r in rs: by[r["task"]][r["arm"] != "law"].append(r[key])
    diff = lambda b: st.mean(st.mean(l) - st.mean(n) for l, n in b.values())
    obs, rnd, hit = diff(by), random.Random(1), 0
    for _ in range(draws):
        s = {}
        for t, (l, n) in by.items():
            z = l + n; rnd.shuffle(z); s[t] = (z[:len(l)], z[len(l):])
        hit += abs(diff(s)) >= abs(obs) - 1e-12
    bs = sorted(diff({t: ([rnd.choice(l) for _ in l], [rnd.choice(n) for _ in n]) for t, (l, n) in by.items()}) for _ in range(5000))
    return obs, (hit + 1) / (draws + 1), bs[125], bs[4874]


def selftest():
    T = [("mcp__codescout__run_command", {"command": "grep -n x src/a.rs; sed -n 1,9p src/a.rs"}, "shell"), ("mcp__codescout__run_command", {"command": "grep -n x src/a.rs"}, None),
         ("mcp__codescout__run_command", {"command": "cat Cargo.toml"}, None),
         ("mcp__codescout__run_command", {"command": "cat > /tmp/e.py <<'E'\np='src/a.rs'\nsed -n 1,2p src/a.rs\nE\npython3 /tmp/e.py"}, None),
         ("mcp__codescout__run_command", {"command": "cat > /tmp/e.py <<'E'\nx\nE\nsed -n 1,2p src/a.rs"}, "shell"), ("mcp__codescout__run_command", {"command": "cat src/a.rs"}, "shell"), ("mcp__codescout__read_file", {"path": "src/a.rs"}, "whole"), ("mcp__codescout__read_file", {"path": "src/a.rs", "end_line": 4}, "range"),
         ("mcp__codescout__read_file", {"path": "README.md"}, None), ("mcp__codescout__symbols", {"path": "src/a.rs"}, "symbols"), ("mcp__codescout__symbol_at", {"path": "src/a.rs"}, None), ("mcp__codescout__grep", {"pattern": "x"}, None)]
    for n, i, want in T: assert route(n, i) == want, (n, i, route(n, i))
    mk = lambda a, t, s: dict(arm=a, task=t, share=s)
    far = [mk("law", t, 1.0) for t in "ab" for _ in range(8)] + [mk("nolaw", t, 0.0) for t in "ab" for _ in range(8)]
    same = [mk(a, t, s) for a in ("law", "nolaw") for t in "ab" for s in (0, .25, .5, .75)]
    assert perm(far, "share")[1] < .001 and abs(perm(same, "share")[0]) < 1e-9 and perm(same, "share")[1] > .9
    print("selftest ok")


if __name__ == "__main__":
    if "--selftest" in sys.argv: selftest(); sys.exit()
    rs = [load(d) for d in sorted((HERE / "runs" / sys.argv[1]).iterdir()) if (d / "stream.jsonl").exists()]
    bad = 0
    for r in rs:
        e = valid(r); bad += bool(e)
        print(f"{r['cell']:12} share={'-' if r['share'] is None else round(r['share'],2)} {dict(r['c'])} bytes={r['bytes']} calls={len(r['calls'])} turns={r['turns']} ${r['cost']:.3f} patch={len(r['patch'])}", "INVALID " + "; ".join(e) if e else "")
        if "--calls" in sys.argv:
            for k, n, i, s in r["routes"]: print(f"      {k or '-':8}{n.split('__')[-1]:14}{s:7}  {json.dumps(i, ensure_ascii=False)[:230]}")
            print("      =>", r["answer"][:1200].replace("\n", "\n         "))
    ok = [r for r in rs if not valid(r)]
    print(f"\nruns {len(rs)}, invalid {bad}, cost {sum(r['cost'] for r in rs):.2f} USD")
    for r in ok: r["used"] = float(r["c"]["symbols"] > 0); r["sh"] = r["c"]["shell"] / r["n"]; r["wh"] = float(r["c"]["whole"] > 0); r["kb"] = r["bytes"] / 1000; r["nc"] = len(r["calls"])
    for t in sorted({r["task"] for r in ok}) + ["all"]:
        for a in ("law", "nolaw"):
            q = [r for r in ok if r["arm"] == a and t in (r["task"], "all")]
            if q:
                c = sum((r["c"] for r in q), collections.Counter()); n = sum(c.values())
                print(f"{t:4}{a:6} n={len(q):3} mean share {st.mean(r['share'] for r in q):.3f} used symbols {sum(r['used'] for r in q):.0f} pooled " + " ".join(f"{k} {100*c[k]/n:.1f}%" for k in ("symbols", "whole", "range", "shell")) + f" kB {st.mean(r['kb'] for r in q):.1f} calls {st.mean(r['nc'] for r in q):.1f} usd {st.mean(r['cost'] for r in q):.3f}")
    if len(ok) >= 4 and len({r["arm"] for r in ok}) == 2:
        for k in ("share", "used", "sh", "wh", "kb", "nc", "cost"):
            try: print(f"{k:6} law - nolaw = %+.3f  p=%.4f  95%% %+.3f..%+.3f" % perm(ok, k))
            except st.StatisticsError: pass
    sys.exit(bool(bad))
