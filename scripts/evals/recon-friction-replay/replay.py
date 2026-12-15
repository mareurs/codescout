#!/usr/bin/env python3
"""Replay the plan drifts of the recon box through `search_by_description` (stage 1).

Measures: for each `friction` of `docs/boxes/codescout/recon/` with a labelled query and truth files, whether
the first truth file is in the top N of the search, against a lexical (git grep) baseline.
Does not check: a different index state than today's, frictions without a cited code path, or the
quality of a hit beyond its path. Read-only: it starts `codescout start` and writes only its report.

Usage: replay.py candidates RECON_DIR
       replay.py run LABELS --root PATH [--top 5] [--json]
"""
from __future__ import annotations

import argparse
import glob
import hashlib
import json
import math
import os
import re
import subprocess
import sys
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

PATH_RE = re.compile(r"`((?:src|crates|tests|scripts|docs|bundled)/[\w./\-]+\.\w+)(?::\d+)?`")
SESSION_RE = re.compile(r"codescout:([0-9a-f\-]{36})")
KIND_RE = re.compile(r"^entry_kind:\s*(\w+)", re.M)


@dataclass
class Candidate:
    key: str
    session_id: str | None
    title: str
    body: str
    cited_paths: list[str]


def candidates(recon_dir: Path) -> list[Candidate]:
    """The frictions of `recon_dir` that cite at least one code path, in file-name order."""
    out = []
    for f in sorted(Path(recon_dir).glob("*.md")):
        text = f.read_text(encoding="utf-8")
        parts = text.split("---", 2)
        if len(parts) < 3:
            continue
        head, body = parts[1], parts[2]
        kind = KIND_RE.search(head)
        if not kind or kind.group(1) != "friction":
            continue
        paths = list(dict.fromkeys(PATH_RE.findall(body)))
        if not paths:
            continue
        session = SESSION_RE.search(head)
        title = re.search(r"^title:\s*(.*)$", head, re.M)
        out.append(Candidate(f.stem, session.group(1) if session else None,
                             title.group(1).strip("'\"") if title else "", body.strip(), paths))
    return out


def _whole_word(word: str, text: str) -> bool:
    return re.search(r"(?<![A-Za-z0-9_])" + re.escape(word) + r"(?![A-Za-z0-9_])", text) is not None


def self_named(query: str, truth: list[str]) -> bool:
    """True when the query holds, as a whole word, the basename of a truth file or its stem when the stem is
    compound (`ast_chunker`, `key-space`). A one-word stem (`index`, `write`) is a common word, not a name."""
    q = query.lower()
    for t in truth:
        path = Path(t)
        if _whole_word(path.name.lower(), q):
            return True
        stem = path.stem.lower()
        if ("_" in stem or "-" in stem) and _whole_word(stem, q):
            return True
    return False


def _outside(path: Path, repo_root: Path) -> None:
    p, r = Path(path).resolve(), Path(repo_root).resolve()
    if p == r or r in p.parents:
        raise ValueError(f"{path} is inside the repository {repo_root}; keep the labels outside until registered")


def load_labels(path: Path, repo_root: Path) -> list[dict]:
    """Read the labels; `self_named` is recomputed, never trusted from the file."""
    _outside(path, repo_root)
    rows = json.loads(Path(path).read_text(encoding="utf-8"))
    out = []
    for row in rows:
        if not row.get("query") or not row.get("truth"):
            raise ValueError(f"label {row.get('key')!r} needs a query and a non-empty truth list")
        out.append({"key": row["key"], "query": row["query"], "truth": list(row["truth"]),
                    "self_named": self_named(row["query"], row["truth"])})
    return out


def register(path: Path, repo_root: Path) -> str:
    """SHA-256 of the label file bytes; the file must lie outside the repository."""
    _outside(path, repo_root)
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def lexical_tokens(query: str) -> list[str]:
    """Backticked spans first, then words of 6 or more letters; lower-cased, deduplicated, in order."""
    spans = [s.strip().lower() for s in re.findall(r"`([^`]+)`", query)]
    plain = re.sub(r"`[^`]*`", " ", query)
    words = [w.lower() for w in re.findall(r"[A-Za-z_][A-Za-z0-9_]{5,}", plain)]
    return list(dict.fromkeys(t for t in spans + words if t))


def lexical_hits(root: Path, tokens: list[str]) -> set[str]:
    """Tracked files of `root` (relative paths) that contain any token, ignoring case."""
    hits: set[str] = set()
    for token in tokens:
        run = subprocess.run(["git", "-C", str(root), "grep", "-l", "-i", "-F", "-e", token],
                             capture_output=True, text=True)
        if run.returncode not in (0, 1):
            raise RuntimeError(f"git grep failed in {root}: {run.stderr.strip()[:200]}")
        hits.update(line for line in run.stdout.splitlines() if line)
    return hits


def wilson(k: int, n: int, z: float = 1.96) -> tuple[float, float]:
    """Wilson score interval of k successes in n trials; (0, 1) when n is 0."""
    if n == 0:
        return (0.0, 1.0)
    p = k / n
    denom = 1 + z * z / n
    centre = (p + z * z / (2 * n)) / denom
    half = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / denom
    return (centre - half, centre + half)


