"""Tests for the `codescout` helper module that `codescout py` scripts import.

The module is loaded by path. The binary is a stub script written into `tmp_path`: it records its
argv and stdin to a file beside it and answers with the stdout, stderr and exit code that the test
queued in a config file beside it. No test touches a real codescout binary or the real
environment: the two variables the module reads are set through `monkeypatch`.
"""
import importlib.util
import json
import stat
import sys
from pathlib import Path

import pytest

MODULE_PATH = Path(__file__).resolve().parents[1] / "src" / "cli" / "py" / "codescout.py"

STUB = """#!{python}
import json, sys
from pathlib import Path

here = Path(__file__).resolve().parent
record = here / "record.jsonl"
config = json.loads((here / "config.json").read_text())
seen = len(record.read_text().splitlines()) if record.exists() else 0
with record.open("a") as f:
    f.write(json.dumps({{"argv": sys.argv[1:], "stdin": sys.stdin.read()}}) + "\\n")
reply = config[min(seen, len(config) - 1)]
sys.stdout.write(reply.get("stdout", ""))
sys.stderr.write(reply.get("stderr", ""))
sys.exit(reply.get("exit", 0))
"""


@pytest.fixture
def module():
    spec = importlib.util.spec_from_file_location("codescout_under_test", MODULE_PATH)
    loaded = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(loaded)
    return loaded


class Stub:
    def __init__(self, directory):
        self.directory = directory
        self.binary = directory / "codescout-stub"
        self.binary.write_text(STUB.format(python=sys.executable))
        self.binary.chmod(self.binary.stat().st_mode | stat.S_IXUSR)

    def reply(self, *replies):
        (self.directory / "config.json").write_text(json.dumps(list(replies)))

    def calls(self):
        text = (self.directory / "record.jsonl").read_text()
        return [json.loads(line) for line in text.splitlines()]


@pytest.fixture
def stub(tmp_path, monkeypatch):
    directory = tmp_path / "bin"
    directory.mkdir()
    made = Stub(directory)
    monkeypatch.setenv("CODESCOUT_BIN", str(made.binary))
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path / "project"))
    made.project = str(tmp_path / "project")
    return made


def test_call_sends_action_and_args_on_stdin(module, stub):
    stub.reply({"stdout": json.dumps({"ok": True})})
    module.doc.append_entry(id="a", title="t")
    (call,) = stub.calls()
    assert call["argv"][:3] == ["call", "doc", "-"]
    assert json.loads(call["stdin"]) == {"action": "append_entry", "id": "a", "title": "t"}


def test_call_passes_the_project(module, stub):
    stub.reply({"stdout": "{}"})
    module.call("doc", action="find")
    (call,) = stub.calls()
    argv = call["argv"]
    assert argv[argv.index("--project") + 1] == stub.project


def test_success_returns_the_json_unchanged(module, stub):
    body = {"count": 0, "items": [], "hints": {}}
    stub.reply({"stdout": json.dumps(body)})
    assert module.doc.find(kind="spec") == body


def test_failure_raises_with_error_and_hint(module, stub):
    stub.reply({"stdout": json.dumps({"ok": False, "error": "e", "hint": "h"}), "exit": 1})
    with pytest.raises(module.CodescoutError) as caught:
        module.doc.get(id="x")
    assert caught.value.exit_code == 1
    assert caught.value.error == "e"
    assert caught.value.hint == "h"


def test_failure_without_json_keeps_stderr(module, stub):
    stub.reply({"stderr": "boom", "exit": 2})
    with pytest.raises(module.CodescoutError) as caught:
        module.doc.get(id="x")
    assert caught.value.exit_code == 2
    assert "boom" in caught.value.error
    assert caught.value.stderr == "boom"


def test_find_iter_pages_until_a_short_page(module, stub):
    stub.reply(
        {"stdout": json.dumps({"count": 2, "items": [{"id": "a"}, {"id": "b"}]})},
        {"stdout": json.dumps({"count": 1, "items": [{"id": "c"}]})},
    )
    got = list(module.doc.find_iter(page=2, kind="spec"))
    assert [item["id"] for item in got] == ["a", "b", "c"]
    sent = [json.loads(call["stdin"]) for call in stub.calls()]
    assert [s["offset"] for s in sent] == [0, 2]
    assert all(s["action"] == "find" and s["limit"] == 2 and s["kind"] == "spec" for s in sent)


def test_hot_view_returns_the_not_shown_object(module, stub):
    stub.reply({"stdout": json.dumps({"shown": False, "not_shown": "r"}), "exit": 2})
    assert module.hot_view("T") == {"shown": False, "not_shown": "r"}
    (call,) = stub.calls()
    argv = call["argv"]
    assert argv[:3] == ["hot-view", "T", "--json"]
    assert argv[argv.index("--project") + 1] == stub.project


def test_hot_view_returns_the_view_on_exit_zero(module, stub):
    stub.reply({"stdout": json.dumps({"shown": True, "hot": []})})
    assert module.hot_view("T") == {"shown": True, "hot": []}


def test_hot_view_raises_when_exit_two_carries_no_json(module, stub):
    stub.reply({"stderr": "usage", "exit": 2})
    with pytest.raises(module.CodescoutError) as caught:
        module.hot_view("T")
    assert caught.value.exit_code == 2


def test_run_returns_parsed_json_or_the_text(module, stub):
    stub.reply({"stdout": '{"a": 1}'}, {"stdout": "plain text\n"})
    assert module.run("version", "--json") == {"a": 1}
    assert module.run("version") == "plain text\n"
    assert stub.calls()[0]["argv"] == ["version", "--json"]


def test_run_raises_on_a_failing_exit(module, stub):
    stub.reply({"stderr": "nope", "exit": 3})
    with pytest.raises(module.CodescoutError) as caught:
        module.run("bogus")
    assert caught.value.exit_code == 3


def test_missing_environment_names_codescout_py(module, monkeypatch):
    monkeypatch.delenv("CODESCOUT_BIN", raising=False)
    monkeypatch.delenv("CODESCOUT_PROJECT", raising=False)
    with pytest.raises(module.CodescoutError) as caught:
        module.doc.find()
    assert "codescout py" in str(caught.value)
    with pytest.raises(module.CodescoutError) as caught:
        module.run("version")
    assert "codescout py" in str(caught.value)


def test_missing_project_alone_names_codescout_py(module, stub, monkeypatch):
    monkeypatch.delenv("CODESCOUT_PROJECT", raising=False)
    with pytest.raises(module.CodescoutError) as caught:
        module.doc.find()
    assert "codescout py" in str(caught.value)
    assert not (stub.directory / "record.jsonl").exists()


def test_every_doc_method_is_named_after_its_action(module, stub):
    stub.reply({"stdout": "{}"})
    names = [n for n in vars(type(module.doc)) if not n.startswith("_") and n != "find_iter"]
    assert names
    for name in names:
        getattr(module.doc, name)()
    sent = [json.loads(call["stdin"])["action"] for call in stub.calls()]
    assert sent == names
