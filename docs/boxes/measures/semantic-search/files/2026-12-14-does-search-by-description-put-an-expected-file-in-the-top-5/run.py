#!/usr/bin/env python3
"""Gold-question measure of `search_by_description` (recall@K and MRR per workspace).

Measures: for each question of a gold file, whether one of the expected files appears in the top
K results and at which rank. Does not check: the quality of the snippet, ranking beyond LIMIT,
questions outside the gold set, or any change of the gold set (a changed set is a new probe).
Reads only: it starts `codescout start` per workspace over stdio and calls the tool; it writes
nothing but its report.

Usage: run.py GOLD_JSON [--root NAME=PATH]... [--top 5] [--limit 10] [--json]
  Placeholders in `root`: {repo} is the git top level of the current directory, {mirela} is
  ~/work/mirela. `--root` overrides the root of one workspace by name.
Needs: a built index for each workspace/project; `codescout` on PATH (or CODESCOUT_BIN).
"""
import argparse, json, os, subprocess, sys


def git(root, *a):
    r = subprocess.run(["git", "-C", root, *a], capture_output=True, text=True)
    return r.stdout.strip() if r.returncode == 0 else "unknown"


class Mcp:
    def __init__(self, binary, cwd):
        self.p = subprocess.Popen([binary, "start"], cwd=cwd, stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        self.n = 0
        self.call_raw("initialize", {"protocolVersion": "2025-03-26", "capabilities": {},
                                      "clientInfo": {"name": "measure", "version": "1"}})
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def send(self, m):
        self.p.stdin.write(json.dumps(m) + "\n"); self.p.stdin.flush()

    def call_raw(self, method, params):
        self.n += 1
        i = self.n
        self.send({"jsonrpc": "2.0", "id": i, "method": method, "params": params})
        while True:
            line = self.p.stdout.readline()
            if not line:
                raise RuntimeError("codescout closed the stream")
            try:
                m = json.loads(line)
            except ValueError:
                continue
            if m.get("id") == i:
                if "error" in m:
                    raise RuntimeError(str(m["error"])[:300])
                return m["result"]

    def search(self, query, project_id, limit):
        args = {"query": query, "limit": limit, "include_docs": False}
        if project_id:
            args["project_id"] = project_id
        r = self.call_raw("tools/call", {"name": "search_by_description", "arguments": args})
        body = json.loads(r["content"][0]["text"])
        if "results" in body:
            return [x["file_path"] for x in body["results"]], body.get("hint")
        # A result over the inline budget comes back as a buffer envelope: read the paths from it.
        if body.get("output_id"):
            r2 = self.call_raw("tools/call", {"name": "read_file", "arguments": {
                "path": body["output_id"], "json_path": "$.results[*].file_path"}})
            text = r2["content"][0]["text"]  # "<N> lines\n\n[...]": the array follows a count line
            return json.loads(text[text.index("["):]), None
        raise RuntimeError("no results and no buffer in the answer: " + json.dumps(body)[:200])

    def close(self):
        self.p.terminate()


def rank_of(paths, expected):
    for i, p in enumerate(paths, 1):
        if any(p.startswith(e) if e.endswith("/") else p == e for e in expected):
            return i
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("gold")
    ap.add_argument("--root", action="append", default=[])
    ap.add_argument("--top", type=int, default=5)
    ap.add_argument("--limit", type=int, default=10)
    ap.add_argument("--json", action="store_true")
    a = ap.parse_args()
    binary = os.environ.get("CODESCOUT_BIN", "codescout")
    gold = json.load(open(a.gold, encoding="utf-8"))
    over = dict(r.split("=", 1) for r in a.root)
    repo = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True).stdout.strip()
    sub = {"{repo}": repo, "{mirela}": os.path.expanduser("~/work/mirela")}
    build = subprocess.run([binary, "version"], capture_output=True, text=True).stdout.strip()[:200]
    report = {"gold_version": gold["version"], "build": build, "top": a.top, "workspaces": []}
    for ws in gold["workspaces"]:
        root = over.get(ws["name"], ws["root"])
        for k, v in sub.items():
            root = root.replace(k, v)
        missing = [e for q in ws["questions"] for e in q["expected"]
                   if not os.path.exists(os.path.join(root, e))]
        if missing:
            sys.exit(f"NOT RUN: {ws['name']}: expected paths missing under {root}: {missing}; fix the checkout, not the gold set")
        m = Mcp(binary, root)
        rows = []
        for q in ws["questions"]:
            try:
                paths, hint = m.search(q["q"], ws.get("project_id"), a.limit)
                r = rank_of(paths, q["expected"])
            except RuntimeError as e:
                paths, hint, r = [], str(e), None
            rows.append({"q": q["q"], "rank": r, "top": paths[:a.top], "hint": hint})
        m.close()
        n = len(rows)
        hit = sum(1 for x in rows if x["rank"] and x["rank"] <= a.top)
        mrr = sum(1.0 / x["rank"] for x in rows if x["rank"]) / n
        report["workspaces"].append({"name": ws["name"], "root": root, "head": git(root, "rev-parse", "--short", "HEAD"),
                                      "n": n, "hits": hit, "recall": hit / n, "mrr": round(mrr, 3), "rows": rows})
    if a.json:
        print(json.dumps(report, indent=2)); return
    print(f"gold v{report['gold_version']}  top{a.top}  build: {build}")
    for w in report["workspaces"]:
        print(f"{w['name']}: recall@{a.top} = {w['hits']}/{w['n']}  MRR = {w['mrr']}  (head {w['head']})")
        for x in w["rows"]:
            if not (x["rank"] and x["rank"] <= a.top):
                print(f"  MISS rank={x['rank']}: {x['q']}" + (f"  [{x['hint']}]" if x['hint'] else ""))
    tot = sum(w["n"] for w in report["workspaces"]); h = sum(w["hits"] for w in report["workspaces"])
    print(f"all: {h}/{tot}")


if __name__ == "__main__":
    main()
