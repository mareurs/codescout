#!/usr/bin/env python3
"""Triage the bare-token rewrites of the O2 cutover exports (read-only).

For each repo's export commit, find every `[[ledger:ID]]` that the export wrote in place of a
bare `ID`, then classify it:
  self      the citing file is the ledger itself
  named     the citing file (before the export) already names the ledger: its key, its file
            name, or an older [[ledger...]] citation
  suspect   neither
Writes bare_token_triage.json next to this script and prints counts per repo and class.
"""
import json, os, re, sqlite3, subprocess, sys, collections

EXPORTS = {
    "/home/marius/work/claude/researcher": "5b8d73a",
    "/home/marius/work/mirela/deployment": "397b2ae",
    "/home/marius/work/claude/whatsapp": "0d9d3a4",
    "/home/marius/work/personal/home/garaj": "c253544",
    "/home/marius/work/stefanini/invest-europe/lang-pal-engine": "8a0c4366",
    "/home/marius/work/claude/pi": "ef178980",
    "/home/marius/work/claude/claude-plugins": "174d8de0",
    "/home/marius/work/mirela/eduplanner-mobile": "795f156",
    "/home/marius/work/mirela/eduplanner-ui": "277729fe",
    "/home/marius/work/personal/6-origins/website": "cc55904",
    "/home/marius/work/mirela/backend-kotlin": "5c33f0cbe",
    "/home/marius/work/personal/home/ha": "3d47a76",
    "/home/marius/work/stefanini/southpole/MRV-poc": "d8d571a9",
    "/home/marius/work/claude/codescout": "235485c9c",
    "/home/marius/work/stefanini/invest-europe/ie-pal-engine": "2142f98",
}
CITE = re.compile(r"\[\[([^\]\[:|#]+):([A-Za-z][\w.]*-\d+[a-z]?)(?:\|[^\]]*)?\]\]")


def git(repo, *args):
    return subprocess.run(["git", "-C", repo, *args], capture_output=True, text=True).stdout


def ledger_paths(repo):
    db = os.path.join(repo, ".codescout/derived.db")
    con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    out = {}
    for key, rel in con.execute("select key, rel_path from document where key is not null"):
        out[key] = rel
    titles = {}
    for rel, tok, line in con.execute("select rel_path, token, heading_line from entry"):
        titles[(rel, tok)] = line
    return out, titles


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    rows = []
    for repo, sha in EXPORTS.items():
        keys, entries = ledger_paths(repo)
        diff = git(repo, "show", "-U0", "--format=", sha, "--", "*.md")
        cur = None
        minus, plus = [], []

        def flush():
            for i, p in enumerate(plus):
                m_line = minus[i] if i < len(minus) else ""
                for m in CITE.finditer(p[1]):
                    led, tok = m.group(1).strip(), m.group(2)
                    if m.group(0) in m_line:
                        continue
                    if tok not in m_line:
                        continue
                    rows.append({"repo": repo, "sha": sha, "file": cur, "line": p[0],
                                 "ledger": led, "token": tok, "before": m_line.strip()[:400],
                                 "after": p[1].strip()[:400]})
        for raw in diff.splitlines():
            if raw.startswith("+++ "):
                flush(); minus, plus = [], []
                cur = raw[6:] if raw.startswith("+++ b/") else None
            elif raw.startswith("@@"):
                flush(); minus, plus = [], []
                n = int(re.search(r"\+(\d+)", raw).group(1))
                pl = n
            elif raw.startswith("-") and not raw.startswith("---"):
                minus.append(raw[1:])
            elif raw.startswith("+") and cur:
                plus.append((pl, raw[1:])); pl += 1
        flush()
        # classify
        texts = {}
        for r in rows:
            if r["repo"] != repo:
                continue
            if r["file"] not in texts:
                texts[r["file"]] = git(repo, "show", f"{sha}^:{r['file']}")
            before_text = texts[r["file"]]
            lrel = keys.get(r["ledger"])
            r["ledger_path"] = lrel
            r["defined"] = bool(lrel and any(k[0] == lrel and k[1] == r["token"] for k in entries))
            base = os.path.splitext(os.path.basename(lrel))[0] if lrel else r["ledger"]
            if lrel and (r["file"] == lrel):
                r["cls"] = "self"
            elif ("[[" + r["ledger"] in before_text) or (lrel and lrel in before_text) \
                    or (base + ".md" in before_text):
                r["cls"] = "named"
            else:
                r["cls"] = "suspect"
    json.dump(rows, open(os.path.join(here, "bare_token_triage.json"), "w"), indent=1)
    c = collections.Counter((os.path.basename(r["repo"]), r["cls"]) for r in rows)
    per = collections.defaultdict(dict)
    for (repo, cls), n in c.items():
        per[repo][cls] = n
    tot = collections.Counter(r["cls"] for r in rows)
    for repo, d in sorted(per.items()):
        print(f"{repo:20} {d}")
    print("total", len(rows), dict(tot))
    print("undefined token in ledger:", sum(1 for r in rows if not r["defined"]))


if __name__ == "__main__":
    main()
