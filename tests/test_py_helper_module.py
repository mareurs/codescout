"""Tests for the `codescout` helper module that `codescout py` scripts import.

The module is loaded by path. The binary is a stub script written into `tmp_path`: it records its
argv and stdin to a file beside it and answers with the stdout, stderr and exit code that the test
queued in a config file beside it. No test touches a real codescout binary or the real
environment: the two variables the module reads are set through `monkeypatch`.
"""
import importlib.util
import io
import json
import os
import stat
import subprocess
import sys
from pathlib import Path

import pytest

MODULE_PATH = Path(__file__).resolve().parents[1] / "src" / "cli" / "py" / "codescout.py"
CASES_PATH = Path(__file__).resolve().parent / "data" / "text_fields_cases.json"

# Every stub fails (exit 98) past this many calls, so code that pages forever fails fast instead of
# hanging. Above the 201 calls of the offset-clamp test.
MAX_STUB_CALLS = 250

STUB = """#!{python}
import json, sys
from pathlib import Path

here = Path(__file__).resolve().parent
record = here / "record.jsonl"
config = json.loads((here / "config.json").read_text())
seen = len(record.read_text().splitlines()) if record.exists() else 0
with record.open("a") as f:
    f.write(json.dumps({{"argv": sys.argv[1:], "stdin": sys.stdin.read()}}) + "\\n")
if seen >= {max_calls}:
    sys.stderr.write("stub call cap reached: the code under test called the binary {max_calls} times")
    sys.exit(98)
if (here / "strict").exists() and seen >= len(config):
    sys.stderr.write("stub reply queue exhausted")
    sys.exit(97)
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
        self.binary.write_text(STUB.format(python=sys.executable, max_calls=MAX_STUB_CALLS))
        self.binary.chmod(self.binary.stat().st_mode | stat.S_IXUSR)

    def reply(self, *replies, strict=False):
        """Queue the replies. A strict stub exits 97 for any call beyond the queue."""
        (self.directory / "config.json").write_text(json.dumps(list(replies)))
        marker = self.directory / "strict"
        if strict:
            marker.write_text("")
        elif marker.exists():
            marker.unlink()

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


def test_call_passes_encoded(module, stub):
    """`call` sends `json.dumps` output, so the door must not guard it (D4)."""
    stub.reply({"stdout": "{}"})
    module.call("doc", action="create", body="a\tb")
    (call,) = stub.calls()
    assert "--encoded" in call["argv"]
    assert json.loads(call["stdin"])["body"] == "a\tb"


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




def _page(ids, **hints):
    return {"stdout": json.dumps({"count": len(ids), "items": [{"id": i} for i in ids], "hints": hints})}


def test_find_iter_goes_on_past_a_short_page_while_the_server_reports_more(module, stub):
    # A page shortened by the server (a worktree session drops main twins after the SQL page)
    # is not the last page: `more_in_scope` says rows remain.
    stub.reply(
        _page(["a", "b"], more_in_scope=4),
        _page(["c", "d", "e"], more_in_scope=1),
        _page(["f"]),
        strict=True,
    )
    got = list(module.doc.find_iter(page=3, kind="spec"))
    assert [item["id"] for item in got] == ["a", "b", "c", "d", "e", "f"]
    sent = [json.loads(call["stdin"]) for call in stub.calls()]
    assert len(sent) == 3
    assert all(s["action"] == "find" and s["limit"] == 3 and s["kind"] == "spec" for s in sent)


@pytest.mark.parametrize(
    "body",
    [
        {"items": [{"id": "a"}, {"id": "b"}], "hints": {}},
        {"items": [{"id": "a"}, {"id": "b"}], "hints": {"more_in_scope": 0}},
        {"items": [{"id": "a"}, {"id": "b"}]},
    ],
    ids=["empty-hints", "zero", "no-hints-key"],
)
def test_find_iter_stops_on_a_full_page_when_nothing_is_left(module, stub, body):
    stub.reply({"stdout": json.dumps(body)}, strict=True)
    got = list(module.doc.find_iter(page=2))
    assert [item["id"] for item in got] == ["a", "b"]
    assert len(stub.calls()) == 1


def test_find_iter_advances_the_offset_by_the_page_not_by_the_rows_received(module, stub):
    stub.reply(
        _page(["a"], more_in_scope=5),
        _page([], more_in_scope=3),
        _page(["b"]),
        strict=True,
    )
    got = list(module.doc.find_iter(page=2))
    assert [item["id"] for item in got] == ["a", "b"]
    sent = [json.loads(call["stdin"]) for call in stub.calls()]
    assert [s["offset"] for s in sent] == [0, 2, 4]


@pytest.mark.parametrize("page", [0, -1, 501, 1000])
def test_find_iter_refuses_a_page_outside_one_to_the_servers_limit_of_500(module, stub, page):
    stub.reply(_page([]), strict=True)
    with pytest.raises(ValueError, match="500"):
        list(module.doc.find_iter(page=page))
    assert not (stub.directory / "record.jsonl").exists()


def test_find_iter_accepts_the_servers_largest_page(module, stub):
    stub.reply(_page(["a"]), strict=True)
    assert [item["id"] for item in module.doc.find_iter(page=500)] == ["a"]
    assert json.loads(stub.calls()[0]["stdin"])["limit"] == 500


def test_find_iter_raises_instead_of_rereading_the_page_the_server_clamps_offset_to(module, stub):
    # The server clamps `offset` to 100000; a request past it would return the page at 100000
    # again. 201 pages cover offsets 0 through 100000, and the 202nd call must not be made.
    stub.reply(*[_page([], more_in_scope=1) for _ in range(201)], strict=True)
    with pytest.raises(module.CodescoutError) as caught:
        list(module.doc.find_iter(page=500))
    assert "100000" in caught.value.error
    sent = [json.loads(call["stdin"]) for call in stub.calls()]
    assert len(sent) == 201
    assert sent[-1]["offset"] == 100000


@pytest.mark.parametrize("name", ["semantic", "query", "q"])
def test_find_iter_refuses_a_semantic_query(module, stub, name):
    stub.reply(_page([]), strict=True)
    with pytest.raises(module.CodescoutError) as caught:
        list(module.doc.find_iter(**{name: "how does paging work"}))
    assert "doc.find" in caught.value.error
    assert not (stub.directory / "record.jsonl").exists()


# A stub with state: a table of rows that `find` pages through newest first (`updated_at`
# descending, then `id`, as the catalog orders them) and `update` changes, stamping `updated_at`.
STATEFUL_STUB = """#!{python}
import json, sys
from pathlib import Path

