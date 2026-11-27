"""Tests for the `import` verb of the `bugs` box.

The verb is loaded by path, with a fake `codescout` module in `sys.modules`: no test runs a real
binary or touches the real ledger. The legacy bug files are real files in `tmp_path`, because the
verb reads them.
"""
import importlib.util
import io
import re
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parent.parent / "import.py"
# The repository root: the nearest folder above this test that holds `Cargo.toml`, at any depth.
REPO = next((p for p in Path(__file__).resolve().parents if (p / "Cargo.toml").is_file()), None)
assert REPO is not None, f"no folder above {__file__} holds Cargo.toml"
HELPER_PATH = REPO / "src" / "cli" / "py" / "codescout.py"
BOX_DIR = "docs/boxes/quality/bugs"
REFUSAL = "NOT DONE — "

LEGACY = """---
id: 273ad508f18451e8
kind: bug
status: open
title: '`memory(action="delete")` answers ok, and it''s wrong'
owners:
- marius
tags:
- cluster/selector-narrower-than-its-population
opened: 2026-11-19
severity: medium
unverified: 'Not established: the dashboard path.'
related:
- 2026-11-01-other-bug
---

# BUG: `memory(action="delete")` answers ok, and it's wrong

## Summary

The delete answers ok.

## Class fit

The delete resolves the topic through the write target only, a path narrower than the population.

## Symptom (Effect)

- `list` still returns the topic.
"""


class FakeCodescout(types.ModuleType):
    """A stand-in for the helper module: records every call and answers from queued rows."""

    class CodescoutError(Exception):
        pass

    def __init__(self):
        super().__init__("codescout")
        self.finds = []
        self.creates = []
        self.rows = []
        self.create_result = {"key": "2026-11-22-a-bug", "id": "x", "abs_path": "/x"}
        fake = self

        class Doc:
            def find_iter(self, *, page=200, **filters):
                fake.finds.append(filters)
                return iter(fake.rows)

            def create(self, **args):
                fake.creates.append(args)
                return fake.create_result

        class Box:
            def key(self):
                return "bugs"

            def dir(self):
                return BOX_DIR

        self.doc = Doc()
        self.box = Box()


