"""Tests for `check.py` of the `miner-box` template: what it reports for `lesson` entries, and that it writes nothing.

A fake `codescout` module goes into `sys.modules` before the verb loads. It has no write method, so a verb
that files, closes or edits anything fails with an `AttributeError`. The entry files are real files in `tmp_path`.
"""
import importlib.util
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parent.parent / "check.py"
BOX = "codescout/miner"


class FakeCodescout(types.ModuleType):
    class CodescoutError(Exception):
        pass

    def __init__(self, answer=None, error=None):
        super().__init__("codescout")
        self.answer = answer
        self.error = error
        self.calls = []

        class Box:
            def key(self):
                return BOX

        self.box = Box()

    def run(self, *argv):
        self.calls.append(argv)
        if self.error:
            raise self.error
        return self.answer


def load(fake):
    sys.modules["codescout"] = fake
    spec = importlib.util.spec_from_file_location("miner_check", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def project_with(tmp_path, monkeypatch, files):
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    entries = []
    for key, (kind, status, body) in files.items():
        rel = f"docs/boxes/codescout/miner/{key}.md"
        (tmp_path / rel).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / rel).write_text(body, encoding="utf-8")
        entries.append({"key": key, "kind": kind, "status": status, "title": key, "path": rel})
    return {"entries": entries}


GOOD = "**Rule:** do x\n\n**Applies when:** y\n\n**Because:** [[f1]]\n"


def test_a_complete_lesson_is_clean(tmp_path, monkeypatch, capsys):
    answer = project_with(tmp_path, monkeypatch, {"l": ("lesson", "open", GOOD)})
    assert load(FakeCodescout(answer)).main([]) == 0
    assert capsys.readouterr().out.strip() == ""


@pytest.mark.parametrize(
    "body, finding",
    [
        ("**Applies when:** y\n\n**Because:** [[f1]]\n", "no `**Rule:**` line"),
        ("**Rule:** \n\n**Applies when:** y\n\n**Because:** [[f1]]\n", "no `**Rule:**` line"),
        ("**Rule:** x\n\n**Because:** [[f1]]\n", "no `**Applies when:**` line"),
        ("**Rule:** x\n\n**Applies when:** y\n", "cites no [[key]]"),
        ("**Rule:** x\n\n**Applies when:** y\n\n**Because:** it went wrong\n", "cites no [[key]]"),
    ],
)
def test_each_missing_part_is_a_finding(body, finding, tmp_path, monkeypatch, capsys):
    answer = project_with(tmp_path, monkeypatch, {"l": ("lesson", "open", body)})
    assert load(FakeCodescout(answer)).main([]) == 1
    out = capsys.readouterr().out
    assert out.startswith("l: ")
    assert finding in out


def test_a_friction_is_not_read(tmp_path, monkeypatch):
    answer = project_with(tmp_path, monkeypatch, {"f": ("friction", "open", "no fields")})
    assert load(FakeCodescout(answer)).main([]) == 0


def test_an_argument_is_a_refusal(capsys):
    assert load(FakeCodescout({"entries": []})).main(["x"]) == 2
    assert capsys.readouterr().out.startswith("NOT DONE — ")


def test_an_answer_without_entries_is_a_refusal(capsys):
    assert load(FakeCodescout({"shown": False})).main([]) == 2
    assert "no `entries` list" in capsys.readouterr().out


def test_an_unreadable_file_is_a_refusal(tmp_path, monkeypatch, capsys):
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    answer = {"entries": [{"key": "r", "kind": "lesson", "status": "open", "path": "docs/missing.md"}]}
    assert load(FakeCodescout(answer)).main([]) == 2
    assert "cannot read" in capsys.readouterr().out