here = Path(__file__).resolve().parent
db_path = here / "db.json"
db = json.loads(db_path.read_text())
db["calls"] += 1
if db["calls"] > {max_calls}:
    sys.stderr.write("stub call cap reached")
    sys.exit(98)
request = json.loads(sys.stdin.read())
if request["action"] == "find":
    rows = [r for r in db["rows"] if all(r[k] == request[k] for k in ("kind", "status") if k in request)]
    rows.sort(key=lambda r: (-r["updated_at"], r["id"]))
    offset, limit = request.get("offset", 0), request["limit"]
    page = rows[offset:offset + limit]
    more = len(rows) - offset - len(page)
    out = {{"count": len(page), "items": page, "hints": {{"more_in_scope": more}} if more > 0 else {{}}}}
else:
    db["clock"] += 1
    for row in db["rows"]:
        if row["id"] == request["id"]:
            row.update(request["patch"])
            row["updated_at"] = db["clock"]
    out = {{"ok": True}}
db_path.write_text(json.dumps(db))
sys.stdout.write(json.dumps(out))
"""


def test_find_iter_visits_every_row_once_while_the_loop_body_moves_rows(module, tmp_path, monkeypatch):
    # Each update takes its row out of the filter (and would move it to the front by
    # `updated_at`), so paging by offset while the loop runs skips rows: 4 of 6 were visited.
    binary = tmp_path / "codescout-stateful"
    binary.write_text(STATEFUL_STUB.format(python=sys.executable, max_calls=MAX_STUB_CALLS))
    binary.chmod(binary.stat().st_mode | stat.S_IXUSR)
    rows = [{"id": f"s{n}", "kind": "spec", "status": "draft", "updated_at": n} for n in range(1, 7)]
    (tmp_path / "db.json").write_text(json.dumps({"rows": rows, "clock": 6, "calls": 0}))
    monkeypatch.setenv("CODESCOUT_BIN", str(binary))
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path / "project"))

    seen = []
    for row in module.doc.find_iter(page=2, kind="spec", status="draft"):
        seen.append(row["id"])
        module.doc.update(id=row["id"], patch={"status": "active"})

    assert sorted(seen) == [f"s{n}" for n in range(1, 7)], seen
    assert module.doc.find(kind="spec", status="draft", limit=10)["count"] == 0


def test_find_iter_raises_when_a_page_has_no_items(module, stub):
    stub.reply({"stdout": json.dumps({"count": 0, "hints": {}})}, strict=True)
    with pytest.raises(module.CodescoutError) as caught:
        list(module.doc.find_iter(kind="spec"))
    assert "items" in caught.value.error


def test_a_stub_past_its_call_cap_fails_instead_of_answering(module, stub):
    stub.reply({"stdout": "{}"})
    for _ in range(MAX_STUB_CALLS):
        module.call("doc", action="find")
    with pytest.raises(module.CodescoutError) as caught:
        module.call("doc", action="find")
    assert caught.value.exit_code == 98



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


BOX_VARIABLES = {
    "CODESCOUT_BOX_KEY": "quality/frictions",
    "CODESCOUT_BOX_DIR": "docs/boxes/quality/frictions",
    "CODESCOUT_BOX_STATE": "/repo/.codescout/box/state/quality/frictions",
}


def test_box_reads_its_three_variables(module, monkeypatch):
    for name, value in BOX_VARIABLES.items():
        monkeypatch.setenv(name, value)
    assert module.box.key() == "quality/frictions"
    assert module.box.dir() == "docs/boxes/quality/frictions"
    assert module.box.state_dir() == "/repo/.codescout/box/state/quality/frictions"
    assert "box" in module.__all__


# mutation: split the address at the last `/`, or return the whole key from `box()`.
def test_box_and_collection_are_the_two_parts_of_the_address(module, monkeypatch):
    monkeypatch.setenv("CODESCOUT_BOX_KEY", "quality/frictions")
    assert (module.box.box(), module.box.collection()) == ("quality", "frictions")
    monkeypatch.delenv("CODESCOUT_BOX_KEY")
    with pytest.raises(module.CodescoutError) as caught:
        module.box.collection()
    assert "CODESCOUT_BOX_KEY" in str(caught.value)


# `codescout py` does not set the box variables, so its name in the remedy sends the caller back to the call that failed.
@pytest.mark.parametrize(
    ("name", "read"),
    [("CODESCOUT_BOX_KEY", "key"), ("CODESCOUT_BOX_DIR", "dir"), ("CODESCOUT_BOX_STATE", "state_dir")],
)
def test_a_missing_box_variable_names_the_box_verb_not_codescout_py(module, monkeypatch, name, read):
    monkeypatch.delenv(name, raising=False)
    with pytest.raises(module.CodescoutError) as caught:
        getattr(module.box, read)()
    text = str(caught.value)
    assert f"{name} is not set" in text
    assert "`codescout box <box>[/<collection>] <verb>`" in text
    assert "codescout py" not in text


def test_a_missing_project_variable_names_codescout_py(module, monkeypatch):
    monkeypatch.delenv("CODESCOUT_PROJECT", raising=False)
    with pytest.raises(module.CodescoutError) as caught:
        module._environment("CODESCOUT_PROJECT")
    assert "`codescout py`" in str(caught.value)


def test_collection_is_none_for_a_box_verb(module, monkeypatch):
    monkeypatch.setenv("CODESCOUT_BOX_KEY", "eval")
    assert (module.box.box(), module.box.collection()) == ("eval", None)


def test_a_box_verb_writes_to_the_collection_it_names(module, stub, monkeypatch):
    monkeypatch.setenv("CODESCOUT_BOX_KEY", "eval")
    stub.reply(_written("e-1"))
    assert module.box.add(collection="stats", title="t") == "e-1"
    (made,) = stub.calls()
    assert made["argv"][4:6] == ["eval/stats", "add"]
    assert json.loads(made["stdin"]) == {"title": "t"}


def test_the_refusal_lists_the_collections_of_the_box(module, stub, monkeypatch, tmp_path):
    """`CODESCOUT_BOX_DIR` is repo-relative (`docs/boxes/<box>`); the helper joins it with the project."""
    project = tmp_path / "project"
    for name in ("stats", "cases"):
        (project / "docs/boxes/eval" / name).mkdir(parents=True)
        (project / "docs/boxes/eval" / name / "readme.md").write_text("x")
    (project / "docs/boxes/eval/scripts").mkdir()
    monkeypatch.setenv("CODESCOUT_BOX_KEY", "eval")
    monkeypatch.setenv("CODESCOUT_BOX_DIR", "docs/boxes/eval")
    with pytest.raises(ValueError) as caught:
        module.box.add(title="t")
    assert str(caught.value) == (
        "a box verb names its collection: codescout.box.add(collection=...); "
        "collections of eval: eval/cases, eval/stats"
    )


def test_the_refusal_falls_back_when_the_box_folder_cannot_be_read(module, stub, monkeypatch):
    monkeypatch.setenv("CODESCOUT_BOX_KEY", "eval")
    monkeypatch.setenv("CODESCOUT_BOX_DIR", "docs/boxes/eval")
    with pytest.raises(ValueError) as caught:
        module.box.now("e-1", "t")
    assert str(caught.value) == "a box verb names its collection: codescout.box.now(collection=...)"


def test_a_collection_verb_may_name_a_sibling_collection(module, stub, monkeypatch):
    monkeypatch.setenv("CODESCOUT_BOX_KEY", "eval/cases")
    stub.reply(_written("e-1"))
    module.box.add(collection="stats", title="t")
    module.box.close("e-1", "done", collection="stats")
    argvs = [c["argv"] for c in stub.calls()]
    assert [a[4] for a in argvs] == ["eval/stats", "eval/stats"]


def test_a_box_verb_writes_to_a_nested_collection_it_names(module, stub, monkeypatch):
    monkeypatch.setenv("CODESCOUT_BOX_KEY", "harness")
    stub.reply(_written("e-1"))
    assert module.box.add(collection="evals/context-miner", title="t") == "e-1"
    module.box.close("e-1", "done", collection="evals/cm")
    argvs = [c["argv"] for c in stub.calls()]
    assert [a[4:6] for a in argvs] == [
        ["harness/evals/context-miner", "add"],
        ["harness/evals/cm", "close"],
    ]


def test_a_collection_verb_names_a_nested_sibling_in_its_own_box(module, stub, monkeypatch):
    monkeypatch.setenv("CODESCOUT_BOX_KEY", "harness/evals/cm")
    stub.reply(_written("e-1"))
    module.box.add(collection="evals/cl", title="t")
    module.box.add(collection="other", title="t")
    assert [c["argv"][4] for c in stub.calls()] == ["harness/evals/cl", "harness/other"]


def test_the_refusal_lists_the_nested_collections_of_the_box(module, stub, monkeypatch, tmp_path):
    project = tmp_path / "project"
    box = project / "docs/boxes/harness"
    for rel in (
        "stats", "evals/cm", "evals/cl", "evals/cm/inner",
        # Below a collection's support folders and below a hidden folder: no collection.
        "evals/cm/files/k", "evals/cm/scripts/s", "evals/.hidden/h", "files/f", "scripts/s",
    ):
        (box / rel).mkdir(parents=True)
        (box / rel / "readme.md").write_text("x")
    (box / "evals/loose").mkdir()
    monkeypatch.setenv("CODESCOUT_BOX_KEY", "harness")
    monkeypatch.setenv("CODESCOUT_BOX_DIR", "docs/boxes/harness")
    with pytest.raises(ValueError) as caught:
        module.box.add(title="t")
    assert str(caught.value) == (
        "a box verb names its collection: codescout.box.add(collection=...); collections of harness: "
        "harness/evals/cl, harness/evals/cm, harness/evals/cm/inner, harness/stats"
    )


@pytest.mark.parametrize(
    "bad",
    [
        "", "..", "a b", "a/", "/a", "a//b", "a/../b", "Stats", "a_b", "-a", "a-", "a--b",
        "files", "scripts", "a/files", "files/a", "a/scripts/b", ".hidden", "a/.b", 7,
    ],
)
def test_a_nested_collection_that_is_not_plain_names_is_refused(module, stub, monkeypatch, bad):
    monkeypatch.setenv("CODESCOUT_BOX_KEY", "harness")
    with pytest.raises(ValueError):
        module.box.add(collection=bad, title="t")
    assert not (stub.directory / "record.jsonl").exists()


@pytest.mark.parametrize("bad", ["", "..", "a b"])
def test_a_collection_that_is_not_a_plain_name_is_refused(module, stub, monkeypatch, bad):
    monkeypatch.setenv("CODESCOUT_BOX_KEY", "eval/cases")
    with pytest.raises(ValueError):
        module.box.add(collection=bad, title="t")
    assert not (stub.directory / "record.jsonl").exists()


@pytest.mark.parametrize("name", sorted(BOX_VARIABLES))
def test_box_without_its_variable_says_to_use_codescout_box(module, monkeypatch, name):
    for other, value in BOX_VARIABLES.items():
        monkeypatch.setenv(other, value)
    monkeypatch.delenv(name)
    method = {"CODESCOUT_BOX_KEY": module.box.key, "CODESCOUT_BOX_DIR": module.box.dir,
              "CODESCOUT_BOX_STATE": module.box.state_dir}[name]
    with pytest.raises(module.CodescoutError) as caught:
        method()
    assert name in str(caught.value)
    assert "codescout" in str(caught.value)


# mutation: write to the current folder, or write nothing, or return the name instead of the path.
def test_save_state_writes_the_text_in_the_state_folder(module, monkeypatch, tmp_path):
    monkeypatch.setenv("CODESCOUT_BOX_STATE", str(tmp_path))
    path = module.box.save_state("cursor", "5\n")
    assert path == str(tmp_path / "cursor")
    assert (tmp_path / "cursor").read_text(encoding="utf-8") == "5\n"


# mutation: leave the temporary file behind (skip the rename).
def test_save_state_replaces_the_file_and_leaves_no_other_file(module, monkeypatch, tmp_path):
    monkeypatch.setenv("CODESCOUT_BOX_STATE", str(tmp_path))
    module.box.save_state("seen.json", '{"a": 1}')
    module.box.save_state("seen.json", "{}")
    assert (tmp_path / "seen.json").read_text(encoding="utf-8") == "{}"
    assert sorted(p.name for p in tmp_path.iterdir()) == ["seen.json"]


# mutation: drop the check of the name, or let `.gitignore` through.
@pytest.mark.parametrize("bad", ["", ".", "..", "a/b", "a\\b", "../up", ".gitignore"])
def test_save_state_refuses_a_name_that_is_not_a_plain_file_name(module, monkeypatch, tmp_path, bad):
    monkeypatch.setenv("CODESCOUT_BOX_STATE", str(tmp_path))
    (tmp_path / ".gitignore").write_text("*\n", encoding="utf-8")
    with pytest.raises(ValueError):
        module.box.save_state(bad, "x")
    assert (tmp_path / ".gitignore").read_text(encoding="utf-8") == "*\n"
    assert [p.name for p in tmp_path.iterdir()] == [".gitignore"]
    assert not (tmp_path.parent / "up").exists()


# mutation: make the folder when it is missing: it would have no `.gitignore`, and git would show it.
def test_save_state_does_not_make_a_state_folder_that_is_missing(module, monkeypatch, tmp_path):
    missing = tmp_path / "state"
    monkeypatch.setenv("CODESCOUT_BOX_STATE", str(missing))
    with pytest.raises(module.CodescoutError) as caught:
        module.box.save_state("cursor", "5")
    assert str(missing) in str(caught.value)
    assert not missing.exists()


def test_save_state_without_its_variable_says_to_use_codescout_box(module, monkeypatch):
    monkeypatch.delenv("CODESCOUT_BOX_STATE", raising=False)
    with pytest.raises(module.CodescoutError) as caught:
        module.box.save_state("cursor", "5")
    assert "CODESCOUT_BOX_STATE" in str(caught.value)


def test_save_state_takes_text_and_not_bytes(module, monkeypatch, tmp_path):
    monkeypatch.setenv("CODESCOUT_BOX_STATE", str(tmp_path))
    with pytest.raises(TypeError):
        module.box.save_state("cursor", b"5")
    assert list(tmp_path.iterdir()) == []


def _created(path):
    return {"stdout": json.dumps({"abs_path": str(path), "id": "x", "key": "k"})}


def test_create_appends_the_relative_path_when_the_channel_is_set(module, stub, tmp_path, monkeypatch):
    project = tmp_path / "project"
    channel = tmp_path / "created.txt"
    monkeypatch.setenv("CODESCOUT_BOX_CREATED", str(channel))
    stub.reply(
        _created(project / "docs" / "a.md"),
        _created(project / "docs" / "sub" / "b.md"),
    )
    module.doc.create(collection="c", title="a")
    module.doc.create(collection="c", title="b")
    assert channel.read_text() == "docs/a.md\ndocs/sub/b.md\n"
def test_box_record_created_uses_rel_path_when_the_result_has_no_abs_path(module, stub, tmp_path, monkeypatch):
    channel = tmp_path / "created.txt"
    monkeypatch.setenv("CODESCOUT_BOX_CREATED", str(channel))
    stub.reply(
        {"stdout": json.dumps({"id": "x", "key": "k", "rel_path": "docs/a.md"})},
        {"stdout": json.dumps({"id": "y", "key": None, "rel_path": "docs/sub/b.md"})},
    )
    module.doc.create(collection="c", title="a")
    module.doc.create(collection="c", title="b")
    assert channel.read_text() == "docs/a.md\ndocs/sub/b.md\n"


def test_box_record_created_prefers_rel_path_over_abs_path(module, stub, tmp_path, monkeypatch):
    # `rel_path` is git-root-relative: it is the answer even when `abs_path` lies elsewhere.
    channel = tmp_path / "created.txt"
    monkeypatch.setenv("CODESCOUT_BOX_CREATED", str(channel))
    stub.reply({"stdout": json.dumps({
        "id": "x", "abs_path": str(tmp_path / "elsewhere" / "z.md"), "rel_path": "docs/z.md",
    })})
    module.doc.create(collection="c", title="z")
    assert channel.read_text() == "docs/z.md\n"


def test_box_record_created_falls_back_to_abs_path(module, stub, tmp_path, monkeypatch):
    channel = tmp_path / "created.txt"
    monkeypatch.setenv("CODESCOUT_BOX_CREATED", str(channel))
    stub.reply({"stdout": json.dumps({"id": "x", "abs_path": str(tmp_path / "project" / "docs" / "a.md")})})
    module.doc.create(collection="c", title="a")
    assert channel.read_text() == "docs/a.md\n"


def test_box_record_created_records_nothing_when_the_result_names_no_path(module, stub, tmp_path, monkeypatch):
    channel = tmp_path / "created.txt"
    monkeypatch.setenv("CODESCOUT_BOX_CREATED", str(channel))
    stub.reply({"stdout": json.dumps({"id": "x", "key": "k", "rel_path": None})})
    module.doc.create(collection="c", title="a")
    assert not channel.exists()


def test_create_writes_nothing_when_the_channel_is_unset(module, stub, tmp_path, monkeypatch):
    monkeypatch.delenv("CODESCOUT_BOX_CREATED", raising=False)
    stub.reply(_created(tmp_path / "project" / "docs" / "a.md"))
    assert module.doc.create(collection="c", title="a")["key"] == "k"
    assert list(tmp_path.glob("**/created*")) == []


def test_a_failed_create_records_nothing(module, stub, tmp_path, monkeypatch):
    channel = tmp_path / "created.txt"
    monkeypatch.setenv("CODESCOUT_BOX_CREATED", str(channel))
    stub.reply({"stdout": json.dumps({"error": "no"}), "exit": 1})
    with pytest.raises(module.CodescoutError):
        module.doc.create(collection="c", title="a")
    assert not channel.exists()


def test_only_create_records_created_files(module, stub, tmp_path, monkeypatch):
    channel = tmp_path / "created.txt"
    monkeypatch.setenv("CODESCOUT_BOX_CREATED", str(channel))
    stub.reply(_created(tmp_path / "project" / "docs" / "a.md"))
    module.doc.update(id="x", patch={})
    module.doc.get(id="x")
    assert not channel.exists()


class NoRead(io.StringIO):
    """A stdin that fails the test when anything reads it."""

    def read(self, *args):
        raise AssertionError("stdin was read")

    def isatty(self):
        return False


class Tty(NoRead):
    def isatty(self):
        return True


def _cases():
    return json.loads(CASES_PATH.read_text(encoding="utf-8"))


def _source(tmp_path, text, name="source.txt"):
    path = tmp_path / name
    path.write_bytes(text.encode("utf-8"))
    return str(path)


def test_read_input_matches_the_shared_apply_table(module, tmp_path):
    rows = _cases()["apply"]
    assert len(rows) >= 10, "the table must keep its rows"
    for row in rows:
        name = row["name"]
        source = _source(tmp_path, row["text"])
        argv = [json.dumps(row["input"]), "--encoded", "--text", row["field"], source]
        expect = row["expect"]
        probe = json.loads(json.dumps(row["input"]))
        if "refused" in expect:
            with pytest.raises(module.InputError):
                module.read_input(argv, NoRead())
            with pytest.raises(module.InputError):
                module._apply_text(probe, row["field"], row["text"], "body.md")
            assert probe == row["input"], f"{name}: a refusal leaves the input untouched"
        else:
            data, rest = module.read_input(argv, NoRead())
            assert data == expect["input"], name
            assert rest == [], name
            pointer = module._apply_text(probe, row["field"], row["text"], "body.md")
            assert pointer == expect["pointer"], name
            assert probe == expect["input"], name


def test_read_input_matches_the_shared_guard_table(module):
    rows = _cases()["guard"]
    assert len(rows) >= 7, "the table must keep its rows"
    for row in rows:
        name = row["name"]
        text = row["json_text"]
        parsed = json.loads(text)
        hit = module._control_escape(parsed)
        expect = row["expect"]
        if expect is None:
            assert hit is None, f"{name}: must pass, got {hit}"
            data, rest = module.read_input([text], NoRead())
            assert (data, rest) == (parsed, []), name
        else:
            assert hit is not None, f"{name}: must be refused"
            pointer, escape, _context = hit
            assert pointer == expect["pointer"], name
            assert escape == expect["escape"], name
            with pytest.raises(module.InputError) as caught:
                module.read_input([text], NoRead())
            assert f"`{pointer}`" in caught.value.error, name
            assert escape in caught.value.error, name
            # `--encoded` declares an encoder wrote the JSON: the same text is accepted.
            data, rest = module.read_input([text, "--encoded"], NoRead())
            assert (data, rest) == (parsed, []), name


def test_read_input_takes_json_from_the_first_argument_only_when_it_starts_with_a_brace(module):
    data, rest = module.read_input(['{"a": 1}'], NoRead())
    assert (data, rest) == ({"a": 1}, [])
    data, rest = module.read_input(["plain"], io.StringIO('{"b": 2}'))
    assert (data, rest) == ({"b": 2}, ["plain"])
    data, rest = module.read_input([], io.StringIO('{"c": 3}'))
    assert (data, rest) == ({"c": 3}, [])


@pytest.mark.parametrize("argument", ["{", '{"a":', '{"a": 1} {"b": 2}', "{not json}"])
def test_a_first_argument_that_starts_with_a_brace_but_is_not_an_object_is_refused(module, argument):
    with pytest.raises(module.InputError) as caught:
        module.read_input([argument], NoRead())
    assert "JSON" in caught.value.error
    assert isinstance(caught.value, module.CodescoutError)


def test_json_argument_false_reads_json_from_stdin_and_leaves_a_brace_argument_to_the_verb(module):
    data, rest = module.read_input(['{"x": 1}'], io.StringIO('{"b": 2}'), json_argument=False)
    assert (data, rest) == ({"b": 2}, ['{"x": 1}'])


def test_a_json_argument_with_leading_whitespace_is_the_input(module):
    # The Rust door accepts leading whitespace before the object; so does `read_input`.
    data, rest = module.read_input(['  \n{"x": 1}', "--days", "3"], NoRead())
    assert (data, rest) == ({"x": 1}, ["--days", "3"])


def test_text_from_stdin_while_the_json_comes_from_stdin_is_refused(module):
    stdin = NoRead()
    with pytest.raises(module.InputError) as caught:
        module.read_input(["--text", "body", "-"], stdin)
    assert "stdin" in caught.value.error
    with pytest.raises(module.InputError):
        module.read_input(["--text", "body", "-"], NoRead(), json_argument=False)


def test_two_text_sources_on_stdin_are_refused_before_stdin_is_read(module):
    with pytest.raises(module.InputError) as caught:
        module.read_input(['{}', "--text", "a", "-", "--text", "b", "-"], NoRead())
    assert "stdin" in caught.value.error


def test_text_from_stdin_keeps_the_bytes_exactly_when_the_json_is_an_argument(module):
    raw = "# T\r\nline\twith a tab and é\n".encode("utf-8")
    stdin = io.TextIOWrapper(io.BytesIO(raw), encoding="utf-8")
    data, rest = module.read_input(['{"title": "t"}', "--text", "body", "-"], stdin)
    assert data == {"title": "t", "body": raw.decode("utf-8")}
    assert rest == []


def test_a_text_source_that_is_not_utf8_or_is_missing_is_refused_naming_it(module, tmp_path):
    bad = tmp_path / "bad.bin"
    bad.write_bytes(b"ok \xff\xfe")
    with pytest.raises(module.InputError) as caught:
        module.read_input(["{}", "--text", "body", str(bad)], NoRead())
    assert str(bad) in caught.value.error and "UTF-8" in caught.value.error
    missing = tmp_path / "missing.md"
    with pytest.raises(module.InputError) as caught:
        module.read_input(["{}", "--text", "body", str(missing)], NoRead())
    assert str(missing) in caught.value.error


def test_one_field_given_twice_or_already_in_the_json_is_refused(module, tmp_path):
    one, two = _source(tmp_path, "1", "one.txt"), _source(tmp_path, "2", "two.txt")
    with pytest.raises(module.InputError):
        module.read_input(["{}", "--text", "body", one, "--text", "/body", two], NoRead())
    with pytest.raises(module.InputError) as caught:
        module.read_input(['{"body": "inline"}', "--text", "body", one], NoRead())
    assert "`/body` already holds" in caught.value.error


def test_text_without_its_two_values_is_refused(module):
    for argv in (["{}", "--text"], ["{}", "--text", "body"]):
        with pytest.raises(module.InputError) as caught:
            module.read_input(argv, NoRead())
        assert "--text" in caught.value.error


def test_the_guard_does_not_see_text_that_came_from_a_source(module, tmp_path):
    source = _source(tmp_path, "col1\tcol2\r\n")
    data, _ = module.read_input(["{}", "--text", "body", source], NoRead())
    assert data == {"body": "col1\tcol2\r\n"}


def test_encoded_skips_the_guard(module):
    text = '{"body": "a\\tb"}'
    with pytest.raises(module.InputError):
        module.read_input([text], NoRead())
    data, rest = module.read_input([text, "--encoded"], NoRead())
    assert (data, rest) == ({"body": "a\tb"}, [])
    data, rest = module.read_input(["--encoded"], io.StringIO(text))
    assert (data, rest) == ({"body": "a\tb"}, [])


def test_a_refusal_of_the_guard_shows_the_text_form_first_and_encoded_second(module):
    with pytest.raises(module.InputError) as caught:
        module.read_input(['{"body": "C:\\temp"}'], NoRead())
    first, second = caught.value.hint.split("\n")
    assert "--text body -" in first
    assert "--encoded" in second


def test_a_stray_backslash_that_breaks_the_json_gets_the_text_hint(module):
    with pytest.raises(module.InputError) as caught:
        module.read_input([], io.StringIO('{"body": "C:\\Users"}'))
    assert "--text body -" in caught.value.hint
    with pytest.raises(module.InputError) as caught:
        module.read_input([], io.StringIO('{"body": '))
    assert caught.value.hint is None


@pytest.mark.parametrize("text", ["", "not json", "[1]", '"s"', "null"])
def test_stdin_that_is_not_one_json_object_is_refused(module, text):
    with pytest.raises(module.InputError):
        module.read_input([], io.StringIO(text))


def test_a_stdin_that_cannot_be_read_is_refused(module):
    class Broken:
        def read(self):
            raise UnicodeDecodeError("utf-8", b"\xff", 0, 1, "invalid start byte")

    with pytest.raises(module.InputError):
        module.read_input([], Broken())


def test_a_tty_stdin_with_no_json_argument_gives_an_empty_object(module):
    assert module.read_input([], Tty()) == ({}, [])
    assert module.read_input(["--encoded"], Tty()) == ({}, [])
    assert module.read_input(["--days", "3"], Tty()) == ({}, ["--days", "3"])


def test_unconsumed_arguments_are_returned(module):
    data, rest = module.read_input(["{}", "--days", "3"], NoRead())
    assert (data, rest) == ({}, ["--days", "3"])
    data, rest = module.read_input(
        ["--days", "3", "--encoded", '{"a": 1}'], io.StringIO("{}")
    )
    assert (data, rest) == ({}, ["--days", "3", '{"a": 1}'])


def test_read_input_defaults_to_the_process_arguments_and_stdin(module, monkeypatch):
    monkeypatch.setattr(sys, "argv", ["verb.py", '{"a": 1}', "--days", "3"])
    monkeypatch.setattr(sys, "stdin", NoRead())
    assert module.read_input() == ({"a": 1}, ["--days", "3"])
    monkeypatch.setattr(sys, "argv", ["verb.py"])
    monkeypatch.setattr(sys, "stdin", io.StringIO('{"b": 2}'))
    assert module.read_input() == ({"b": 2}, [])


def test_read_input_and_input_error_are_exported(module):
    assert {"read_input", "InputError"} <= set(module.__all__)
    assert issubclass(module.InputError, module.CodescoutError)


# ---- codescout.box.add, now, edit and close: the core verbs, run for the box the verb is in ----


@pytest.fixture
def in_box(module, stub, monkeypatch):
    """A stub binary and the variables a verb of the collection `quality/frictions` runs with."""
    monkeypatch.setenv("CODESCOUT_BOX_KEY", "quality/frictions")
    return stub


def _written(key="e-1", **extra):
    """The `--json` answer of a core write that wrote."""
    return {"stdout": json.dumps({"done": True, "box": "frictions", "key": key, **extra}) + "\n"}


def _refused(reason, **extra):
    """The `--json` answer of a core write that refused: `NOT DONE`, exit 2."""
    return {"stdout": json.dumps({"done": False, "not_done": reason, **extra}) + "\n", "exit": 2}


COMMIT = "git add -- p.md && git commit -m 'docs(trackers): frictions: now e-1' -- p.md"

# helper name, how a test calls it, the argv the binary gets after `box --project P --json <key>`,
# and the one JSON object that goes to its stdin
BOX_WRITES = {
    "add": (
        lambda box: box.add(entry_kind="residual", title="T", body="b", status="open",
                            fields={"direction": "box"}),
        ["add", "--encoded"],
        {"entry_kind": "residual", "title": "T", "body": "b", "status": "open",
         "fields": {"direction": "box"}},
    ),
    "now": (
        lambda box: box.now("e-1", "doing it"),
        ["now", "e-1", "--encoded"],
        {"text": "doing it"},
    ),
    "edit": (
        lambda box: box.edit("e-1", "old words", "new words"),
        ["edit", "e-1", "--encoded"],
        {"old": "old words", "new": "new words"},
    ),
    "close": (
        lambda box: box.close("e-1", "fixed", "done in abc"),
        ["close", "e-1", "--encoded"],
        {"status": "fixed", "text": "done in abc"},
    ),
}


@pytest.mark.parametrize("verb", sorted(BOX_WRITES))
def test_each_helper_runs_its_core_verb_with_the_input_object_on_stdin(module, in_box, verb):
    call, verb_argv, sent = BOX_WRITES[verb]
    in_box.reply(_written("e-1"))
    assert call(module.box) == "e-1"
    (made,) = in_box.calls()
    assert made["argv"] == ["box", "--project", in_box.project, "--json", "quality/frictions", *verb_argv]
    assert json.loads(made["stdin"]) == sent


def test_close_without_a_reason_sends_no_text(module, in_box):
    in_box.reply(_written("e-1"))
    assert module.box.close("e-1", "fixed") == "e-1"
    (made,) = in_box.calls()
    assert json.loads(made["stdin"]) == {"status": "fixed"}


def test_edit_may_delete_the_old_text(module, in_box):
    in_box.reply(_written("e-1"))
    module.box.edit("e-1", "gone", "")
    assert json.loads(in_box.calls()[0]["stdin"]) == {"old": "gone", "new": ""}


def test_text_with_a_tab_and_a_backslash_goes_through_as_it_is(module, in_box):
    """`json.dumps` escapes a tab; `--encoded` says an encoder wrote the JSON, so the core's guard
    against a mis-escaped control character does not refuse it."""
    in_box.reply(_written("e-1"))
    module.box.now("e-1", "a\tb \\ c\nd")
    (made,) = in_box.calls()
    assert "--encoded" in made["argv"]
    assert json.loads(made["stdin"]) == {"text": "a\tb \\ c\nd"}


def test_the_helpers_use_the_box_key_of_the_running_verb(module, stub, monkeypatch):
    monkeypatch.setenv("CODESCOUT_BOX_KEY", "quality/residuals")
    stub.reply(_written("r-1"))
    for call, _, _ in BOX_WRITES.values():
        call(module.box)
    argvs = [c["argv"] for c in stub.calls()]
    assert len(argvs) == len(BOX_WRITES)
    assert [a[4] for a in argvs] == ["quality/residuals"] * len(BOX_WRITES)
    assert [a[5] for a in argvs] == [BOX_WRITES[v][1][0] for v in BOX_WRITES]


@pytest.mark.parametrize("verb", sorted(BOX_WRITES))
def test_a_box_verb_that_names_no_collection_is_refused(module, stub, monkeypatch, verb):
    monkeypatch.setenv("CODESCOUT_BOX_KEY", "eval")
    with pytest.raises(ValueError) as caught:
        BOX_WRITES[verb][0](module.box)
    assert f"codescout.box.{verb}(collection=...)" in str(caught.value)
    assert not (stub.directory / "record.jsonl").exists()


@pytest.mark.parametrize("verb", sorted(BOX_WRITES))
def test_a_helper_outside_a_box_verb_says_so_before_it_spawns(module, stub, monkeypatch, verb):
    monkeypatch.delenv("CODESCOUT_BOX_KEY", raising=False)
    with pytest.raises(module.CodescoutError) as caught:
        BOX_WRITES[verb][0](module.box)
    assert "CODESCOUT_BOX_KEY" in str(caught.value)
    assert not (stub.directory / "record.jsonl").exists()


def test_add_raises_with_the_not_done_reason_on_exit_2(module, in_box):
    reason = "a live entry already has this title: docs/x.md; do not file it again"
    in_box.reply(_refused(reason, hint="update that entry instead"))
    with pytest.raises(module.CodescoutError) as caught:
        module.box.add(entry_kind="f", title="T", body="b")
    assert caught.value.error == reason
    assert "NOT DONE" not in str(caught.value)
    assert caught.value.exit_code == 2
    assert caught.value.hint == "update that entry instead"
    assert caught.value.body["done"] is False


@pytest.mark.parametrize("verb", ["now", "edit", "close"])
def test_now_edit_and_close_raise_with_the_not_done_reason_on_exit_2(module, in_box, verb):
    reason = "`old` was found 2 times in the entry; give more text"
    in_box.reply(_refused(reason))
    with pytest.raises(module.CodescoutError) as caught:
        BOX_WRITES[verb][0](module.box)
    assert caught.value.error == reason
    assert caught.value.exit_code == 2
    assert caught.value.hint is None
    assert len(in_box.calls()) == 1


def test_a_key_the_core_refuses_is_sent_and_its_refusal_relayed(module, in_box):
    """The accepted keys live in `entry_of` and `ENTRY_KEYS` of `src/cli/boxes/write.rs`, where the
    core refuses any other; the helper does not keep a second copy of the set."""
    refusal = "`source` is not a key of an entry; the keys are: entry_kind (or kind), title, body"
    in_box.reply(_refused(refusal))
    with pytest.raises(module.CodescoutError) as caught:
        module.box.add(entry_kind="f", title="T", body="b", source="docs/x.md")
    assert caught.value.error == refusal
    assert json.loads(in_box.calls()[0]["stdin"])["source"] == "docs/x.md"


def test_a_write_that_exits_1_after_writing_names_the_entry_it_made(module, in_box):
    """A failed commit step of `add` exits 1 with the entry filed; a retry would file it twice."""
    in_box.reply({**_written("r-7"), "stderr": "commit: the commit failed\n", "exit": 1})
    with pytest.raises(module.CodescoutError) as caught:
        module.box.add(entry_kind="f", title="T", body="b")
    assert caught.value.exit_code == 1
    assert "r-7" in str(caught.value)
    assert "commit: the commit failed" in caught.value.stderr
    assert caught.value.body["key"] == "r-7"


def test_a_failure_without_json_keeps_what_the_process_said(module, in_box):
    in_box.reply({"stderr": "boom", "exit": 3})
    with pytest.raises(module.CodescoutError) as caught:
        module.box.now("e-1", "t")
    assert caught.value.exit_code == 3
    assert "boom" in caught.value.error


@pytest.mark.parametrize("stdout", ['{"done": true}\n', '{"done": true, "key": ""}\n', "e-1\n"])
def test_an_answer_that_names_no_key_raises(module, in_box, stdout):
    in_box.reply({"stdout": stdout})
    with pytest.raises(module.CodescoutError):
        module.box.now("e-1", "t")


def test_a_helper_returns_the_key_alone_and_calls_the_binary_once_for_a_commit_line(module, in_box):
    """The answer of `now` carries the one `git add … && git commit …` line. The helper returns
    the key alone, and the only call it makes is the one to the binary that answered (the test
    records codescout calls only, so it does not see a `git` process)."""
    in_box.reply(_written("e-1", commit=COMMIT))
    result = module.box.now("e-1", "t")
    assert result == "e-1" and isinstance(result, str)
    assert len(in_box.calls()) == 1


# ---- what the core says about committing reaches the verb's stderr ----


@pytest.mark.parametrize("verb", ["now", "edit", "close"])
def test_the_commit_line_of_now_edit_and_close_reaches_stderr(module, in_box, capsys, verb):
    in_box.reply(_written("e-1", commit=COMMIT))
    assert BOX_WRITES[verb][0](module.box) == "e-1"
    shown = capsys.readouterr()
    assert shown.err == COMMIT + "\n"
    assert shown.out == ""


@pytest.mark.parametrize("note", [
    "committed 0123456789ab: 1 new file(s)\n",
    "not committed: git's `codescout.boxCommit` is false\n  docs/x.md (left in the working tree)\n",
])
def test_the_commit_notes_of_add_reach_stderr(module, in_box, capsys, note):
    """Exit 0 with a note: a `commit: new-entries` box whose commit step committed, or was vetoed."""
    in_box.reply({**_written("r-1"), "stderr": note})
    assert module.box.add(entry_kind="f", title="T", body="b") == "r-1"
    shown = capsys.readouterr()
    assert shown.err == note
    assert shown.out == ""


def test_a_write_with_nothing_to_say_prints_nothing(module, in_box, capsys):
    in_box.reply(_written("e-1", commit=None))
    module.box.now("e-1", "t")
    module.box.add(entry_kind="f", title="T", body="b")
    shown = capsys.readouterr()
    assert (shown.out, shown.err) == ("", "")


def test_a_note_without_a_line_break_is_ended_with_one(module, in_box, capsys):
    in_box.reply({**_written("r-1", commit=COMMIT), "stderr": "committed abc: 1 new file(s)"})
    module.box.close("r-1", "fixed")
    assert capsys.readouterr().err == "committed abc: 1 new file(s)\n" + COMMIT + "\n"


# --- codescout.git: read-only git answers for a box verb -------------------------------------
#
# A verb under `docs/boxes/**/scripts/` may not import `subprocess`
# (`test_box_verbs_write_only_through_the_door.py`), so the patch-id of a fix comes from here.
# These tests run the real `git` in a repository of `tmp_path`: the oracle for a patch-id is git's
# own `git show <sha> | git patch-id --stable`, never a value the module computed.


def _git(repo, *args, **env):
    done = subprocess.run(
        ["git", "-C", str(repo), *args],
        check=True,
        capture_output=True,
        text=True,
        env={**os.environ, **env},
    )
    return done.stdout.strip()


def _oracle_patch_id(repo, sha, *show_args):
    # Bytes in and out: a patch with a non-UTF-8 line must reach `git patch-id` unchanged.
    shown = subprocess.run(
        ["git", "-C", str(repo), "show", *show_args, sha], check=True, capture_output=True
    ).stdout
    done = subprocess.run(
        ["git", "-C", str(repo), "patch-id", "--stable"],
        input=shown,
        check=True,
        capture_output=True,
    )
    return done.stdout.split()[0].decode("ascii")


@pytest.fixture
def repo(tmp_path, monkeypatch):
    for name, value in {
        "GIT_AUTHOR_NAME": "t",
        "GIT_AUTHOR_EMAIL": "t@example.invalid",
        "GIT_COMMITTER_NAME": "t",
        "GIT_COMMITTER_EMAIL": "t@example.invalid",
        "GIT_CONFIG_GLOBAL": os.devnull,
        "GIT_CONFIG_SYSTEM": os.devnull,
    }.items():
        monkeypatch.setenv(name, value)
    path = tmp_path / "repo"
    path.mkdir()
    _git(path, "init", "-q", "-b", "main")
    (path / "a.txt").write_text("one\n")
    _git(path, "add", "a.txt")
    _git(path, "commit", "-q", "-m", "one")
    (path / "a.txt").write_text("one\ntwo\n")
    _git(path, "commit", "-q", "-a", "-m", "two")
    monkeypatch.setenv("CODESCOUT_PROJECT", str(path))
    return path


def test_git_patch_id_equals_git_patch_id_stable(module, repo):
    sha = _git(repo, "rev-parse", "HEAD")
    full, patch_id = module.git.patch_id(sha)
    assert full == sha
    assert len(full) == 40 and len(patch_id) == 40
    assert patch_id == _oracle_patch_id(repo, sha)


def test_git_patch_id_resolves_a_short_sha_and_a_revision(module, repo):
    sha = _git(repo, "rev-parse", "HEAD")
    by_short = module.git.patch_id(sha[:8])
    assert by_short == module.git.patch_id("HEAD")
    assert by_short[0] == sha


def test_git_patch_id_is_the_same_for_the_same_patch_on_another_commit(module, repo):
    second = _git(repo, "rev-parse", "HEAD")
    _git(repo, "checkout", "-q", "-b", "side", "HEAD~1")
    _git(repo, "cherry-pick", second, GIT_COMMITTER_DATE="2001-01-01T00:00:00Z")
    copy = _git(repo, "rev-parse", "HEAD")
    assert copy != second
    assert module.git.patch_id(copy)[1] == module.git.patch_id(second)[1]


def test_git_patch_id_raises_for_an_unknown_sha(module, repo):
    with pytest.raises(module.CodescoutError) as caught:
        module.git.patch_id("deadbeef" * 5)
    assert "deadbeef" in str(caught.value)


def test_git_patch_id_raises_for_a_merge_commit_that_carries_no_patch(module, repo):
    _git(repo, "checkout", "-q", "-b", "side", "HEAD~1")
    (repo / "b.txt").write_text("b\n")
    _git(repo, "add", "b.txt")
    _git(repo, "commit", "-q", "-m", "side")
    _git(repo, "checkout", "-q", "main")
    _git(repo, "merge", "-q", "--no-ff", "-m", "merge", "side")
    merge = _git(repo, "rev-parse", "HEAD")
    with pytest.raises(module.CodescoutError) as caught:
        module.git.patch_id(merge)
    assert "no patch-id" in str(caught.value)
    assert merge[:12] in str(caught.value)


def test_git_patch_id_refuses_an_argument_that_looks_like_an_option(module, repo):
    for argument in ("--help", "-p", "--output=/dev/null"):
        with pytest.raises(module.CodescoutError) as caught:
            module.git.patch_id(argument)
        assert argument in str(caught.value)


def test_git_branch_names_the_branch_and_refuses_a_detached_head(module, repo):
    assert module.git.branch() == "main"
    _git(repo, "checkout", "-q", "--detach")
    with pytest.raises(module.CodescoutError) as caught:
        module.git.branch()
    assert "detached" in str(caught.value)


def test_git_patch_id_of_a_commit_with_non_utf8_bytes_equals_gits(module, repo):
    # A text-mode read with `errors="replace"` turns the byte below into U+FFFD and sums another
    # patch: the id would be wrong with no error.
    (repo / "latin.txt").write_bytes(b"caf\xe9\n")
    _git(repo, "add", "latin.txt")
    _git(repo, "commit", "-q", "-m", "latin-1")
    sha = _git(repo, "rev-parse", "HEAD")
    assert module.git.patch_id(sha)[1] == _oracle_patch_id(repo, sha)


def test_git_patch_id_ignores_the_diff_and_color_settings_of_the_user(
    module, repo, tmp_path, monkeypatch
):
    sha = _git(repo, "rev-parse", "HEAD")
    baseline = module.git.patch_id(sha)
    # Without the guard, a diff setting changes the sum and nothing says so.
    assert _oracle_patch_id(repo, sha, "--no-prefix") != baseline[1]
    _git(repo, "config", "diff.noprefix", "true")
    _git(repo, "config", "diff.mnemonicPrefix", "true")
    _git(repo, "config", "color.ui", "always")
    user_config = tmp_path / "gitconfig"
    user_config.write_text("[diff]\n\tnoprefix = true\n[color]\n\tui = always\n")
    monkeypatch.setenv("GIT_CONFIG_GLOBAL", str(user_config))
    assert module.git.patch_id(sha) == baseline
