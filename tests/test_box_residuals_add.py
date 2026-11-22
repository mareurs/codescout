"""Tests for the `add` verb of the `residuals` box.

The verb is loaded by path, with a fake `codescout` module in `sys.modules`: no test runs a real
binary or touches the real stream. The fake `find_iter` hides archived rows unless the caller asks
for them, as the real `doc(find)` does, so a verb that asked for them would fail here.
"""
import importlib.util
import io
import json
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = (
    Path(__file__).resolve().parents[1] / ".codescout" / "scripts" / "residuals" / "add.py"
)
HELPER_PATH = Path(__file__).resolve().parents[1] / "src" / "cli" / "py" / "codescout.py"
BOX_DIR = "docs/trackers/streams/residuals"
REFUSAL = "NOT DONE — "


class FakeCodescout(types.ModuleType):
    """A stand-in for the helper module: records every call and answers from queued rows."""

    class CodescoutError(Exception):
        pass

    def __init__(self):
        super().__init__("codescout")
        self.finds = []
        self.creates = []
        self.rows = []
        self.create_result = {"key": "2026-11-18-a-residual", "id": "x", "abs_path": "/x"}
        self.create_error = None
        fake = self

        class Doc:
            def find_iter(self, *, page=200, **filters):
                fake.finds.append(filters)
                rows = fake.rows
                if not filters.get("include_archived"):
                    rows = [r for r in rows if r.get("status") != "archived"]
                return iter(rows)

            def create(self, **args):
                if fake.create_error:
                    raise fake.create_error
                fake.creates.append(args)
                return fake.create_result

        class Box:
            def key(self):
                return "residuals"

            def dir(self):
                return BOX_DIR

        self.doc = Doc()
        self.box = Box()


