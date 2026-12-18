#!/usr/bin/env python3
"""Read-only leak-guard rejecting configured private tokens in staged or tracked files.

Private tokens are never hardcoded in this repository. They are loaded from:
  1. `<repo-root>/.codescout/private-tokens.txt` (gitignored),
  2. the main checkout's `.codescout/private-tokens.txt` when running in a linked worktree,
  3. the `CODESCOUT_PRIVATE_TOKENS` environment variable (comma- or newline-separated),
  4. any path passed via `--tokens-file`.

Lines starting with `#` and blank lines are ignored. When no tokens are configured,
the token scan exits 0 so external contributors are unaffected.

Modes:
  --staged (default): inspect staged paths and staged index blobs (`git show :<path>`).
                      Strictly read-only; never reads working-tree bytes.
  --all:              inspect all tracked paths (`git ls-files`) and their contents.
  --box-check:        also run `LIBRARIAN_WORKSPACE="" codescout box check --json` and
                      fail on any `cross_repo` or `root_problems` findings.
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

PRIVATE_TOKENS_REL = ".codescout/private-tokens.txt"
EMPTY_TREE = "4b825dc642cb6eb9a060e54bf8d69288fbee4904"


def _git(root: Path, *args: str, text: bool = True) -> subprocess.CompletedProcess:
    return subprocess.run(
        ["git", *args],
        cwd=root,
        capture_output=True,
        text=text,
        check=False,
    )


def _repo_root(start: Path | None = None) -> Path:
    cwd = start or Path.cwd()
    res = _git(cwd, "rev-parse", "--show-toplevel")
    if res.returncode != 0 or not res.stdout.strip():
        return cwd.resolve()
    return Path(res.stdout.strip()).resolve()


def _token_files(root: Path, extra_file: Path | None = None) -> list[Path]:
    paths: list[Path] = []
    if extra_file is not None:
        paths.append(extra_file)
    paths.append(root / PRIVATE_TOKENS_REL)
    res = _git(root, "rev-parse", "--git-common-dir")
    if res.returncode == 0 and res.stdout.strip():
        common = Path(res.stdout.strip())
        if not common.is_absolute():
            common = (root / common).resolve()
        else:
            common = common.resolve()
        if common.name == ".git":
            main_tok = common.parent / PRIVATE_TOKENS_REL
            if main_tok not in paths:
                paths.append(main_tok)
    return paths


def load_private_tokens(root: Path, extra_file: Path | None = None) -> list[str]:
    tokens: list[str] = []
    seen: set[str] = set()

    def add(raw: str) -> None:
        tok = raw.strip()
        if not tok or tok.startswith("#"):
            return
        key = tok.lower()
        if key not in seen:
            seen.add(key)
            tokens.append(tok)

    for path in _token_files(root, extra_file):
        if path.is_file():
            try:
                for line in path.read_text(encoding="utf-8").splitlines():
                    add(line)
            except OSError:
                continue

    env_raw = os.environ.get("CODESCOUT_PRIVATE_TOKENS", "")
    if env_raw:
        for chunk in re.split(r"[,;\n]+", env_raw):
            add(chunk)

    return tokens


def build_patterns(tokens: list[str]) -> tuple[re.Pattern[str], re.Pattern[str]]:
    ordered = sorted(tokens, key=len, reverse=True)
    joined = "|".join(re.escape(t) for t in ordered)
    content_re = re.compile(rf"(?<![A-Za-z0-9])(?:{joined})(?![A-Za-z0-9])", re.IGNORECASE)
    path_re = re.compile(rf"(?<![A-Za-z])(?:{joined})(?![A-Za-z])", re.IGNORECASE)
    return content_re, path_re


def _staged_paths(root: Path) -> list[str]:
    has_head = _git(root, "rev-parse", "--verify", "-q", "HEAD").returncode == 0
    against = "HEAD" if has_head else EMPTY_TREE
    res = _git(
        root,
        "diff",
        "--cached",
        "--name-only",
        "--diff-filter=ACMR",
        "-z",
        against,
    )
    if res.returncode != 0 or not res.stdout:
        return []
    return [p for p in res.stdout.split("\0") if p]


def _tracked_paths(root: Path) -> list[str]:
    res = _git(root, "ls-files", "-z")
    if res.returncode != 0 or not res.stdout:
        return []
    return [p for p in res.stdout.split("\0") if p]


def _read_staged_blob(root: Path, rel: str) -> bytes | None:
    res = _git(root, "show", f":{rel}", text=False)
    if res.returncode != 0:
        return None
    return res.stdout


def _read_tracked_bytes(root: Path, rel: str) -> bytes | None:
    p = root / rel
    if p.is_file():
        try:
            return p.read_bytes()
        except OSError:
            return None
    res = _git(root, "show", f"HEAD:{rel}", text=False)
    if res.returncode != 0:
        return None
    return res.stdout


def scan_paths(
    root: Path,
    paths: list[str],
    tokens: list[str],
    *,
    staged: bool,
) -> list[str]:
    if not tokens or not paths:
        return []
    content_re, path_re = build_patterns(tokens)
    violations: list[str] = []

    for rel in paths:
        m_path = path_re.search(rel)
        if m_path:
            violations.append(f"path {rel}: matches private token `{m_path.group(0)}`")

        raw = _read_staged_blob(root, rel) if staged else _read_tracked_bytes(root, rel)
        if raw is None or b"\x00" in raw:
            continue
        text = raw.decode("utf-8", errors="replace")
        for lineno, line in enumerate(text.splitlines(), 1):
            m_line = content_re.search(line)
            if m_line:
                violations.append(
                    f"content {rel}:{lineno}: matches private token `{m_line.group(0)}`"
                )
                # Report at most 5 hits per file to keep output concise.
                if sum(1 for v in violations if v.startswith(f"content {rel}:")) >= 5:
                    break

    return violations


BOX_README_CROSS_REPO_RE = re.compile(r"\[\[([a-z0-9_-]+)/([^\]]+)\]\]")


def _box_check_env() -> dict[str, str]:
    env = os.environ.copy()
    env["LIBRARIAN_WORKSPACE"] = ""
    for var in ("ANTIGRAVITY_SESSION_ID", "ANTIGRAVITY_CONVERSATION_ID", "ANTIGRAVITY_AGENT_ID"):
        env.pop(var, None)
    return env


def _check_box_readmes_for_foreign_citations(root: Path) -> list[str]:
    boxes_dir = root / "docs" / "boxes"
    if not boxes_dir.is_dir():
        return []
    local_boxes = {p.name for p in boxes_dir.iterdir() if p.is_dir()}
    issues: list[str] = []
    for box_dir in sorted(p for p in boxes_dir.iterdir() if p.is_dir()):
        readme = box_dir / "readme.md"
        if not readme.is_file():
            continue
        try:
            text = readme.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        for lineno, line in enumerate(text.splitlines(), 1):
            for m in BOX_README_CROSS_REPO_RE.finditer(line):
                prefix = m.group(1)
                if prefix not in local_boxes:
                    rel = readme.relative_to(root).as_posix()
                    issues.append(f"box-check readme cross_repo: {rel}:{lineno} cites {m.group(0)}")
    return issues


def run_box_check(root: Path, codescout_bin: str | None = None) -> list[str]:
    exe = codescout_bin or shutil.which("codescout")
    if not exe:
        return ["box-check: codescout binary not found on PATH"]
    env = _box_check_env()
    issues: list[str] = []

    res = subprocess.run(
        [exe, "box", "check", "--json"],
        cwd=root,
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    if not res.stdout.strip():
        if res.returncode != 0:
            return [f"box-check: codescout box check exited {res.returncode}: {res.stderr.strip()}"]
    else:
        try:
            data = json.loads(res.stdout)
        except json.JSONDecodeError as exc:
            return [f"box-check: invalid JSON from codescout box check: {exc}"]
        findings = data.get("findings") or {}
        for item in findings.get("cross_repo") or []:
            issues.append(f"box-check cross_repo (runtime/runtime): {item}")
        for item in data.get("root_problems") or []:
            issues.append(f"box-check root_problem: {item}")

    # `codescout box check` only inspects `runtime/runtime` and root box structure;
    # enumerate every live collection via `codescout box --json` and verify zero
    # `cross_repo` findings across all collections.
    list_res = subprocess.run(
        [exe, "box", "--json"],
        cwd=root,
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    if list_res.stdout.strip():
        try:
            list_data = json.loads(list_res.stdout)
        except json.JSONDecodeError as exc:
            issues.append(f"box-check: invalid JSON from codescout box --json: {exc}")
            list_data = {}
        for coll in list_data.get("collections") or []:
            addr = coll.get("address")
            if not addr or addr == "runtime/runtime":
                continue
            c_res = subprocess.run(
                [exe, "box", addr, "check", "--json"],
                cwd=root,
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            if not c_res.stdout.strip():
                if c_res.returncode != 0:
                    issues.append(
                        f"box-check ({addr}): exited {c_res.returncode}: {c_res.stderr.strip()}"
                    )
                continue
            try:
                c_data = json.loads(c_res.stdout)
            except json.JSONDecodeError as exc:
                issues.append(f"box-check ({addr}): invalid JSON: {exc}")
                continue
            c_findings = c_data.get("findings") or c_data
            for item in c_findings.get("cross_repo") or []:
                issues.append(f"box-check cross_repo ({addr}): {item}")

    issues.extend(_check_box_readmes_for_foreign_citations(root))
    return issues


def _emit_sequence_tail(root: Path) -> None:
    tail = root / "scripts" / "commit-sequence-tail.txt"
    try:
        text = tail.read_text(encoding="utf-8")
    except OSError:
        return
    if text:
        sys.stderr.write("\n" + text)
        if not text.endswith("\n"):
            sys.stderr.write("\n")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--staged", action="store_true", help="Scan staged index paths and blobs (default).")
    mode.add_argument("--all", action="store_true", help="Scan all tracked files (`git ls-files`).")
    parser.add_argument("--root", type=Path, default=None, help="Repository root (defaults to git toplevel).")
    parser.add_argument("--tokens-file", type=Path, default=None, help="Optional extra private-tokens file.")
    parser.add_argument("--box-check", action="store_true", help="Also run umbrella-free `codescout box check --json`.")
    parser.add_argument("--codescout-bin", default=None, help="Path to codescout binary for --box-check.")
    args = parser.parse_args(argv)

    root = _repo_root(args.root)
    staged = not args.all
    tokens = load_private_tokens(root, args.tokens_file)
    paths = _staged_paths(root) if staged else _tracked_paths(root)

    violations = scan_paths(root, paths, tokens, staged=staged)
    if args.box_check:
        violations.extend(run_box_check(root, args.codescout_bin))

    if violations:
        sys.stderr.write("REFUSING: private token or OSS boundary leak detected:\n")
        for v in violations[:40]:
            sys.stderr.write(f"  - {v}\n")
        if len(violations) > 40:
            sys.stderr.write(f"  ... and {len(violations) - 40} more\n")
        sys.stderr.write(
            "Generalize private sibling identifiers before committing to this public repository.\n"
        )
        if staged:
            _emit_sequence_tail(root)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