def score(labels: list[dict], root: Path, search: Callable[[str], list[str]], top: int = 5) -> list[dict]:
    """One row per label: rank of the first truth file, lexical result, win and self-win.

    A label none of whose truth files exists under `root` is dropped, not missed. A win is a hit within
    `top` whose truth file is not among the lexical hits; a self-win is a win of a self-named label."""
    rows = []
    for lab in labels:
        base = {"key": lab["key"], "rank": None, "file_rank": None, "paths": [], "hit": False,
                "lexical_found": False, "win": False, "self_win": False, "dropped": False}
        if not any((Path(root) / t).exists() for t in lab["truth"]):
            rows.append({**base, "dropped": True})
            continue
        paths = search(lab["query"])
        rank = next((i for i, p in enumerate(paths, 1) if p in lab["truth"]), None)
        distinct = list(dict.fromkeys(paths))  # `rank` counts chunks; `file_rank` counts files
        file_rank = next((i for i, p in enumerate(distinct, 1) if p in lab["truth"]), None)
        lexical = lexical_hits(root, lexical_tokens(lab["query"]))
        found = any(t in lexical for t in lab["truth"])
        hit = rank is not None and rank <= top
        win = hit and not found
        rows.append({**base, "rank": rank, "file_rank": file_rank, "paths": paths, "hit": hit,
                     "lexical_found": found, "win": win, "self_win": win and lab["self_named"]})
    return rows


def summarize(rows: list[dict]) -> dict:
    """Counts of the scored rows, and the Wilson interval of the hit rate; dropped rows are not in `n`."""
    scored = [r for r in rows if not r["dropped"]]
    hits = sum(r["hit"] for r in scored)
    wins = sum(r["win"] for r in scored)
    self_wins = sum(r["self_win"] for r in scored)
    return {"n": len(scored), "dropped": len(rows) - len(scored), "hit_at_top": hits, "wins": wins,
            "self_wins": self_wins, "wins_excl_self": wins - self_wins,
            "hit_interval": wilson(hits, len(scored))}


def classify_call(name: str, inp: dict) -> str:
    """Class of one tool call: semantic, grep, read, symbols or other (a shell call is read from its command)."""
    n = name.split("__")[-1].lower()
    if n in ("search_by_description", "semantic_search"):
        return "semantic"
    if n in ("grep", "glob", "find"):
        return "grep"
    if n in ("read", "read_file"):
        return "read"
    if n in ("symbols", "references", "symbol_at", "tree"):
        return "symbols"
    if n in ("bash", "run_command"):
        command = inp.get("command", "") if isinstance(inp, dict) else ""
        if re.search(r"\bcodescout\s+call\s+(search_by_description|semantic_search)\b", command):
            return "semantic"
        if re.search(r"\b(rg|grep)\b", command):
            return "grep"
        if re.search(r"\b(cat|head|tail)\b|sed -n", command):
            return "read"
    return "other"


def struggle(transcript: Path, cited_paths: list[str]) -> dict:
    """Navigation calls of a session between its first call that names a cited path and the call that files
    the friction (`--kind friction`); both ends are read from the transcript, never from the model's words."""
    counts: dict[str, int] = {}
    start = filed = False
    window = 0
    for line in Path(transcript).read_text(encoding="utf-8", errors="ignore").splitlines():
        try:
            content = (json.loads(line).get("message") or {}).get("content")
        except ValueError:
            continue
        if not isinstance(content, list):
            continue
        for item in content:
            if not (isinstance(item, dict) and item.get("type") == "tool_use"):
                continue
            inp = item.get("input", {})
            blob = json.dumps(inp)
            if "--kind friction" in blob or re.search(r'"kind":\s*"friction"', blob):
                filed = True
                return {"start_found": start, "filed": filed, "counts": counts, "window_calls": window}
            if not start and any(p in blob for p in cited_paths):
                start = True
            if start:
                cls = classify_call(item["name"], inp)
                counts[cls] = counts.get(cls, 0) + 1
                window += 1
    return {"start_found": start, "filed": filed, "counts": counts, "window_calls": window}


