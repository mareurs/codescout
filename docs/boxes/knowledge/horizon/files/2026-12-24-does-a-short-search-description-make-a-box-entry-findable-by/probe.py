"""Probe: does a short search description make a box entry findable by other words?

Run from the root of the checkout: python3 <this file>
Needs `codescout` on PATH, a built index and the embedder at EMBED_URL (CodeRankEmbed).
Q: 15 random live entries (seed 20261224) and one paraphrase each, written before any result was seen.
descriptions.json (next to this file): one description per entry, in the order of Q, written by a
separate model that did not see the paraphrases.
"real" is the rank in the index. The other columns are simulated: the cosine of the query with the
text, embedded as its own chunk, against the scores of the real results and the other 14 texts.
Only these 15 entries have a description, so the simulated ranks are an upper bound.
"""
import glob, json, math, os, re, subprocess, urllib.request

EMBED_URL = os.environ.get("EMBED_URL", "http://127.0.0.1:48081/v1/embeddings")
HERE = os.path.dirname(os.path.abspath(__file__))
Q=[("2026-12-23-box-entries-across-branches","combining tracker records written on separate git lines of work, what remains to do"),
("2026-11-21-ask-session-fork-reports-its-own","asking a colleague agent a question returns a false claim that its helper was killed"),
("2026-12-23-a-fix-for-the-three-cli-box","duplicate repair of the same red checks because another agent never replied"),
("2026-12-14-reading-a-buffer-trim","did shortening the help about large stored outputs change how agents query them, check two weeks later"),
("2026-11-28-file-contract-part-2","required attachments per folder: postponed reviewer remarks after integration"),
("git-check-ignore-v-prints-a-row","verbose ignore lookup lists paths that are actually tracked because of an exclamation mark exception"),
("2026-12-14-cap-18-falsifier","does returning line numbers after a write stop agents from opening the file again, verify in a month"),
("2026-12-13-a-description-names-the-tool","docs of a function should point to the alternative when it is unable to do the job"),
("2026-12-08-codescout-boxes-are-the-one-record","single source of truth for choices and todos, the external database only holds runtime data"),
("2026-11-23-changing-an-anchored-file","updating a source that a decision depends on needs two commands and there is no append"),
("2026-12-13-a-long-job-wakes-the-agent","background work notifies on completion instead of being checked repeatedly"),
("2026-12-20-default-kind-re-measure","are entries still rejected when the category is omitted, look at the logs after a week"),
("2026-12-21-repo-memories-live-in","where project knowledge notes are stored and who picks their grouping"),
("2026-12-17-half-the-tasks-carried","sample code in the implementation outline contained mistakes that the workers copied"),
("when-two-measurements-of-one-thing","conflicting numbers from two instruments: execute again rather than rationalise")]

M = json.load(open(os.path.join(HERE, "descriptions.json")))
D = [M[str(i + 1)] for i in range(len(Q))]


def emb(text):
    body = json.dumps({"model": "CodeRankEmbed", "input": text}).encode()
    req = urllib.request.Request(EMBED_URL, body, {"Content-Type": "application/json"})
    return json.load(urllib.request.urlopen(req, timeout=30))["data"][0]["embedding"]


def cos(a, b):
    return sum(x * y for x, y in zip(a, b)) / math.sqrt(sum(x * x for x in a) * sum(y * y for y in b))


def search(query, scope):
    args = {"query": query, "limit": 30, **scope}
    out = subprocess.run(["codescout", "call", "search_by_description", json.dumps(args)],
                         capture_output=True, text=True, timeout=60).stdout
    best = {}
    for r in json.loads(out)["results"]:
        best[r["file_path"]] = max(best.get(r["file_path"], 0), r["score"])
    return best


titles = []
for key, _ in Q:
    path = next(p for p in glob.glob("docs/boxes/**/*.md", recursive=True) if key in p)
    titles.append(re.search(r"^title: (.*)", open(path).read(), re.M).group(1).strip("'"))
variants = {
    "title": [emb(t) for t in titles],
    "description": [emb(d) for d in D],
    "title+description": [emb(t + "\n\n" + d) for t, d in zip(titles, D)],
}
SCOPES = {"all": {}, "boxes": {"path": "docs/boxes"}}
top5 = {}
for i, (key, query) in enumerate(Q):
    qe = emb(query)
    for scope, args in SCOPES.items():
        for name, text in (("real, exact title", titles[i]), ("real, paraphrase", query)):
            best = search(text, args)
            order = sorted(best, key=best.get, reverse=True)
            top5[scope, name] = top5.get((scope, name), 0) + any(key in p for p in order[:5])
        others = [s for p, s in best.items() if key not in p]
        for name, vectors in variants.items():
            c = [cos(qe, v) for v in vectors]
            rivals = others + [x for j, x in enumerate(c) if j != i and name != "title"]
            top5[scope, name] = top5.get((scope, name), 0) + (sum(s > c[i] for s in rivals) < 5)
for (scope, name), n in sorted(top5.items()):
    print(f"{scope:6} {name:20} top 5: {n} of {len(Q)}")
