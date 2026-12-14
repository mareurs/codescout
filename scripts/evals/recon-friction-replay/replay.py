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

import hashlib
import json
import math
import re
import subprocess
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


def self_named(query: str, truth: list[str]) -> bool:
    """True when the basename or the stem of a truth file occurs in the query."""
    q = query.lower()
    for t in truth:
        name = Path(t).name.lower()
        if name in q or Path(t).stem.lower() in q:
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
        base = {"key": lab["key"], "rank": None, "hit": False, "lexical_found": False,
                "win": False, "self_win": False, "dropped": False}
        if not any((Path(root) / t).exists() for t in lab["truth"]):
            rows.append({**base, "dropped": True})
            continue
        paths = search(lab["query"])
        rank = next((i for i, p in enumerate(paths, 1) if p in lab["truth"]), None)
        lexical = lexical_hits(root, lexical_tokens(lab["query"]))
        found = any(t in lexical for t in lab["truth"])
        hit = rank is not None and rank <= top
        win = hit and not found
        rows.append({**base, "rank": rank, "hit": hit, "lexical_found": found, "win": win,
                     "self_win": win and lab["self_named"]})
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
