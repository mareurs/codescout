"""Tests for `scripts/repoint_files.py`: repoint the citations of moved files in tracked plain files.

The helper runs `git`, so each test builds a real repository in `tmp_path`. It shares its rewrite
rules with the verb `.codescout/box/scripts/repoint.py` (one pass, no chaining, whole names only), so
this file pins what is its own: the file set, the uncommitted-changes guard, the relative links and
the exclusions.
"""
import importlib.util
import json
import subprocess
from pathlib import Path

import pytest

HELPER = Path(__file__).resolve().parents[1] / "scripts" / "repoint_files.py"
OLD = "docs/issues/2026-11-19-a-bug.md"
NEW = "docs/trackers/ledgers/bugs/2026-11-22-a-bug.md"
MOVES = {OLD: NEW}


def load():
    spec = importlib.util.spec_from_file_location("repoint_files_under_test", HELPER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def git(repo, *args):
    subprocess.run(["git", *args], cwd=repo, check=True, capture_output=True)


@pytest.fixture
def repo(tmp_path):
    git(tmp_path, "init", "-q")
    git(tmp_path, "config", "user.email", "t@example.com")
    git(tmp_path, "config", "user.name", "t")
    return tmp_path


def put(repo, rel, text, commit=True):
    path = repo / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    if commit:
        git(repo, "add", rel)
        git(repo, "commit", "-q", "-m", f"add {rel}")
    return path


def plan(repo, apply=False, **kw):
    return load().repoint(repo, MOVES, kw.pop("ids", {}), apply=apply, **kw)


def test_a_dry_run_reports_and_writes_nothing(repo):
    path = put(repo, "src/a.rs", f"// {OLD}\n")
    result = plan(repo)
    assert [(c.path, c.count) for c in result.changed] == [("src/a.rs", 1)]
    assert path.read_text() == f"// {OLD}\n"


def test_apply_rewrites_the_path_the_key_and_the_id(repo):
    path = put(repo, "src/a.rs", f"// {OLD}, [[2026-11-19-a-bug]], 273ad508f18451e8\n")
    plan(repo, apply=True, ids={"273ad508f18451e8": "c0db1c2d72f7e3ad"})
    assert path.read_text() == f"// {NEW}, [[2026-11-22-a-bug]], c0db1c2d72f7e3ad\n"


def test_a_relative_link_is_computed_from_the_place_of_the_file(repo):
    path = put(repo, "docs/a/x.md", "[bug](../issues/2026-11-19-a-bug.md)\n")
    plan(repo, apply=True)
    assert path.read_text() == "[bug](../trackers/ledgers/bugs/2026-11-22-a-bug.md)\n"


def test_a_file_with_uncommitted_changes_is_skipped_and_reported(repo):
    path = put(repo, "src/a.rs", f"// {OLD}\n")
    path.write_text(f"// {OLD}\n// a peer's edit\n")
    result = plan(repo, apply=True)
    assert result.changed == [] and result.skipped == ["src/a.rs"]
    assert "a peer's edit" in path.read_text() and OLD in path.read_text()


def test_an_untracked_file_is_not_touched(repo):
    put(repo, "src/tracked.rs", "// nothing\n")
    path = put(repo, "src/new.rs", f"// {OLD}\n", commit=False)
    result = plan(repo, apply=True)
    assert result.changed == [] and path.read_text() == f"// {OLD}\n"


def test_the_audit_log_is_never_edited(repo):
    path = put(repo, ".codescout/audit/log.jsonl", f'{{"path": "{OLD}"}}\n')
    result = plan(repo, apply=True)
    assert result.changed == [] and OLD in path.read_text()


def test_an_exclude_glob_keeps_a_file_out(repo):
    keep = put(repo, "tests/test_x.py", f"# {OLD}\n")
    change = put(repo, "src/a.rs", f"// {OLD}\n")
    result = plan(repo, apply=True, exclude=["tests/*"])
    assert [c.path for c in result.changed] == ["src/a.rs"]
    assert OLD in keep.read_text() and NEW in change.read_text()


def test_a_file_that_is_not_text_is_left_alone(repo):
    path = repo / "data.bin"
    path.write_bytes(b"\xff\xfe" + OLD.encode())
    git(repo, "add", "data.bin")
    git(repo, "commit", "-q", "-m", "bin")
    result = plan(repo, apply=True)
    assert result.changed == [] and path.read_bytes().endswith(OLD.encode())


def test_a_second_run_finds_nothing_to_do(repo):
    put(repo, "src/a.rs", f"// {OLD}\n")
    plan(repo, apply=True)
    git(repo, "add", "-A")
    git(repo, "commit", "-q", "-m", "repointed")
    assert plan(repo).changed == []


def test_a_key_in_a_form_the_rewrite_leaves_is_reported(repo):
    put(repo, "src/a.rs", "// see ../other/2026-11-19-a-bug.md\n")
    result = plan(repo, apply=True)
    assert result.changed == [] and result.left == ["src/a.rs"]


def test_the_command_line_reads_a_json_file_and_prints_a_summary(repo, capsys):
    put(repo, "src/a.rs", f"// {OLD}\n")
    spec = repo / "moves.json"
    spec.write_text(json.dumps({"moves": MOVES, "ids": {}}))
    code = load().main([str(spec), "--root", str(repo)])
    out = capsys.readouterr().out
    assert code == 0 and "would rewrite" in out and "src/a.rs" in out and "dry run" in out
    code = load().main([str(spec), "--root", str(repo), "--apply"])
    assert code == 0 and NEW in (repo / "src/a.rs").read_text()


@pytest.mark.parametrize("payload", ["not json", "[]", '{"moves": {}}', '{"moves": {"a": 1}}'])
def test_input_that_is_not_the_contract_is_refused(repo, capsys, payload):
    spec = repo / "moves.json"
    spec.write_text(payload)
    assert load().main([str(spec), "--root", str(repo)]) == 2
    assert capsys.readouterr().out.startswith("NOT DONE — ")
