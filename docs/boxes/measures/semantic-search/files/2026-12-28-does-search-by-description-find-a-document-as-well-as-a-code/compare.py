#!/usr/bin/env python3
"""Compare builds of `search_by_description` on the code gold set and the document gold set.

Measures, per build and setting, over RUNS runs: how many questions have an expected file in the
top 5 and in the top 10, whether identical calls return an identical order, latency, and the size
of the answer. Does not check: snippet quality, ranks beyond 10, a question outside the two sets.
Reads only. Usage: compare.py CODE_GOLD DOCS_GOLD --bin NAME=PATH [--bin ...] [--repo DIR]
[--runs 3] [--out FILE]. --repo is a codescout checkout with a built index.
"""
import argparse, importlib.util, json, os, re, statistics, sys, time

SETTINGS = [  # name, gold set, include_docs, limit
    ("code set, documents on", "code", True, 10),
    ("code set, documents off", "code", False, 10),
    ("document set, documents on", "docs", True, 10),
    ("document set, documents on, limit 5", "docs", True, 5),
]
HERE = os.path.dirname(os.path.abspath(__file__))


def load_runner(code_gold):
    sys.dont_write_bytecode = True
    spec = importlib.util.spec_from_file_location("run", os.path.join(os.path.dirname(code_gold), "run.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def ask(m, q, pid, docs, limit):
    args = {"query": q, "limit": limit, "include_docs": docs}
    if pid:
        args["project_id"] = pid
    t = time.monotonic()
    r = m.call_raw("tools/call", {"name": "search_by_description", "arguments": args})
    ms = (time.monotonic() - t) * 1000
    text = r["content"][0]["text"]
    body = json.loads(text)
    size = len(text.encode())
    if "No chunks are indexed" in text:
        # A build without `--features server-stack` reads the sqlite store, not the Qdrant index.
        sys.exit(f"NOT A MEASURE: {pid or 'the project'} has no index in the store of this build: {text[:300]}")
    if "results" in body:
        return [(x["file_path"], x["start_line"]) for x in body["results"]], ms, size, size
    if not body.get("output_id"):
        raise RuntimeError("no results and no buffer: " + text[:200])

    def column(key):
        r2 = m.call_raw("tools/call", {"name": "read_file", "arguments": {
            "path": body["output_id"], "json_path": f"$.results[*].{key}"}})
        t2 = r2["content"][0]["text"]
        return json.loads(t2[t2.index("["):])
    return list(zip(column("file_path"), column("start_line"))), ms, size, body.get("buffered_bytes")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("code_gold"); ap.add_argument("docs_gold")
    ap.add_argument("--bin", action="append", required=True)
    ap.add_argument("--repo", required=True)
    ap.add_argument("--runs", type=int, default=3)
    ap.add_argument("--out")
    a = ap.parse_args()
    run = load_runner(os.path.abspath(a.code_gold))
    golds = {"code": json.load(open(a.code_gold)), "docs": json.load(open(a.docs_gold))}
    sub = {"{repo}": a.repo, "{mirela}": os.path.expanduser("~/work/mirela")}
    for g in golds.values():
        for ws in g["workspaces"]:
            root = sub.get(ws["root"], ws["root"])
            for q in ws["questions"]:
                for e in q["expected"]:
                    if not os.path.exists(os.path.join(root, e)):
                        sys.exit(f"NOT RUN: {e} is missing under {root}: fix the checkout, not the gold set")
    rows = []
    bins = [b.split("=", 1) for b in a.bin]
    for i in range(a.runs):
        for name, path in bins:  # builds alternate inside a run, so a slow minute hits both
            for sname, gname, docs, limit in SETTINGS:
                for ws in golds[gname]["workspaces"]:
                    m = run.Mcp(path, sub.get(ws["root"], ws["root"]))
                    try:
                        ask(m, "warm up the connection", ws["project_id"], docs, limit)
                        for q in ws["questions"]:
                            hits, ms, sent, full = ask(m, q["q"], ws["project_id"], docs, limit)
                            files = [f for f, _ in hits]
                            rows.append({"build": name, "run": i, "setting": sname, "ws": ws["name"], "q": q["q"],
                                         "rank": run.rank_of(files, q["expected"]), "hits": hits,
                                         "doc_rank": run.rank_of([f for f in files if re.search(r"\.mdx?$", f)], q["expected"]),
                                         "ms": round(ms, 1), "sent": sent, "full": full})
                    finally:
                        m.close()
    if a.out:
        json.dump(rows, open(a.out, "w"))
    for sname, *_ in SETTINGS:
        print(f"\n## {sname}")
        print("| build | recall@5 per run | recall@10 per run | same order in all runs | documents in top 5 / 10 | ms p50 / max | bytes sent p50 | full answer bytes p50 |")
        print("|---|---|---|---|---|---|---|---|")
        for name, _ in bins:
            rs = [r for r in rows if r["build"] == name and r["setting"] == sname]
            n = len({(r["ws"], r["q"]) for r in rs})
            at = lambda k: ", ".join(str(sum(1 for r in rs if r["run"] == i and r["rank"] and r["rank"] <= k)) for i in range(a.runs))
            orders = {}
            for r in rs:
                orders.setdefault((r["ws"], r["q"]), set()).add(json.dumps(r["hits"]))
            same = sum(1 for v in orders.values() if len(v) == 1)
            md = lambda k: sum(1 for r in rs if r["run"] == 0 for f, _ in r["hits"][:k] if re.search(r"\.mdx?$", f))
            med = lambda key: round(statistics.median(r[key] for r in rs if r[key] is not None))
            print(f"| {name} | {at(5)} of {n} | {at(10)} of {n} | {same} of {n} | {md(5)} / {md(10)} | {med('ms')} / {round(max(r['ms'] for r in rs))} | {med('sent')} | {med('full')} |")
        for name, _ in bins:
            miss = [r for r in rows if r["build"] == name and r["setting"] == sname and r["run"] == 0 and not (r["rank"] and r["rank"] <= 5)]
            print(f"{name}, run 1, not in the top 5: " + "; ".join(f"{r['q'][:50]} (rank {r['rank']})" for r in miss))


if __name__ == "__main__":
    main()
