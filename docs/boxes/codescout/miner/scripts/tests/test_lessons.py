"""Tests for `lessons.py` of the `miner-box` template: what it prints for the open lessons, and that it writes nothing.

A fake `codescout` module goes into `sys.modules` before the verb loads. It has no write method, so a verb
that files, closes or edits anything fails with an `AttributeError`. The entry files are real files in `tmp_path`.
"""
import importlib.util
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parent.parent / "lessons.py"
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
    spec = importlib.util.spec_from_file_location("miner_lessons", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def project_with(tmp_path, monkeypatch, files):
    """Write `files` ({key: (kind, status, body)}) under tmp_path; return the list answer for them."""
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    entries = []
    for key, (kind, status, body) in files.items():
        rel = f"docs/boxes/codescout/miner/{key}.md"
        (tmp_path / rel).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / rel).write_text(body, encoding="utf-8")
        entries.append({"key": key, "kind": kind, "status": status, "title": f"title of {key}", "path": rel})
    return {"entries": entries}


LESSON = "**Rule:** Read the schema before you edit it.\n\n**Applies when:** a migration touches a table\n\n**Because:** [[f1]]\n"


def test_prints_one_line_per_open_lesson(tmp_path, monkeypatch, capsys):
    answer = project_with(tmp_path, monkeypatch, {"b-lesson": ("lesson", "open", LESSON)})
    assert load(FakeCodescout(answer)).main([]) == 0
    assert capsys.readouterr().out.strip() == "- a migration touches a table: Read the schema before you edit it. [[b-lesson]]"


def test_lessons_come_out_in_key_order(tmp_path, monkeypatch, capsys):
    answer = project_with(tmp_path, monkeypatch, {"b": ("lesson", "open", LESSON), "a": ("lesson", "open", LESSON)})
    load(FakeCodescout(answer)).main([])
    lines = capsys.readouterr().out.strip().splitlines()
    assert [l.rsplit("[[", 1)[1] for l in lines] == ["a]]", "b]]"]


def test_only_open_lessons_are_printed(tmp_path, monkeypatch, capsys):
    answer = project_with(
        tmp_path,
        monkeypatch,
        {
            "open-one": ("lesson", "open", LESSON),
            "done-one": ("lesson", "promoted", LESSON),
            "a-friction": ("friction", "open", LESSON),
        },
    )
    load(FakeCodescout(answer)).main([])
    out = capsys.readouterr().out
    assert "open-one" in out
    assert "done-one" not in out and "a-friction" not in out


def test_no_lesson_says_so_and_exits_0(tmp_path, monkeypatch, capsys):
    answer = project_with(tmp_path, monkeypatch, {"f": ("friction", "open", "x")})
    assert load(FakeCodescout(answer)).main([]) == 0
    assert capsys.readouterr().out.strip() == f"nothing to apply: no open lessons in {BOX}"


def test_a_lesson_without_a_rule_line_prints_its_title(tmp_path, monkeypatch, capsys):
    answer = project_with(tmp_path, monkeypatch, {"x": ("lesson", "open", "no fields here")})
    load(FakeCodescout(answer)).main([])
    assert capsys.readouterr().out.strip() == "- title of x [[x]]"


def test_a_multiline_rule_value_stays_on_its_own_line(tmp_path, monkeypatch, capsys):
    body = "**Rule:**   spaced    out\n\n**Applies when:** here\n"
    answer = project_with(tmp_path, monkeypatch, {"x": ("lesson", "open", body)})
    load(FakeCodescout(answer)).main([])
    assert capsys.readouterr().out.strip() == "- here: spaced out [[x]]"


def test_an_empty_rule_value_prints_the_title(tmp_path, monkeypatch, capsys):
    body = "**Rule:**\n\n**Applies when:** here\n"
    answer = project_with(tmp_path, monkeypatch, {"x": ("lesson", "open", body)})
    load(FakeCodescout(answer)).main([])
    assert capsys.readouterr().out.strip() == "- here: title of x [[x]]"


def test_an_argument_is_a_refusal(capsys):
    assert load(FakeCodescout({"entries": []})).main(["x"]) == 2
    assert capsys.readouterr().out.startswith("NOT DONE — ")


def test_an_answer_without_entries_is_a_refusal(capsys):
    assert load(FakeCodescout({"shown": False})).main([]) == 2
    assert "no `entries` list" in capsys.readouterr().out


def test_a_failed_list_is_a_refusal(capsys):
    fake = FakeCodescout(error=FakeCodescout.CodescoutError("boom"))
    assert load(fake).main([]) == 2
    assert "boom" in capsys.readouterr().out


def test_an_unreadable_file_is_a_refusal(tmp_path, monkeypatch, capsys):
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    answer = {"entries": [{"key": "r", "kind": "lesson", "status": "open", "path": "docs/missing.md", "title": "t"}]}
    assert load(FakeCodescout(answer)).main([]) == 2
    assert "cannot read" in capsys.readouterr().out
