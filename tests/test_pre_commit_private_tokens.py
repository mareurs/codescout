"""Tests for scripts/pre-commit-private-tokens.py."""

from __future__ import annotations

import json
import os
from pathlib import Path
import stat
import subprocess
import sys

SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "pre-commit-private-tokens.py"


def _git(cwd: Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", *args],
        cwd=cwd,
        capture_output=True,
        text=True,
        check=True,
    )


def _init_repo(tmp_path: Path) -> Path:
    repo = tmp_path / "repo"
    repo.mkdir()
    _git(repo, "init", "-q")
    _git(repo, "config", "user.email", "test@example.com")
    _git(repo, "config", "user.name", "Test")
    _git(repo, "config", "commit.gpgsign", "false")
    (repo / "README.md").write_text("# Demo\n", encoding="utf-8")
    _git(repo, "add", "README.md")
    _git(repo, "commit", "-q", "-m", "init")
    return repo


def _run_guard(
    repo: Path,
    *args: str,
    env_extra: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    env = os.environ.copy()
    env.pop("CODESCOUT_PRIVATE_TOKENS", None)
    if env_extra:
        env.update(env_extra)
    return subprocess.run(
        [sys.executable, str(SCRIPT), *args],
        cwd=repo,
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )


def test_no_tokens_configured_exits_zero(tmp_path: Path) -> None:
    repo = _init_repo(tmp_path)
    (repo / "notes.md").write_text("anything goes when unconfigured\n", encoding="utf-8")
    _git(repo, "add", "notes.md")
    res = _run_guard(repo)
    assert res.returncode == 0, res.stderr


def test_refuses_staged_content_match_and_emits_tail(tmp_path: Path) -> None:
    repo = _init_repo(tmp_path)
    scripts_dir = repo / "scripts"
    scripts_dir.mkdir()
    (scripts_dir / "commit-sequence-tail.txt").write_text(
        "This is one rule in a sequence.\n", encoding="utf-8"
    )
    (repo / "doc.md").write_text("See SecretProj for details.\n", encoding="utf-8")
    _git(repo, "add", "doc.md")

    res = _run_guard(repo, env_extra={"CODESCOUT_PRIVATE_TOKENS": "secretproj,codenamex"})
    assert res.returncode == 1
    assert "content doc.md:1" in res.stderr
    assert "This is one rule in a sequence." in res.stderr


def test_a_refusal_names_the_token_it_matched_and_no_other(tmp_path: Path) -> None:
    repo = _init_repo(tmp_path)
    (repo / "doc.md").write_text("See SecretProj for details.\n", encoding="utf-8")
    bad = repo / "docs" / "2026-12-17-codenamex-notes.md"
    bad.parent.mkdir(parents=True)
    bad.write_text("completely clean body\n", encoding="utf-8")
    _git(repo, "add", "doc.md", str(bad.relative_to(repo)))

    res = _run_guard(
        repo, env_extra={"CODESCOUT_PRIVATE_TOKENS": "secretproj,codenamex,unrelatedtok"}
    )
    assert res.returncode == 1
    assert "content doc.md:1: matches private token `SecretProj`" in res.stderr, res.stderr
    assert "docs/2026-12-17-codenamex-notes.md: matches private token `codenamex`" in res.stderr, (
        res.stderr
    )
    assert "unrelatedtok" not in res.stderr, res.stderr


def test_refuses_staged_path_match_even_with_clean_content(tmp_path: Path) -> None:
    repo = _init_repo(tmp_path)
    bad = repo / "docs" / "2026-12-17-secretproj-notes.md"
    bad.parent.mkdir(parents=True)
    bad.write_text("completely clean body\n", encoding="utf-8")
    _git(repo, "add", str(bad.relative_to(repo)))

    res = _run_guard(repo, env_extra={"CODESCOUT_PRIVATE_TOKENS": "secretproj"})
    assert res.returncode == 1
    assert "path docs/2026-12-17-secretproj-notes.md" in res.stderr


def test_staged_mode_reads_index_not_working_tree(tmp_path: Path) -> None:
    repo = _init_repo(tmp_path)
    doc = repo / "doc.md"
    doc.write_text("clean staged bytes\n", encoding="utf-8")
    _git(repo, "add", "doc.md")
    # Dirty working tree after staging — index is still clean.
    doc.write_text("unstaged secretproj leak\n", encoding="utf-8")

    res = _run_guard(repo, env_extra={"CODESCOUT_PRIVATE_TOKENS": "secretproj"})
    assert res.returncode == 0, res.stderr


def test_linked_worktree_inherits_main_checkout_private_tokens(tmp_path: Path) -> None:
    repo = _init_repo(tmp_path)
    tok_file = repo / ".codescout" / "private-tokens.txt"
    tok_file.parent.mkdir(parents=True)
    tok_file.write_text("# comment\nsecretproj\n", encoding="utf-8")

    wt = tmp_path / "wt"
    _git(repo, "worktree", "add", "-q", "-b", "feat", str(wt), "HEAD")
    (wt / "leak.md").write_text("mentions secretproj here\n", encoding="utf-8")
    _git(wt, "add", "leak.md")

    res = _run_guard(wt)
    assert res.returncode == 1
    assert "content leak.md:1" in res.stderr


def test_all_mode_scans_tracked_paths_and_contents(tmp_path: Path) -> None:
    repo = _init_repo(tmp_path)
    bad = repo / "codenamex_spec.md"
    bad.write_text("clean text\n", encoding="utf-8")
    _git(repo, "add", "codenamex_spec.md")
    _git(repo, "commit", "-q", "-m", "add tracked leak")

    res = _run_guard(repo, "--all", env_extra={"CODESCOUT_PRIVATE_TOKENS": "codenamex"})
    assert res.returncode == 1
    assert "path codenamex_spec.md" in res.stderr


def test_binary_staged_file_is_skipped(tmp_path: Path) -> None:
    repo = _init_repo(tmp_path)
    (repo / "blob.bin").write_bytes(b"\x00\x01secretproj\x00\xff")
    _git(repo, "add", "blob.bin")

    res = _run_guard(repo, env_extra={"CODESCOUT_PRIVATE_TOKENS": "secretproj"})
    assert res.returncode == 0, res.stderr


def test_snake_case_identifier_semicolon_env_and_numeric_path_are_rejected(tmp_path: Path) -> None:
    repo = _init_repo(tmp_path)
    (repo / "code.rs").write_text("let secretproj_dir = 1;\n", encoding="utf-8")
    (repo / "codenamex2.md").write_text("clean body\n", encoding="utf-8")
    _git(repo, "add", "code.rs", "codenamex2.md")

    res = _run_guard(repo, env_extra={"CODESCOUT_PRIVATE_TOKENS": "secretproj;codenamex"})
    assert res.returncode == 1
    assert "content code.rs:1" in res.stderr
    assert "path codenamex2.md" in res.stderr


def test_box_check_passes_empty_and_fails_collection_and_readme_cross_repo(tmp_path: Path) -> None:
    repo = _init_repo(tmp_path)
    stub = tmp_path / "stub-codescout"
    stub.write_text(
        "#!/usr/bin/env python3\n"
        "import json, os, sys\n"
        "assert os.environ.get('LIBRARIAN_WORKSPACE') == '', 'must clear LIBRARIAN_WORKSPACE'\n"
        "mode = os.environ.get('STUB_MODE', 'clean')\n"
        "args = sys.argv[1:]\n"
        "if args == ['box', 'check', '--json']:\n"
        "    payload = {'findings': {'cross_repo': []}, 'root_problems': []}\n"
        "elif args == ['box', '--json']:\n"
        "    payload = {'collections': [{'address': 'runtime/runtime'}, {'address': 'knowledge/adr'}]}\n"
        "elif args == ['box', 'knowledge/adr', 'check', '--json']:\n"
        "    payload = {'cross_repo': [] if mode != 'coll_dirty' else ['[[priv/x]]']}\n"
        "else:\n"
        "    raise AssertionError(f'unexpected args: {args}')\n"
        "print(json.dumps(payload))\n",
        encoding="utf-8",
    )
    stub.chmod(stub.stat().st_mode | stat.S_IXUSR)

    ok = _run_guard(
        repo,
        "--all",
        "--box-check",
        "--codescout-bin",
        str(stub),
        env_extra={"STUB_MODE": "clean"},
    )
    assert ok.returncode == 0, ok.stderr

    coll_bad = _run_guard(
        repo,
        "--all",
        "--box-check",
        "--codescout-bin",
        str(stub),
        env_extra={"STUB_MODE": "coll_dirty"},
    )
    assert coll_bad.returncode == 1
    assert "box-check cross_repo (knowledge/adr)" in coll_bad.stderr

    readme = repo / "docs" / "boxes" / "system" / "readme.md"
    readme.parent.mkdir(parents=True)
    readme.write_text("Modelled on [[priv/some-entry]].\n", encoding="utf-8")
    readme_bad = _run_guard(
        repo,
        "--all",
        "--box-check",
        "--codescout-bin",
        str(stub),
        env_extra={"STUB_MODE": "clean"},
    )
    assert readme_bad.returncode == 1
    assert "box-check readme cross_repo: docs/boxes/system/readme.md:1" in readme_bad.stderr