@pytest.fixture
def world(monkeypatch):
    fake = FakeCodescout()
    # The input reading is the real helper's: the verb must read its input the way a box verb does.
    spec = importlib.util.spec_from_file_location("codescout_helper_under_test", HELPER_PATH)
    helper = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(helper)
    fake.read_input = helper.read_input
    fake.InputError = helper.InputError
    monkeypatch.setitem(sys.modules, "codescout", fake)
    spec = importlib.util.spec_from_file_location("residuals_add_under_test", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    fake.verb = module
    return fake


def run(world, monkeypatch, capsys, payload, args=()):
    text = payload if isinstance(payload, str) else json.dumps(payload)
    monkeypatch.setattr(sys, "argv", ["add.py", *args])
    monkeypatch.setattr(sys, "stdin", io.StringIO(text))
    code = world.verb.main()
    return code, capsys.readouterr().out


GOOD = {
    "entry_kind": "residual",
    "title": "The macOS path of the signal forwarding was never compiled",
    "body": "No darwin target here.",
}


def test_it_files_one_entry_through_the_door_and_prints_its_key(world, monkeypatch, capsys):
    payload = GOOD | {"fields": {"direction": "code-mode", "source": "docs/x.md"}}
    code, out = run(world, monkeypatch, capsys, payload)
    assert (code, out) == (0, "2026-11-18-a-residual\n")
    assert world.creates == [
        {
            "collection": "residuals",
            "kind": "residual",
            "title": GOOD["title"],
            "extra": {"direction": "code-mode", "source": "docs/x.md"},
            "body": "No darwin target here.",
        }
    ]


def test_a_status_goes_through_and_none_is_not_invented(world, monkeypatch, capsys):
    run(world, monkeypatch, capsys, GOOD | {"status": "blocked"})
    assert world.creates[0]["status"] == "blocked"
    world.creates.clear()
    run(world, monkeypatch, capsys, GOOD)
    assert "status" not in world.creates[0]


def test_a_live_entry_with_the_same_title_is_refused(world, monkeypatch, capsys):
    world.rows = [{"title": "THE macOS path of the signal forwarding, was never compiled!", "abs_path": "/x/a.md"}]
    code, out = run(world, monkeypatch, capsys, GOOD)
    assert code == 2 and out.startswith(REFUSAL + "a live entry already has this title")
    assert world.creates == []
    assert world.finds == [{"filter": {"rel_path": {"contains": BOX_DIR + "/"}}}]


def test_the_readme_of_the_stream_is_not_a_duplicate(world, monkeypatch, capsys):
    world.rows = [{"title": GOOD["title"], "abs_path": f"/x/{BOX_DIR}/readme.md"}]
    code, _ = run(world, monkeypatch, capsys, GOOD)
    assert code == 0 and len(world.creates) == 1
def test_box_scripts_find_by_rel_path_and_by_key(world, monkeypatch, capsys):
    # A derived row carries `rel_path` and `key` and may carry no `abs_path`: the readme is still
    # not an entry, an equal title is still refused naming the path, and the new entry's key is
    # printed from the `create` answer.
    world.rows = [{"title": GOOD["title"], "rel_path": f"{BOX_DIR}/readme.md", "key": None}]
    code, out = run(world, monkeypatch, capsys, GOOD)
    assert code == 0 and len(world.creates) == 1, out
    world.creates.clear()
    world.rows = [{"title": GOOD["title"], "rel_path": f"{BOX_DIR}/2026-11-18-a.md", "key": "2026-11-18-a"}]
    code, out = run(world, monkeypatch, capsys, GOOD)
    assert code == 2 and f"{BOX_DIR}/2026-11-18-a.md" in out, out
    assert world.creates == []
    world.rows = []
    world.create_result = {"key": "2026-11-19-new", "id": "x", "rel_path": f"{BOX_DIR}/2026-11-19-new.md"}
    assert run(world, monkeypatch, capsys, GOOD) == (0, "2026-11-19-new\n")


def test_box_scripts_survive_a_null_key(world, monkeypatch, capsys):
    # A row whose file name gives no key has `key: null`; neither the duplicate scan nor the
    # answer of `create` may crash on it. An answer whose key is null is a refusal, not a print.
    world.rows = [{"title": "Another title", "rel_path": f"{BOX_DIR}/a.md", "key": None, "id": "x"}]
    code, out = run(world, monkeypatch, capsys, GOOD)
    assert (code, len(world.creates)) == (0, 1), out
    world.create_result = {"key": None, "id": "x", "rel_path": f"{BOX_DIR}/b.md"}
    code, out = run(world, monkeypatch, capsys, GOOD)
    assert code == 2 and out.startswith(REFUSAL + "the entry was created but the answer names no key")


def test_an_archived_entry_with_the_same_title_does_not_block_a_new_one(world, monkeypatch, capsys):
    world.rows = [{"title": GOOD["title"], "abs_path": "/x/a.md", "status": "archived"}]
    code, _ = run(world, monkeypatch, capsys, GOOD)
    assert code == 0


@pytest.mark.parametrize(
    "payload",
    [
        "not json",
        "[1]",
        {"title": "t", "body": "b"},
        {"entry_kind": "residual", "title": " ", "body": "b"},
        {"entry_kind": "residual", "title": "t", "body": 3},
        {"entry_kind": "residual", "title": "t", "body": "b", "fields": []},
        {"entry_kind": "residual", "title": "t", "body": "b", "status": 5},
    ],
)
def test_input_that_breaks_the_contract_is_refused_and_nothing_is_filed(world, monkeypatch, capsys, payload):
    code, out = run(world, monkeypatch, capsys, payload)
    assert code == 2 and out.startswith(REFUSAL)
    assert world.creates == []


def test_a_failure_of_the_door_is_a_refusal_not_a_traceback(world, monkeypatch, capsys):
    world.create_error = FakeCodescout.CodescoutError("the collection is unknown")
    code, out = run(world, monkeypatch, capsys, GOOD)
    assert code == 2 and out.startswith(REFUSAL + "codescout failed: ")


def test_an_answer_without_a_key_is_a_refusal(world, monkeypatch, capsys):
    world.create_result = {"id": "x"}
    code, out = run(world, monkeypatch, capsys, GOOD)
    assert code == 2 and out.startswith(REFUSAL + "the entry was created but the answer names no key")


MARKDOWN = "# Why\n\nA tab\there, a path C:\\temp\\new, and a CRLF\r\nline, with é.\n"


def test_residuals_add_takes_the_body_raw_from_stdin_with_text(world, monkeypatch, capsys):
    head = json.dumps({k: v for k, v in GOOD.items() if k != "body"})
    monkeypatch.setattr(sys, "argv", ["add.py", head, "--text", "body", "-"])
    raw = io.BytesIO(MARKDOWN.encode("utf-8"))
    monkeypatch.setattr(sys, "stdin", io.TextIOWrapper(raw, encoding="utf-8"))
    code = world.verb.main()
    assert (code, capsys.readouterr().out) == (0, "2026-11-18-a-residual\n")
    assert world.creates[0]["body"].encode("utf-8") == MARKDOWN.encode("utf-8")
    assert world.creates[0]["title"] == GOOD["title"]


def test_residuals_add_refuses_a_mis_escaped_body(world, monkeypatch, capsys):
    text = '{"entry_kind": "residual", "title": "t", "body": "see C:\\temp\\new"}'
    code, out = run(world, monkeypatch, capsys, text)
    assert code == 2 and out.startswith(REFUSAL)
    assert "/body" in out and "--text body -" in out
    assert world.creates == []


def test_residuals_add_refuses_an_unexpected_argument(world, monkeypatch, capsys):
    head = json.dumps(GOOD)
    code, out = run(world, monkeypatch, capsys, "", args=(head, "--encode"))
    assert code == 2 and out.startswith(REFUSAL + "unexpected argument(s): --encode")
    assert world.creates == []