@pytest.fixture
def world(monkeypatch):
    fake = FakeCodescout()
    spec = importlib.util.spec_from_file_location("codescout_helper_under_test", HELPER_PATH)
    helper = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(helper)
    fake.read_input = helper.read_input
    fake.InputError = helper.InputError
    monkeypatch.setitem(sys.modules, "codescout", fake)
    spec = importlib.util.spec_from_file_location("bugs_import_under_test", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    fake.verb = module
    return fake


def run(world, monkeypatch, capsys, path):
    monkeypatch.setattr(sys, "argv", ["import.py", str(path)])
    monkeypatch.setattr(sys, "stdin", io.StringIO(""))
    code = world.verb.main()
    return code, capsys.readouterr().out


def legacy(tmp_path, text=LEGACY, name="2026-11-19-a-bug.md"):
    path = tmp_path / name
    path.write_text(text, encoding="utf-8")
    return path


def test_it_files_the_bug_through_the_door_and_prints_the_key(world, monkeypatch, capsys, tmp_path):
    code, out = run(world, monkeypatch, capsys, legacy(tmp_path))
    assert (code, out) == (0, "2026-11-22-a-bug\n")
    [create] = world.creates
    assert create["collection"] == "bugs" and create["kind"] == "bug"
    assert create["title"] == "`memory(action=\"delete\")` answers ok, and it's wrong"
    assert create["status"] == "open"
    assert create["extra"] == {
        "severity": "medium",
        "unverified": "Not established: the dashboard path.",
        "related": ["2026-11-01-other-bug"],
    }


def test_the_body_loses_the_class_fit_and_the_bug_heading_and_keeps_the_rest(
    world, monkeypatch, capsys, tmp_path
):
    run(world, monkeypatch, capsys, legacy(tmp_path))
    body = world.creates[0]["body"]
    assert "Class fit" not in body and "narrower than the population" not in body
    assert "# BUG:" not in body
    assert body.startswith("## Summary\n\nThe delete answers ok.")
    assert "## Symptom (Effect)\n\n- `list` still returns the topic." in body


def test_the_cluster_tag_and_the_owner_do_not_travel(world, monkeypatch, capsys, tmp_path):
    run(world, monkeypatch, capsys, legacy(tmp_path))
    assert "tags" not in world.creates[0]["extra"] and "owners" not in world.creates[0]["extra"]


def test_the_status_of_the_legacy_file_goes_through(world, monkeypatch, capsys, tmp_path):
    run(world, monkeypatch, capsys, legacy(tmp_path, LEGACY.replace("status: open", "status: zombie")))
    assert world.creates[0]["status"] == "zombie"


def test_a_file_that_is_not_a_bug_is_refused(world, monkeypatch, capsys, tmp_path):
    code, out = run(world, monkeypatch, capsys, legacy(tmp_path, LEGACY.replace("kind: bug", "kind: spec")))
    assert code == 2 and out.startswith(REFUSAL) and "kind: bug" in out
    assert world.creates == []


def test_a_missing_file_is_refused(world, monkeypatch, capsys, tmp_path):
    code, out = run(world, monkeypatch, capsys, tmp_path / "nope.md")
    assert code == 2 and out.startswith(REFUSAL + "cannot read")
    assert world.creates == []


def test_rows_named_by_rel_path_and_key_are_read(world, monkeypatch, capsys, tmp_path):
    # On an opted-in checkout `find` names a row by `rel_path` and `key` and may carry no
    # `abs_path` or `id` (E4c-2): the readme is still not an entry, and an equal title is still
    # refused naming the row's path.
    title = "`memory(action=\"delete\")` answers OK and it's wrong!"
    world.rows = [{"title": title, "rel_path": f"{BOX_DIR}/readme.md", "key": None}]
    code, out = run(world, monkeypatch, capsys, legacy(tmp_path))
    assert code == 0 and len(world.creates) == 1, out
    world.creates.clear()
    world.rows = [{"title": title, "rel_path": f"{BOX_DIR}/2026-11-18-a.md", "key": "2026-11-18-a"}]
    code, out = run(world, monkeypatch, capsys, legacy(tmp_path))
    assert code == 2 and f"{BOX_DIR}/2026-11-18-a.md" in out, out
    assert world.creates == []


def test_a_title_a_live_entry_already_has_is_refused(world, monkeypatch, capsys, tmp_path):
    world.rows = [{"title": "`memory(action=\"delete\")` answers OK and it's wrong!", "abs_path": "/x/a.md"}]
    code, out = run(world, monkeypatch, capsys, legacy(tmp_path))
    assert code == 2 and out.startswith(REFUSAL + "a live entry already has this title")
    assert world.creates == []
    assert world.finds == [{"filter": {"rel_path": {"contains": BOX_DIR + "/"}}}]


def test_frontmatter_the_verb_cannot_read_is_refused_not_guessed(world, monkeypatch, capsys, tmp_path):
    folded = LEGACY.replace("unverified: 'Not established: the dashboard path.'", "unverified: >\n  Not established.")
    code, out = run(world, monkeypatch, capsys, legacy(tmp_path, folded))
    assert code == 2 and out.startswith(REFUSAL) and "unverified" in out
    assert world.creates == []


def test_a_bug_prefix_on_the_title_does_not_travel(world, monkeypatch, capsys, tmp_path):
    run(world, monkeypatch, capsys, legacy(tmp_path, LEGACY.replace("title: '`memory", "title: 'BUG: `memory")))
    assert world.creates[0]["title"] == "`memory(action=\"delete\")` answers ok, and it's wrong"


def test_a_file_without_a_title_line_takes_the_title_from_its_heading(world, monkeypatch, capsys, tmp_path):
    untitled = re.sub(r"(?m)^title: .*\n", "", LEGACY)
    code, _ = run(world, monkeypatch, capsys, legacy(tmp_path, untitled))
    assert code == 0
    assert world.creates[0]["title"] == "`memory(action=\"delete\")` answers ok, and it's wrong"


def test_a_file_with_neither_title_line_nor_heading_is_refused(world, monkeypatch, capsys, tmp_path):
    bare = re.sub(r"(?m)^title: .*\n", "", LEGACY).replace("# BUG: ", "## ")
    code, out = run(world, monkeypatch, capsys, legacy(tmp_path, bare))
    assert code == 2 and out == REFUSAL + "the file has no title\n"
    assert world.creates == []


def test_a_run_without_exactly_one_path_is_refused(world, monkeypatch, capsys):
    monkeypatch.setattr(sys, "argv", ["import.py"])
    monkeypatch.setattr(sys, "stdin", io.StringIO(""))
    code = world.verb.main()
    assert code == 2 and capsys.readouterr().out.startswith(REFUSAL)


# The verb names the collection it runs in, so one copy serves a `bugs` collection in any box.
def test_the_refusal_names_the_address_the_verb_runs_under(world, monkeypatch, capsys):
    monkeypatch.setattr(world.box, "key", lambda: "other/bugs")
    monkeypatch.setattr(sys, "argv", ["import.py"])
    monkeypatch.setattr(sys, "stdin", io.StringIO(""))
    code = world.verb.main()
    assert code == 2
    assert "codescout box other/bugs import <path>" in capsys.readouterr().out
