"""Tests for `sweep.py` of the `sprint` template: what it prints for the open entries, and that it writes nothing.

A fake `codescout` module goes into `sys.modules` before the verb loads. Its `run` returns a prepared
answer and records its argv, its `box.key()` gives `plan-x`, and it has no write method, so a verb
that files, closes or updates anything fails with an `AttributeError`.
"""
import importlib.util
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parent.parent / "sweep.py"
BOX = "plan-x"
KEY = "2026-11-24-e"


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


def entry(kind, title="T", status="open", key=KEY):
    return {"key": key, "status": status, "title": title, "kind": kind, "path": "p.md",
            "archived": False, "tags": []}


@pytest.fixture
def load(monkeypatch):
    def _load(answer=None, error=None):
        fake = FakeCodescout(answer, error)
        monkeypatch.setitem(sys.modules, "codescout", fake)
        spec = importlib.util.spec_from_file_location("sprint_sweep", VERB_PATH)
        verb = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(verb)
        return verb, fake

    return _load


@pytest.mark.parametrize(("kind", "command"), [
    ("decision", f"promote {KEY} --to adr --kind decision"),
    ("invariant", f"promote {KEY} --to laws --kind law"),
    ("lesson", f"promote {KEY} --to laws --kind gotcha"),
    ("residual", f"promote {KEY} --to residuals --kind residual"),
    ("bug", f"promote {KEY} --to bugs --kind bug"),
    ("note", f"close {KEY} done"),
])
def test_each_kind_gets_its_destination(load, kind, command):
    verb, _ = load()
    lines = verb.sweep_lines(BOX, [entry(kind)])
    assert f"  codescout box {BOX} {command}  # T" in lines


def test_the_groups_print_in_a_fixed_order(load):
    verb, _ = load()
    kinds = ["note", "bug", "residual", "lesson", "invariant", "decision"]
    lines = verb.sweep_lines(BOX, [entry(k, key=f"k-{k}") for k in kinds])
    headers = [line.split(" ")[0] for line in lines if not line.startswith("  ")][1:]
    assert headers == ["decision", "invariant", "lesson", "residual", "bug", "note"]


def test_nothing_open_prints_the_end_command(load):
    verb, _ = load()
    expected = [
        f"nothing open in {BOX}; run: codescout box {BOX} end, "
        f"then git rm -rq .codescout/box/scripts/{BOX} && rm -rf .codescout/box/state/{BOX}"
    ]
    assert verb.sweep_lines(BOX, []) == expected
    assert verb.sweep_lines(BOX, [entry("note", status="done")]) == expected


def test_an_unknown_kind_is_listed_without_a_suggestion(load):
    verb, _ = load()
    lines = verb.sweep_lines(BOX, [entry("idea")])
    assert "  # T (kind idea: sweep.py has no destination for it)" in lines
    assert not any(line.startswith("  codescout box") for line in lines)


def test_a_title_cannot_change_the_command(load):
    verb, _ = load()
    lines = verb.sweep_lines(BOX, [entry("note", title="x'; rm -rf y # z\nnext")])
    line = [l for l in lines if l.startswith("  codescout box")][0]
    assert line == f"  codescout box {BOX} close {KEY} done  # x'; rm -rf y # z next"
    assert "\n" not in line
    assert line.split("  # ")[0] == f"  codescout box {BOX} close {KEY} done"


def test_the_output_has_one_command_line_per_entry(load):
    verb, _ = load()
    entries = [entry("note", key=f"2026-11-24-n{i}") for i in range(50)]
    lines = verb.sweep_lines(BOX, entries)
    assert len([l for l in lines if l.startswith(f"  codescout box {BOX} close")]) == 50
    assert len(lines) == 50 + 2


def test_an_answer_without_entries_is_refused(load, capsys):
    verb, _ = load(answer={})
    assert verb.main([]) == 2
    assert capsys.readouterr().out.startswith("NOT DONE — ")


def test_a_failed_list_is_refused(load, capsys):
    verb, fake = load()
    fake.error = fake.CodescoutError("boom")
    assert verb.main([]) == 2
    assert capsys.readouterr().out.startswith("NOT DONE — ")


def test_the_verb_lists_through_the_core_and_writes_nothing(load, capsys, monkeypatch):
    monkeypatch.delenv("CODESCOUT_PROJECT", raising=False)
    verb, fake = load(answer={"entries": [entry("decision")]})
    assert verb.main([]) == 0
    assert fake.calls == [("box", BOX, "list", "--json")]
    assert "decision (1)" in capsys.readouterr().out

def test_the_verb_reads_the_box_of_the_project_it_runs_in(load, monkeypatch):
    # The core resolves a box from the working directory unless it is told the project; a verb run
    # as `codescout box --project <main> <key> sweep` must read <main>, not where it was started.
    monkeypatch.setenv("CODESCOUT_PROJECT", "/p")
    verb, fake = load(answer={"entries": []})
    assert verb.main([]) == 0
    assert fake.calls == [("box", "--project", "/p", BOX, "list", "--json")]


def test_a_decision_header_names_the_lines_adr_requires(load):
    verb, _ = load()
    lines = verb.sweep_lines(BOX, [entry("decision")])
    assert lines[1] == (
        "decision (1) — adr needs a **Scope:** line and an **Unanchored:** line; "
        "check with codescout box adr check"
    )
