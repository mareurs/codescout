"""Tests for `check.py` of the `pika-box` template: what it reports for `hookify` entries, and that it writes nothing.

A fake `codescout` module goes into `sys.modules` before the verb loads. It has no write method, so a verb
that files, closes or edits anything fails with an `AttributeError`. The entry files are real files in `tmp_path`.
"""
import importlib.util
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parent.parent / "check.py"
BOX = "pika/pika"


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
    spec = importlib.util.spec_from_file_location("pika_check", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def project_with(tmp_path, monkeypatch, files):
    """Write `files` ({key: (kind, status, body)}) under tmp_path; return the list answer for them."""
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    entries = []
    for key, (kind, status, body) in files.items():
        rel = f"docs/boxes/pika/pika/{key}.md"
        (tmp_path / rel).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / rel).write_text(body, encoding="utf-8")
        entries.append({"key": key, "kind": kind, "status": status, "title": key, "path": rel})
    return {"entries": entries}


TWO = "**Confirming data:** [[a]], [[b]]\n"


def test_a_clean_box_prints_nothing_and_exits_0(tmp_path, monkeypatch, capsys):
    answer = project_with(tmp_path, monkeypatch, {"r": ("hookify", "proposed", TWO)})
    verb = load(FakeCodescout(answer))
    assert verb.main([]) == 0
    assert capsys.readouterr().out.strip() == ""


def test_one_cited_friction_is_a_finding(tmp_path, monkeypatch, capsys):
    answer = project_with(tmp_path, monkeypatch, {"r": ("hookify", "proposed", "**Confirming data:** [[a]]\n")})
    verb = load(FakeCodescout(answer))
    assert verb.main([]) == 1
    assert "r: cites 1 frictions" in capsys.readouterr().out


def test_the_same_friction_cited_twice_counts_once(tmp_path, monkeypatch, capsys):
    answer = project_with(tmp_path, monkeypatch, {"r": ("hookify", "proposed", "**Confirming data:** [[a]], [[a]]\n")})
    verb = load(FakeCodescout(answer))
    assert verb.main([]) == 1
    assert "cites 1 frictions" in capsys.readouterr().out


def test_a_missing_confirming_line_is_a_finding(tmp_path, monkeypatch, capsys):
    answer = project_with(tmp_path, monkeypatch, {"r": ("hookify", "proposed", "**Pattern:** x\n")})
    verb = load(FakeCodescout(answer))
    assert verb.main([]) == 1
    assert "cites 0 frictions" in capsys.readouterr().out


@pytest.mark.parametrize("status", ["drafted", "active"])
def test_a_drafted_or_active_rule_needs_a_rule_file(status, tmp_path, monkeypatch, capsys):
    answer = project_with(tmp_path, monkeypatch, {"r": ("hookify", status, TWO)})
    verb = load(FakeCodescout(answer))
    assert verb.main([]) == 1
    assert "no `**Rule file:**` line" in capsys.readouterr().out


def test_a_rule_file_line_clears_the_finding(tmp_path, monkeypatch, capsys):
    answer = project_with(tmp_path, monkeypatch, {"r": ("hookify", "active", TWO + "**Rule file:** .claude/hookify.read.local.md\n")})
    verb = load(FakeCodescout(answer))
    assert verb.main([]) == 0


def test_a_proposed_rule_needs_no_rule_file(tmp_path, monkeypatch):
    answer = project_with(tmp_path, monkeypatch, {"r": ("hookify", "proposed", TWO)})
    verb = load(FakeCodescout(answer))
    assert verb.main([]) == 0


@pytest.mark.parametrize("status", ["landed", "deferred", "dropped"])
def test_a_settled_rule_is_not_checked(status, tmp_path, monkeypatch):
    answer = project_with(tmp_path, monkeypatch, {"r": ("hookify", status, "**Pattern:** moved in from an old tracker\n")})
    verb = load(FakeCodescout(answer))
    assert verb.main([]) == 0


def test_an_active_rule_with_no_citations_is_still_a_finding(tmp_path, monkeypatch, capsys):
    answer = project_with(tmp_path, monkeypatch, {"r": ("hookify", "active", "**Rule file:** x\n")})
    verb = load(FakeCodescout(answer))
    assert verb.main([]) == 1
    assert "cites 0 frictions" in capsys.readouterr().out


def test_a_friction_is_not_read(tmp_path, monkeypatch):
    answer = project_with(tmp_path, monkeypatch, {"f": ("friction", "open", "no confirming line at all")})
    verb = load(FakeCodescout(answer))
    assert verb.main([]) == 0


def test_it_lists_the_whole_box_terminal_entries_too(tmp_path, monkeypatch):
    answer = project_with(tmp_path, monkeypatch, {})
    fake = FakeCodescout(answer)
    load(fake).main([])
    assert fake.calls[0][-3:] == ("list", "--all", "--json")


def test_an_argument_is_a_refusal(capsys):
    verb = load(FakeCodescout({"entries": []}))
    assert verb.main(["x"]) == 2
    assert capsys.readouterr().out.startswith("NOT DONE — ")


def test_an_answer_without_entries_is_a_refusal(capsys):
    verb = load(FakeCodescout({"shown": False}))
    assert verb.main([]) == 2
    assert "no `entries` list" in capsys.readouterr().out


def test_an_unreadable_file_is_a_refusal(tmp_path, monkeypatch, capsys):
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    answer = {"entries": [{"key": "r", "kind": "hookify", "status": "open", "path": "docs/missing.md"}]}
    verb = load(FakeCodescout(answer))
    assert verb.main([]) == 2
    assert "cannot read" in capsys.readouterr().out