class Mcp:
    """A stdio MCP client of `codescout start` for one workspace root (copied from the run.py of the
    `measures/semantic-search` probe, which is an attachment and must not change)."""

    def __init__(self, binary: str, cwd: str | Path):
        self.p = subprocess.Popen([binary, "start"], cwd=cwd, stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        self.n = 0
        self.call_raw("initialize", {"protocolVersion": "2025-03-26", "capabilities": {},
                                      "clientInfo": {"name": "recon-friction-replay", "version": "1"}})
        self._send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def _send(self, message: dict) -> None:
        self.p.stdin.write(json.dumps(message) + "\n")
        self.p.stdin.flush()

    def call_raw(self, method: str, params: dict) -> dict:
        self.n += 1
        ident = self.n
        self._send({"jsonrpc": "2.0", "id": ident, "method": method, "params": params})
        while True:
            line = self.p.stdout.readline()
            if not line:
                raise RuntimeError("codescout closed the stream")
            try:
                message = json.loads(line)
            except ValueError:
                continue
            if message.get("id") == ident:
                if "error" in message:
                    raise RuntimeError(str(message["error"])[:300])
                return message["result"]

    def search(self, query: str, project_id: str | None, limit: int) -> list[str]:
        """File paths of `search_by_description`, best first; a buffer envelope is read through `read_file`."""
        args = {"query": query, "limit": limit, "include_docs": False}
        if project_id:
            args["project_id"] = project_id
        reply = self.call_raw("tools/call", {"name": "search_by_description", "arguments": args})
        body = json.loads(reply["content"][0]["text"])
        if "results" in body:
            return [x["file_path"] for x in body["results"]]
        if body.get("output_id"):
            buf = self.call_raw("tools/call", {"name": "read_file", "arguments": {
                "path": body["output_id"], "json_path": "$.results[*].file_path"}})
            text = buf["content"][0]["text"]  # "<N> lines\n\n[...]": the array follows a count line
            return json.loads(text[text.index("["):])
        raise RuntimeError("no results and no buffer in the answer: " + json.dumps(body)[:200])

    def close(self) -> None:
        self.p.terminate()
        try:
            self.p.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.p.kill()


def _git_top(path: Path) -> Path:
    run = subprocess.run(["git", "-C", str(path), "rev-parse", "--show-toplevel"], capture_output=True, text=True)
    return Path(run.stdout.strip() or path)


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("candidates")
    c.add_argument("recon_dir", type=Path)
    st = sub.add_parser("struggle")
    st.add_argument("recon_dir", type=Path)
    st.add_argument("--transcripts", default="~/.claude*/projects/*/{sid}.jsonl", help="glob with {sid}")
    st.add_argument("--labels", type=Path, default=None, help="keep only the keys of this label file")
    r = sub.add_parser("run")
    r.add_argument("labels", type=Path)
    r.add_argument("--root", type=Path, required=True, help="checkout to search, with its index")
    r.add_argument("--repo", type=Path, default=None, help="repository the labels must lie outside of")
    r.add_argument("--project-id", default=None)
    r.add_argument("--top", type=int, default=5)
    r.add_argument("--limit", type=int, default=10)
    r.add_argument("--json", action="store_true")
    a = ap.parse_args(argv)
    if a.cmd == "candidates":
        for cand in candidates(a.recon_dir):
            print(json.dumps({"key": cand.key, "session_id": cand.session_id, "title": cand.title,
                              "cited_paths": cand.cited_paths, "body": cand.body}))
        return 0
    if a.cmd == "struggle":
        keep = {x["key"] for x in json.loads(a.labels.read_text(encoding="utf-8"))} if a.labels else None
        rows, totals, missing = [], {}, 0
        for cand in candidates(a.recon_dir):
            if (keep is not None and cand.key not in keep) or not cand.session_id:
                continue
            found = glob.glob(os.path.expanduser(a.transcripts.replace("{sid}", cand.session_id)))
            if not found:
                missing += 1
                continue
            got = struggle(Path(found[0]), cand.cited_paths)
            rows.append({"key": cand.key, "session_id": cand.session_id, **got})
            for cls, n in got["counts"].items():
                totals[cls] = totals.get(cls, 0) + n
        print(json.dumps({"sessions": len(rows), "no_transcript": missing, "totals": totals, "rows": rows}, indent=1))
        return 0
    repo = a.repo or _git_top(Path(__file__).resolve().parent)
    try:
        _outside(a.labels, a.root)  # the labels must not lie in the searched checkout either
        labels = load_labels(a.labels, repo)
    except ValueError as e:
        print(f"NOT RUN: {e}", file=sys.stderr)
        return 2
    binary = os.environ.get("CODESCOUT_BIN", "codescout")
    head = subprocess.run(["git", "-C", str(a.root), "rev-parse", "--short", "HEAD"],
                          capture_output=True, text=True).stdout.strip() or "unknown"
    build = subprocess.run([binary, "version"], capture_output=True, text=True).stdout.strip()[:200]
    client = Mcp(binary, a.root)
    try:
        rows = score(labels, a.root, lambda q: client.search(q, a.project_id, a.limit), a.top)
    finally:
        client.close()
    summary = summarize(rows)
    if a.json:
        print(json.dumps({"head": head, "build": build, "top": a.top, "summary": summary, "rows": rows}, indent=2))
        return 0
    lo, hi = summary["hit_interval"]
    print(f"head {head}  top{a.top}  build {build}")
    print(f"hit@{a.top} {summary['hit_at_top']}/{summary['n']} [{lo:.2f}-{hi:.2f}]  dropped {summary['dropped']}  "
          f"wins {summary['wins']} (self {summary['self_wins']}, excl {summary['wins_excl_self']})")
    for row in rows:
        print(f"  {row['key']}: rank={row['rank']} lexical={row['lexical_found']} win={row['win']}"
              + (" DROPPED" if row["dropped"] else ""))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
