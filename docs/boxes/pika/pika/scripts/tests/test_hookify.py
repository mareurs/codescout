"""Tests for `hookify.py` of the `pika-box` template.

A fake `codescout` module goes into `sys.modules` before the verb loads. Its `run` answers `list --json`
with prepared entries, and its `box` records every `add` and `close`, so a test can say what the verb wrote.
"""
import importlib.util
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parent.parent / "hookify.py"
BOX = "pika/pika"
NEW_KEY = "2026-11-28-deny-read-on-source"


def entry(key, kind="friction", status="open"):
    return {"key": key, "kind": kind, "status": status, "title": key, "path": f"docs/boxes/pika/pika/{key}.md"}


ENTRIES = [
    entry("2026-11-28-read-on-source"),
    entry("2026-11-28-read-on-a-rust-file"),
    entry("2026-11-28-grep-in-src"),
    entry("2026-11-28-landed-one", status="landed"),
    entry("2026-11-28-a-rule", kind="hookify", status="proposed"),
]


class FakeCodescout(types.ModuleType):
    class CodescoutError(Exception):
        pass

    def __init__(self, entries=ENTRIES, add_error=None, close_error_for=()):
        super().__init__("codescout")
        self.entries = entries
        self.added = []
        self.closed = []
        outer = self

        class Box:
            def key(self):
                return BOX

            def add(self, **fields):
                if add_error:
                    raise add_error
                outer.added.append(fields)
                return NEW_KEY

            def close(self, entry_key, status, text=None):
                if entry_key in close_error_for:
                    raise outer.CodescoutError("refused")
                outer.closed.append((entry_key, status, text))
                return entry_key

        self.box = Box()

    def run(self, *argv):
        assert argv[-2:] == ("list", "--json"), argv
        return {"entries": self.entries}


def load(fake):
    sys.modules["codescout"] = fake
    spec = importlib.util.spec_from_file_location("pika_hookify", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


@pytest.fixture(autouse=True)
def no_project(monkeypatch):
    monkeypatch.delenv("CODESCOUT_PROJECT", raising=False)


GOOD = ["--title", "Deny Read on source", "--predicate", "Read on a source file", "--decision", "deny", "--reason", "Use symbols"]


def test_files_the_rule_cites_the_frictions_and_closes_them(capsys):
    fake = FakeCodescout()
    verb = load(fake)
    code = verb.main(["read-on-source", "read-on-a-rust", *GOOD])
    assert code == 0
    assert len(fake.added) == 1
    added = fake.added[0]
    assert added["kind"] == "hookify"
    assert added["status"] == "proposed"
    assert added["fields"] == {"related": ["2026-11-28-read-on-source", "2026-11-28-read-on-a-rust-file"]}
    assert "[[2026-11-28-read-on-source]], [[2026-11-28-read-on-a-rust-file]]" in added["body"]
    assert "**Decision:** deny" in added["body"]
    assert [c[:2] for c in fake.closed] == [
        ("2026-11-28-read-on-source", "promoted"),
        ("2026-11-28-read-on-a-rust-file", "promoted"),
    ]
    assert all(c[2] == f"**Promoted to:** [[{NEW_KEY}]]" for c in fake.closed)
    out = capsys.readouterr().out.splitlines()
    assert out[0] == NEW_KEY
    assert out[1].startswith("promoted: ")


@pytest.mark.parametrize(
    "args, reason",
    [
        (["read-on-source", *GOOD], "2 frictions or more"),
        (["read-on-source", "read-on-source", *GOOD], "named twice"),
        (["read-on-source", "no-such", *GOOD], "names no entry"),
        (["read-on-source", "a-rule", *GOOD], "not a friction"),
        (["read-on-source", "landed-one", *GOOD], "not `open`"),
        (["2026-11-28", "read-on-source", *GOOD], "names 5 entries"),
    ],
)
def test_refuses_a_bad_pick_and_writes_nothing(args, reason, capsys):
    fake = FakeCodescout()
    verb = load(fake)
    assert verb.main(args) == 2
    out = capsys.readouterr().out
    assert out.startswith("NOT DONE — ")
    assert reason in out
    assert fake.added == [] and fake.closed == []


@pytest.mark.parametrize(
    "drop, word",
    [("--title", "--title"), ("--predicate", "--predicate"), ("--decision", "--decision"), ("--reason", "--reason")],
)
def test_refuses_a_missing_flag(drop, word, capsys):
    fake = FakeCodescout()
    verb = load(fake)
    args = list(GOOD)
    i = args.index(drop)
    del args[i : i + 2]
    assert verb.main(["read-on-source", "read-on-a-rust", *args]) == 2
    assert word in capsys.readouterr().out
    assert fake.added == []


def test_refuses_a_decision_that_is_not_deny_or_warn(capsys):
    fake = FakeCodescout()
    verb = load(fake)
    args = [a if a != "deny" else "block" for a in GOOD]
    assert verb.main(["read-on-source", "read-on-a-rust", *args]) == 2
    assert "`deny` or `warn`" in capsys.readouterr().out
    assert fake.added == []


def test_refuses_an_unknown_flag(capsys):
    fake = FakeCodescout()
    verb = load(fake)
    assert verb.main(["read-on-source", "read-on-a-rust", *GOOD, "--force"]) == 2
    assert "--force" in capsys.readouterr().out


def test_a_refused_add_closes_no_friction(capsys):
    fake = FakeCodescout(add_error=FakeCodescout.CodescoutError("same title"))
    verb = load(fake)
    assert verb.main(["read-on-source", "read-on-a-rust", *GOOD]) == 2
    assert "same title" in capsys.readouterr().out
    assert fake.closed == []


def test_a_friction_that_fails_to_close_exits_1_and_names_the_command(capsys):
    fake = FakeCodescout(close_error_for=("2026-11-28-read-on-a-rust-file",))
    verb = load(fake)
    assert verb.main(["read-on-source", "read-on-a-rust", *GOOD]) == 1
    out = capsys.readouterr().out
    assert "NOT FINISHED — " in out
    assert f"codescout box {BOX} close 2026-11-28-read-on-a-rust-file promoted" in out
    assert [c[0] for c in fake.closed] == ["2026-11-28-read-on-source"]


def test_an_answer_without_entries_is_a_refusal(capsys):
    fake = FakeCodescout(entries=None)
    fake.run = lambda *argv: {"shown": False}
    verb = load(fake)
    assert verb.main(["read-on-source", "read-on-a-rust", *GOOD]) == 2
    assert "no `entries` list" in capsys.readouterr().out
