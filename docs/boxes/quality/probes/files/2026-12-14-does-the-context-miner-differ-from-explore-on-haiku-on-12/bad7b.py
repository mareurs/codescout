import json, re, sys, os, subprocess
sys.path.insert(0, "/home/marius/work/claude/codescout/scripts/evals/context-miner")
import grade
S = "/home/marius/.cache/cc-tmp/claude-1000/s/598802453864/scratchpad/miner-run7/"
ROOT = "/home/marius/work/claude/codescout"


def squash(t):
    t = t.replace("\\\"", '"').replace("`", "").replace("*", "")
    t = re.sub(r"(?m)^\s*(?:///?!?|#+|--)\s?", "", t)
    return re.sub(r"\s+", " ", t).strip()


files = subprocess.run(["git", "-C", ROOT, "ls-files", "docs", "src", "scripts", "tests", ".codescout", "CLAUDE.md"],
                       capture_output=True, text=True).stdout.split("\n")
files = [f for f in files if f and f.rsplit(".", 1)[-1] in ("md", "rs", "sh", "py", "toml", "json", "mjs", "txt")]
cache = {}


def text(f):
    if f not in cache:
        try:
            cache[f] = squash(open(os.path.join(ROOT, f), errors="replace").read())
        except OSError:
            cache[f] = ""
    return cache[f]


res = {"found_cited": 0, "found_elsewhere": 0, "absent": 0}
cnt = {}
for lab in ("Run7a", "Run7b", "Run7c"):
    for r in json.load(open(S + "runs_%s_all.json" % lab)):
        g = grade.grade(r)
        bl = grade.evidence_bullets(r["brief"])
        for st, b in zip(g["grades"], bl):
            if st not in ("BAD", "BAD_LINE"):
                continue
            b = str(b)
            quotes = grade.QUOTE.findall(b)
            q = squash(quotes[-1]) if quotes else ""
            pieces = [p.strip() for p in grade.ELLIPSIS.split(q) if len(p.strip()) >= 8] or [q]
            hit = [f for f in files if all(pc in text(f) for pc in pieces)] if q else []
            v = "ELSEWHERE" if hit else "ABSENT"
            cnt[(r["arm"], v)] = cnt.get((r["arm"], v), 0) + 1
            print("[%s %s/%s] %s %s :: %s :: %s" % (lab[-1], r["item"], r["arm"], st, v, q[:100], (hit[0] if hit else "")[:80]))
for k in sorted(cnt):
    print(k, cnt[k])
