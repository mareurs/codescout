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

import re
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
