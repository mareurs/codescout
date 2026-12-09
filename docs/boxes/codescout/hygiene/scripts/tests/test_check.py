"""Tests for `check.py` of the `hygiene-box` template: what it reports for `sweep` and `meta` entries, and that it writes nothing.

A fake `codescout` module goes into `sys.modules` before the verb loads. It has no write method, so a verb
that files, closes or edits anything fails with an `AttributeError`. The entry files are real files in `tmp_path`.
"""
import importlib.util
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parent.parent / "check.py"
BOX = "hygiene/hygiene"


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
    spec = importlib.util.spec_from_file_location("hygiene_check", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def project_with(tmp_path, monkeypatch, files):
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    entries = []
    for key, (kind, body) in files.items():
        rel = f"docs/boxes/hygiene/hygiene/{key}.md"
        (tmp_path / rel).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / rel).write_text(body, encoding="utf-8")
        entries.append({"key": key, "kind": kind, "status": "done", "title": key, "path": rel})
    return {"entries": entries}


SWEEP = "---\nkind: entry\nnext_sweep_due: '2026-12-28'\n---\n\n| Detector | Mode |\n|---|---|\n| D1 | individual |\n"
META = "**Verdict:** hit\n\nthe detector caught drift\n"


def test_a_complete_sweep_and_meta_are_clean(tmp_path, monkeypatch, capsys):
    answer = project_with(tmp_path, monkeypatch, {"s": ("sweep", SWEEP), "m": ("meta", META)})
    assert load(FakeCodescout(answer)).main([]) == 0
    assert capsys.readouterr().out.strip() == ""


def test_an_unquoted_date_is_accepted(tmp_path, monkeypatch):
    body = SWEEP.replace("'2026-12-28'", "2026-12-28")
    answer = project_with(tmp_path, monkeypatch, {"s": ("sweep", body)})
    assert load(FakeCodescout(answer)).main([]) == 0


@pytest.mark.parametrize(
    "kind, body, finding",
    [
        ("sweep", SWEEP.replace("next_sweep_due: '2026-12-28'\n", ""), "`next_sweep_due` is missing"),
        ("sweep", SWEEP.replace("2026-12-28", "next month"), "`next_sweep_due` is missing"),
        ("sweep", SWEEP.split("| Detector")[0], "no detector trust table"),
        ("meta", "the detector caught drift\n", "no `**Verdict:**` line"),
        ("meta", "**Verdict:** great\n", "no `**Verdict:**` line"),
    ],
)
def test_each_missing_part_is_a_finding(kind, body, finding, tmp_path, monkeypatch, capsys):
    answer = project_with(tmp_path, monkeypatch, {"e": (kind, body)})
    assert load(FakeCodescout(answer)).main([]) == 1
    out = capsys.readouterr().out
    assert out.startswith("e: ")
    assert finding in out


def test_another_kind_is_not_read(tmp_path, monkeypatch):
    answer = project_with(tmp_path, monkeypatch, {"x": ("friction", "no fields")})
    assert load(FakeCodescout(answer)).main([]) == 0


def test_an_argument_is_a_refusal(capsys):
    assert load(FakeCodescout({"entries": []})).main(["x"]) == 2
    assert capsys.readouterr().out.startswith("NOT DONE — ")


def test_an_answer_without_entries_is_a_refusal(capsys):
    assert load(FakeCodescout({"shown": False})).main([]) == 2
    assert "no `entries` list" in capsys.readouterr().out


def test_an_unreadable_file_is_a_refusal(tmp_path, monkeypatch, capsys):
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    answer = {"entries": [{"key": "r", "kind": "sweep", "status": "done", "path": "docs/missing.md"}]}
    assert load(FakeCodescout(answer)).main([]) == 2
    assert "cannot read" in capsys.readouterr().out
