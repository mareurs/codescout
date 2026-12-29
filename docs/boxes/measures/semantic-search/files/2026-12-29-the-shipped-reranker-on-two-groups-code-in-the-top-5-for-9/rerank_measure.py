"""Reranker off against on, one installed build, both gold sets. Reads only.

For each call it records whether the answer says that the reranker ran: a failed rerank falls
back to the plain order and must not count as an arm "on".
It needs the installed `codescout` with `server-stack` and a llama-server reranker on port 48083.
Usage: rerank_measure.py OUT.json [RUNS]
"""
import importlib.util, json, os, statistics, sys
F = os.path.dirname(os.path.dirname(os.path.abspath(__file__))) + "/"
R = os.path.abspath(F + "../../../../..")  # the main checkout: a linked worktree has no index of its own
G = F + "2026-12-14-does-search-by-description-put-an-expected-file-in-the-top-5/"
D = F + "2026-12-28-does-search-by-description-find-a-document-as-well-as-a-code/"
sys.dont_write_bytecode = True


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
    return m


cmp_, run = load("compare", D + "compare.py"), load("run", G + "run.py")
BIN = os.path.realpath(os.path.expanduser("~/.cargo/bin/codescout"))
golds = {"code": json.load(open(G + "gold.json")), "docs": json.load(open(D + "gold-docs.json"))}
sub = {"{repo}": R, "{mirela}": os.path.expanduser("~/work/mirela")}
OUT, RUNS = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 3


class Spy:
    """Keeps the text of each search answer, so that the outcome of the rerank can be read."""
    def __init__(self, m): self.m, self.last = m, ""
    def call_raw(self, method, params):
        r = self.m.call_raw(method, params)
        if params.get("name") == "search_by_description":
            self.last = r["content"][0]["text"]
        return r


def outcome(s):
    body = json.loads(s.last)
    note = body.get("score_note")
    if note is None and body.get("output_id"):
        r = s.m.call_raw("tools/call", {"name": "read_file", "arguments": {"path": body["output_id"], "json_path": "$.score_note"}})
        note = r["content"][0]["text"]
    note = note or ""
    if "reranker failed" in note: return "failed: " + note[note.index("failed"):][:220]
    if "Set CODESCOUT_RERANK=1" in note: return "off"
    return "applied"


rows = []
for i in range(RUNS):
    for arm in ("off", "on"):
        os.environ["CODESCOUT_RERANK"] = "1" if arm == "on" else "0"
        os.environ["CODESCOUT_RERANKER_URL"] = "http://127.0.0.1:48083"
        os.environ["CODESCOUT_RERANKER_PROTOCOL"] = "llama-server"
        for sname, gname, docs, limit in cmp_.SETTINGS:
            for ws in golds[gname]["workspaces"]:
                m = run.Mcp(BIN, sub.get(ws["root"], ws["root"])); s = Spy(m)
                try:
                    cmp_.ask(s, "warm up the connection", ws["project_id"], docs, limit)
                    for q in ws["questions"]:
                        hits, ms, *_ = cmp_.ask(s, q["q"], ws["project_id"], docs, limit)
                        files = [f for f, _ in hits]
                        rows.append(dict(arm=arm, run=i, setting=sname, ws=ws["name"], q=q["q"], ms=round(ms, 1), hits=hits,
                                         rank=run.rank_of(files, q["expected"]), outcome=outcome(s)))
                finally:
                    m.close()
json.dump(rows, open(OUT, "w"))
for sname, *_ in cmp_.SETTINGS:
    print("\n##", sname)
    for arm in ("off", "on"):
        r = [x for x in rows if x["setting"] == sname and x["arm"] == arm]
        at = lambda k: [sum(1 for x in r if x["run"] == i and x["rank"] and x["rank"] <= k) for i in range(RUNS)]
        ms = sorted(x["ms"] for x in r)
        oc = {}
        for x in r: oc[x["outcome"][:7]] = oc.get(x["outcome"][:7], 0) + 1
        qs = {x["q"] for x in r}
        same = sum(1 for q in qs if len({json.dumps(x["hits"]) for x in r if x["q"] == q}) == 1)
        print(f"{arm:3} @5 {at(5)} @10 {at(10)} same order {same}/{len(qs)} p50 {statistics.median(ms):.0f} p90 {ms[int(len(ms)*.9)]:.0f} max {ms[-1]:.0f} outcome {oc}")
    a = {x["q"]: x["rank"] for x in rows if x["setting"] == sname and x["arm"] == "off" and x["run"] == 0}
    b = {x["q"]: x["rank"] for x in rows if x["setting"] == sname and x["arm"] == "on" and x["run"] == 0}
    print("moved:", "; ".join(f"{q[:45]}: {a[q]} -> {b[q]}" for q in a if a[q] != b[q]))
fails = {x["outcome"] for x in rows if x["outcome"].startswith("failed")}
print("\nfailures:", *list(fails)[:4], sep="\n")
