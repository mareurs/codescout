"""Tests for the `file` verb of the `albert-feedback` box.

The verb is loaded by path, with a fake `codescout` module in `sys.modules`: no test runs a real
binary or touches the real ledger. The fake `find_iter` hides archived rows unless the caller asks
for them, as the real `doc(find)` does, so a verb that asked for them would fail here.
"""
import importlib.util
import io
import json
import os
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parent.parent / "file.py"
# The repository root: the nearest folder above this test that holds `Cargo.toml`, at any depth.
REPO = next((p for p in Path(__file__).resolve().parents if (p / "Cargo.toml").is_file()), None)
assert REPO is not None, f"no folder above {__file__} holds Cargo.toml"
HELPER_PATH = REPO / "src" / "cli" / "py" / "codescout.py"
ROOT = "/home/dev/checkout"
BOX_DIR = "docs/boxes/quality/albert-feedback"
ADDRESS = "quality/albert-feedback"
REFUSAL = "NOT DONE — "


class FakeCodescout(types.ModuleType):
    """A stand-in for the helper module: records every call and answers from queued rows."""

    class CodescoutError(Exception):
        pass

    def __init__(self):
        super().__init__("codescout")
        self.finds = []
        self.creates = []
        self.box_rows = []
        self.bug_rows = []
        self.bugs_box_rows = []
        self.friction_rows = []
        self.create_result = {"key": "2026-11-18-a-finding", "id": "x", "abs_path": "/x"}
        self.fail_on = None
        fake = self

        class Doc:
            def find_iter(self, *, page=200, **filters):
                fake.finds.append(filters)
                if "semantic" in filters or "query" in filters:
                    raise AssertionError("the verb must not ask for a semantic search")
                text = json.dumps(filters)
                if fake.fail_on and fake.fail_on in text:
                    raise FakeCodescout.CodescoutError("find failed")
                if filters.get("kind") == "bug":
                    rows = fake.bug_rows
                elif "quality/bugs" in text:
                    rows = fake.bugs_box_rows
                elif "frictions" in text:
                    # A find names one folder; return only the rows that folder holds, so a
                    # search of the wrong folder finds nothing, as the real catalog does.
                    folder = filters["filter"]["rel_path"]["contains"]
                    rows = [r for r in fake.friction_rows if folder in r["abs_path"]]
                elif "albert-feedback" in text:
                    rows = fake.box_rows
                else:
                    raise AssertionError(f"unexpected find: {filters}")
                if not filters.get("include_archived"):
                    rows = [r for r in rows if r.get("status") != "archived"]
                return iter(rows)

            def create(self, **args):
                fake.creates.append(args)
                return fake.create_result

        class Box:
            # The real helper reads the address from the variable `codescout box` sets.
            def key(self):
                return os.environ["CODESCOUT_BOX_KEY"]

            def box(self):
                return self.key().partition("/")[0]

            def collection(self):
                return self.key().partition("/")[2]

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
    monkeypatch.setenv("CODESCOUT_PROJECT", ROOT)
    monkeypatch.setenv("CODESCOUT_BOX_KEY", ADDRESS)
    spec = importlib.util.spec_from_file_location("albert_feedback_file_under_test", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    fake.verb = module
    return fake


def good(**over):
    payload = {
        "entry_kind": "bug",
        "title": "Edit tool drops the final newline",
        "fields": {"severity": "med", "surface": "edit_file", "build": "abc1234"},
        "body": "**Did:** edit a file.\n\n**Got:** no newline.",
    }
    payload.update(over)
    return payload


def run(world, monkeypatch, capsys, payload, args=()):
    text = payload if isinstance(payload, str) else json.dumps(payload)
    monkeypatch.setattr(sys, "argv", ["file.py", *args])
    monkeypatch.setattr(sys, "stdin", io.StringIO(text))
    code = world.verb.main()
    out = capsys.readouterr().out
    return code, out


def row(title, path=None, status="open", rid="r"):
    return {
        "id": rid,
        "title": title,
        "status": status,
        "abs_path": f"{ROOT}/{path or 'docs/issues/' + rid + '.md'}",
    }


def test_the_module_docstring_first_line_is_the_box_description(world):
    first = world.verb.__doc__.splitlines()[0]
    assert first == "File one finding in the albert-feedback ledger, scrubbed and checked for duplicates."


def test_the_root_is_replaced(world, monkeypatch, capsys):
    payload = good(
        title=f"Tool fails in {ROOT}",
        fields={"severity": "low", "surface": f"{ROOT}/src", "build": "b"},
        body=f"Did it in {ROOT} and saw {ROOT}/src/a.rs fail.",
    )
    code, out = run(world, monkeypatch, capsys, payload)
    assert code == 0, out
    sent = world.creates[0]
    assert sent["title"] == "Tool fails in <project>"
    assert sent["extra"]["surface"] == "<project>/src"
    assert sent["body"] == "Did it in <project> and saw <project>/src/a.rs fail."
    assert ROOT not in json.dumps(sent)


def test_a_sibling_directory_that_only_starts_with_the_root_is_not_replaced(world, monkeypatch, capsys):
    code, out = run(world, monkeypatch, capsys, good(body=f"see {ROOT}.worktrees/x"))
    assert code == 2
    assert out.startswith(REFUSAL)
    assert f"{ROOT}.worktrees/x" in out
    assert world.creates == []


def test_another_absolute_path_is_refused_and_named(world, monkeypatch, capsys):
    body = "saw /home/someone/else/file.txt and /tmp/scratch/out.log here"
    code, out = run(world, monkeypatch, capsys, good(body=body))
    assert code == 2
    assert out.splitlines()[0].startswith(REFUSAL)
    assert "/home/someone/else/file.txt" in out
    assert "/tmp/scratch/out.log" in out
    assert world.creates == []


def test_a_users_path_and_a_windows_drive_path_are_refused_and_named(world, monkeypatch, capsys):
    code, out = run(world, monkeypatch, capsys, good(body="at /Users/x/proj and C:\\Users\\x\\proj"))
    assert code == 2
    assert out.startswith(REFUSAL)
    assert "/Users/x/proj" in out
    assert "C:\\Users\\x\\proj" in out
    assert world.creates == []


def test_a_path_in_the_title_or_a_field_is_refused(world, monkeypatch, capsys):
    code, out = run(world, monkeypatch, capsys, good(title="fails at /home/a/b"))
    assert code == 2 and "/home/a/b" in out
    fields = {"severity": "low", "surface": "/tmp/q", "build": "b"}
    code, out = run(world, monkeypatch, capsys, good(fields=fields))
    assert code == 2 and "/tmp/q" in out
    assert world.creates == []


def test_an_equal_title_is_refused(world, monkeypatch, capsys):
    world.box_rows = [row("Edit tool drops the final newline", path=f"{BOX_DIR}/2026-11-17-edit.md", rid="e1")]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 2
    assert out.splitlines()[0].startswith(REFUSAL)
    assert f"{BOX_DIR}/2026-11-17-edit.md" in out
    assert world.creates == []


def test_a_title_that_differs_only_in_case_and_punctuation_is_refused(world, monkeypatch, capsys):
    world.box_rows = [row("edit TOOL,  drops the final newline!", path=f"{BOX_DIR}/e.md", rid="e1")]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 2
    assert out.startswith(REFUSAL)
    assert world.creates == []


def test_an_archived_entry_with_an_equal_title_does_not_block(world, monkeypatch, capsys):
    world.box_rows = [row("Edit tool drops the final newline", path=f"{BOX_DIR}/e.md", status="archived")]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0, out
    assert len(world.creates) == 1
    for filters in world.finds:
        assert not filters.get("include_archived")


def test_the_readme_of_the_box_never_counts_as_an_entry(world, monkeypatch, capsys):
    world.box_rows = [row("Edit tool drops the final newline", path=f"{BOX_DIR}/readme.md", rid="readme")]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0, out


def test_candidates_are_capped_at_three(world, monkeypatch, capsys):
    world.bug_rows = [row(f"Edit tool drops the final newline variant {i}", rid=f"b{i}") for i in range(5)]
    world.friction_rows = [row("Edit tool newline friction", path="docs/boxes/quality/frictions/2026-11-11-f.md", rid="f")]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0, out
    lines = out.splitlines()
    assert lines[1] == "candidates:"
    assert len([l for l in lines[2:] if l.startswith("- ")]) == 3
def test_candidates_include_open_box_bugs(world, monkeypatch, capsys):
    world.bug_rows = [row("Edit tool drops the final newline", path="docs/issues/old.md", rid="old")]
    world.bugs_box_rows = [
        row(
            "Edit tool drops the final newline in a box bug",
            path="docs/boxes/quality/bugs/2026-11-02-edit.md",
            rid="new",
        )
    ]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0, out
    assert "- docs/issues/old.md: Edit tool drops the final newline" in out
    assert "- docs/boxes/quality/bugs/2026-11-02-edit.md: Edit tool drops the final newline in a box bug" in out


def test_candidates_include_zombie_and_landed_box_bugs(world, monkeypatch, capsys):
    title = "Edit tool drops the final newline"
    world.bugs_box_rows = [
        row(title, path="docs/boxes/quality/bugs/2026-11-02-zombie.md", status="zombie", rid="z"),
        row(title, path="docs/boxes/quality/bugs/2026-11-03-landed.md", status="landed", rid="l"),
    ]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0, out
    assert "- docs/boxes/quality/bugs/2026-11-02-zombie.md:" in out
    assert "- docs/boxes/quality/bugs/2026-11-03-landed.md:" in out

def test_candidates_leave_out_terminal_box_bugs_and_the_box_readme(world, monkeypatch, capsys):
    title = "Edit tool drops the final newline"
    world.bugs_box_rows = [
        row(title, path="docs/boxes/quality/bugs/2026-11-02-fixed.md", status="fixed", rid="f"),
        row(title, path="docs/boxes/quality/bugs/readme.md", status="active", rid="r"),
    ]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0, out
    assert out.splitlines() == ["2026-11-18-a-finding", "candidates: none"]


def test_candidates_over_legacy_bugs_box_bugs_and_frictions_are_capped_at_three(world, monkeypatch, capsys):
    world.bug_rows = [row("Edit tool drops the final newline legacy", rid="b1")]
    world.bugs_box_rows = [
        row(f"Edit tool drops the final newline box {i}", path=f"docs/boxes/quality/bugs/2026-11-02-v{i}.md", rid=f"x{i}")
        for i in range(2)
    ]
    world.friction_rows = [row("Edit tool newline friction", path="docs/boxes/quality/frictions/2026-11-11-f.md", rid="f")]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0, out
    assert len([l for l in out.splitlines() if l.startswith("- ")]) == 3, out


def test_candidates_are_best_first_and_name_a_path_and_a_title(world, monkeypatch, capsys):
    world.bug_rows = [
        row("Unrelated crash", path="docs/issues/u.md", rid="u"),
        row("Edit tool drops the final newline", path="docs/issues/best.md", rid="best"),
        row("Edit newline", path="docs/issues/mid.md", rid="mid"),
    ]
    code, out = run(world, monkeypatch, capsys, good())
    lines = out.splitlines()
    assert lines[2] == "- docs/issues/best.md: Edit tool drops the final newline"
    assert lines[3] == "- docs/issues/mid.md: Edit newline"
    assert "Unrelated crash" not in out


def test_no_match_prints_candidates_none(world, monkeypatch, capsys):
    world.bug_rows = [row("Something else entirely", rid="z")]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0
    assert out.splitlines() == ["2026-11-18-a-finding", "candidates: none"]


def test_the_search_asks_for_open_bugs_and_the_frictions_without_a_semantic_filter(world, monkeypatch, capsys):
    run(world, monkeypatch, capsys, good())
    bug = [f for f in world.finds if f.get("kind") == "bug"]
    assert len(bug) == 1
    assert set(bug[0]["filter"]["status"]["in"]) == {"open", "taken", "investigating", "landed", "zombie"}
    assert any("docs/boxes/quality/frictions" in json.dumps(f) for f in world.finds)
    assert not any("docs/trackers/frictions/" in json.dumps(f) for f in world.finds)


def test_the_status_is_passed_through_and_never_chosen(world, monkeypatch, capsys):
    world.bug_rows = [row("Edit tool drops the final newline", rid="dup")]
    run(world, monkeypatch, capsys, good())
    assert "status" not in world.creates[0]
    run(world, monkeypatch, capsys, good(status="known"))
    assert world.creates[1]["status"] == "known"
    run(world, monkeypatch, capsys, good(status="wontfix"))
    assert world.creates[2]["status"] == "wontfix"


def test_no_closed_field_is_sent(world, monkeypatch, capsys):
    run(world, monkeypatch, capsys, good(status="fixed"))
    sent = world.creates[0]
    assert "closed" not in sent
    assert "closed" not in sent["extra"]


def test_the_entry_is_created_through_the_door_in_the_right_shape(world, monkeypatch, capsys):
    run(world, monkeypatch, capsys, good())
    sent = world.creates[0]
    assert sent["collection"] == ADDRESS
    assert sent["kind"] == "bug"
    assert sent["extra"] == {"severity": "med", "surface": "edit_file", "build": "abc1234"}
    assert sent["body"].startswith("**Did:**")


# The verb files into the collection it runs in: the address `codescout box` gives it, so one copy
# of the verb serves an `albert-feedback` collection in any box.
def test_file_files_in_the_box_it_runs_in(world, monkeypatch, capsys):
    monkeypatch.setenv("CODESCOUT_BOX_KEY", "other/albert-feedback")
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0, out
    assert world.creates[0]["collection"] == "other/albert-feedback"


def test_the_first_output_line_is_the_key(world, monkeypatch, capsys):
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0
    assert out.splitlines()[0] == "2026-11-18-a-finding"


@pytest.mark.parametrize(
    "text, reason",
    [
        ("not json at all", "JSON"),
        ("[1, 2]", "object"),
        (json.dumps({"title": "t", "body": "b"}), "entry_kind"),
        (json.dumps({"entry_kind": "bug", "body": "b"}), "title"),
        (json.dumps({"entry_kind": "bug", "title": "t"}), "body"),
        (json.dumps({"entry_kind": "bug", "title": "t", "body": "b", "fields": "x"}), "fields"),
    ],
)
def test_a_bad_input_is_a_refusal_with_a_reason(world, monkeypatch, capsys, text, reason):
    code, out = run(world, monkeypatch, capsys, text)
    assert code == 2
    assert out.splitlines()[0].startswith(REFUSAL)
    assert reason in out.splitlines()[0]
    assert world.creates == []


@pytest.mark.parametrize(
    "fields, missing",
    [
        ({}, "severity"),
        ({"surface": "s", "build": "b"}, "severity"),
        ({"severity": "low", "build": "b"}, "surface"),
        ({"severity": "low", "surface": "s"}, "build"),
        ({"severity": "low", "surface": "  ", "build": "b"}, "surface"),
        ({"severity": "low", "surface": "s", "build": 7}, "build"),
        ({"surface": "", "build": ""}, "severity"),
    ],
)
def test_a_missing_or_empty_field_is_refused_in_order(world, monkeypatch, capsys, fields, missing):
    code, out = run(world, monkeypatch, capsys, good(fields=fields))
    assert code == 2
    assert out.splitlines()[0] == f"{REFUSAL}`fields.{missing}` is missing or empty; it must be a non-empty string"
    assert world.creates == []


def test_a_missing_fields_object_is_the_severity_refusal(world, monkeypatch, capsys):
    payload = good()
    del payload["fields"]
    code, out = run(world, monkeypatch, capsys, payload)
    assert code == 2
    assert out.splitlines()[0] == f"{REFUSAL}`fields.severity` is missing or empty; it must be a non-empty string"
    assert world.creates == []


def test_a_path_outside_every_root_is_never_returned_by_relative(world):
    outside = {"id": "main-bug", "abs_path": "/home/other/main/docs/issues/main-bug.md"}
    assert world.verb.relative(outside) == "main-bug"
    assert world.verb.relative({"abs_path": "/home/other/x.md"}) == "?"
    assert world.verb.relative({"id": "r", "abs_path": f"{ROOT}/docs/a.md"}) == "docs/a.md"


def test_an_outside_readme_row_is_still_not_an_entry(world):
    assert not world.verb.is_entry({"id": "r", "abs_path": "/home/other/main/box/readme.md"})
    assert world.verb.is_entry({"id": "r", "abs_path": "/home/other/main/box/a.md"})


def test_a_candidate_outside_the_roots_is_named_by_its_id_not_its_path(world, monkeypatch, capsys):
    world.bug_rows = [
        {"id": "main-bug", "title": "Edit tool drops the final newline", "status": "open",
         "abs_path": "/home/other/main/docs/issues/main-bug.md"}
    ]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0, out
    assert "/home/other" not in out
    assert "- main-bug: Edit tool drops the final newline" in out.splitlines()
def test_box_scripts_find_by_rel_path_and_by_key(world, monkeypatch, capsys):
    # A derived row names its file in `rel_path` (git-root-relative) and may carry no `abs_path`.
    assert world.verb.relative({"id": "r", "rel_path": "docs/issues/a.md", "key": "a"}) == "docs/issues/a.md"
    # `rel_path` wins over an `abs_path` that lies outside the roots, as it names the checkout's file.
    assert world.verb.relative(
        {"id": "r", "rel_path": "docs/a.md", "abs_path": "/home/other/docs/a.md"}
    ) == "docs/a.md"
    # An item of another repository (umbrella and all scopes name it in `repo`) has a `rel_path`
    # relative to that repository: it is not a path of this checkout, so the old rule applies.
    other = {"id": "o1", "repo": "sibling", "rel_path": "docs/a.md", "abs_path": "/home/other/docs/a.md"}
    assert world.verb.relative(other) == "o1"
    inside = {"id": "o2", "repo": "sibling", "rel_path": "docs/a.md", "abs_path": f"{ROOT}/docs/b.md"}
    assert world.verb.relative(inside) == "docs/b.md"
    # The readme is not an entry by `rel_path` alone.
    assert not world.verb.is_entry({"id": "r", "rel_path": f"{BOX_DIR}/readme.md", "key": None})
    assert world.verb.is_entry({"id": "r", "rel_path": f"{BOX_DIR}/a.md", "key": "a"})
    # A duplicate is refused naming the `rel_path`; the new entry's key is printed.
    world.box_rows = [
        {"id": "e1", "title": "Edit tool drops the final newline", "status": "open",
         "rel_path": f"{BOX_DIR}/2026-11-17-edit.md", "key": "2026-11-17-edit"}
    ]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 2 and f"{BOX_DIR}/2026-11-17-edit.md" in out, out
    world.box_rows = []
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0 and out.splitlines()[0] == "2026-11-18-a-finding", out


def test_box_scripts_survive_a_null_key(world, monkeypatch, capsys):
    # A row whose file name gives no key has `key: null`; the scans do not read it and the answer
    # of `create` with a null key is a refusal, not a print.
    world.bug_rows = [
        {"id": "b1", "title": "Edit tool newline", "status": "open", "rel_path": "docs/issues/b1.md", "key": None}
    ]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0, out
    assert "- docs/issues/b1.md: Edit tool newline" in out.splitlines()
    world.create_result = {"key": None, "id": "x", "rel_path": f"{BOX_DIR}/b.md"}
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 2 and out.startswith(REFUSAL + "the entry was created but the answer names no key"), out



def test_a_failed_call_is_a_refusal_not_a_traceback(world, monkeypatch, capsys):
    def boom(**args):
        raise world.CodescoutError("the door said no")

    world.doc.create = boom
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 2
    assert out.splitlines()[0].startswith(REFUSAL)
    assert "the door said no" in out


def test_a_https_link_is_not_a_windows_drive_path(world, monkeypatch, capsys):
    link = "see https://github.com/foo/bar/issues/1 and http://localhost:8080/x"
    fields = {"severity": "low", "surface": "docs at https://example.com/a", "build": "b"}
    code, out = run(world, monkeypatch, capsys, good(title="Docs https://example.com/t", fields=fields, body=link))
    assert code == 0, out
    assert world.creates[0]["body"] == link
    assert world.creates[0]["title"] == "Docs https://example.com/t"


def test_a_home_path_inside_a_url_is_a_url_path_but_a_file_url_is_local(world, monkeypatch, capsys):
    code, out = run(world, monkeypatch, capsys, good(body="see https://example.com/home/x/y"))
    assert code == 0, out
    code, out = run(world, monkeypatch, capsys, good(body="open file:///home/someone/x.txt"))
    assert code == 2
    assert "/home/someone/x.txt" in out
    assert "s://" not in out


def test_a_windows_drive_path_with_forward_slashes_is_refused_and_named(world, monkeypatch, capsys):
    code, out = run(world, monkeypatch, capsys, good(body="at C:/Users/x/p and D:\\data"))
    assert code == 2
    assert "C:/Users/x/p" in out
    assert "D:\\data" in out


def test_a_failed_duplicate_search_is_a_refusal_not_a_traceback(world, monkeypatch, capsys):
    world.fail_on = "albert-feedback"
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 2
    assert out.splitlines()[0].startswith(REFUSAL)
    assert "find failed" in out
    assert world.creates == []


@pytest.mark.parametrize("failing", ["bug", "frictions"])
def test_a_failed_candidate_search_is_a_refusal_not_a_traceback(world, monkeypatch, capsys, failing):
    world.fail_on = failing
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 2
    assert out.splitlines()[0].startswith(REFUSAL)
    assert "find failed" in out


def test_an_unreadable_stdin_is_a_refusal_not_a_traceback(world, monkeypatch, capsys):
    class Broken:
        def read(self):
            raise UnicodeDecodeError("utf-8", b"\xff", 0, 1, "invalid start byte")

    monkeypatch.setattr(sys, "argv", ["file.py"])
    monkeypatch.setattr(sys, "stdin", Broken())
    code = world.verb.main()
    out = capsys.readouterr().out
    assert code == 2
    assert out.startswith(REFUSAL)


MARKDOWN = "**Did:** a tab\there, a regex \\d+\\n\\t, and a CRLF\r\nline, with é.\n"


def test_albert_feedback_file_takes_the_body_raw_from_stdin_with_text(world, monkeypatch, capsys):
    head = json.dumps({k: v for k, v in good().items() if k != "body"})
    monkeypatch.setattr(sys, "argv", ["file.py", head, "--text", "body", "-"])
    raw = io.BytesIO(MARKDOWN.encode("utf-8"))
    monkeypatch.setattr(sys, "stdin", io.TextIOWrapper(raw, encoding="utf-8"))
    code = world.verb.main()
    out = capsys.readouterr().out
    assert code == 0, out
    assert out.splitlines()[0] == "2026-11-18-a-finding"
    assert world.creates[0]["body"].encode("utf-8") == MARKDOWN.encode("utf-8")


def test_albert_feedback_file_refuses_a_mis_escaped_body(world, monkeypatch, capsys):
    text = (
        '{"entry_kind": "bug", "title": "t", "body": "see C:\\temp\\new", '
        '"fields": {"severity": "low", "surface": "s", "build": "b"}}'
    )
    code, out = run(world, monkeypatch, capsys, text)
    assert code == 2
    assert out.splitlines()[0].startswith(REFUSAL)
    assert "/body" in out and "--text body -" in out
    assert world.creates == []


def test_albert_feedback_file_refuses_an_unexpected_argument(world, monkeypatch, capsys):
    head = json.dumps(good())
    code, out = run(world, monkeypatch, capsys, "", args=(head, "--encode"))
    assert code == 2
    assert out.splitlines()[0].startswith(REFUSAL + "unexpected argument(s): --encode")
    assert world.creates == []


def test_the_readme_row_among_the_frictions_is_ignored(world, monkeypatch, capsys):
    world.friction_rows = [
        row("Edit tool drops the final newline", path="docs/boxes/quality/frictions/readme.md", rid="r"),
    ]
    code, out = run(world, monkeypatch, capsys, good())
    assert out.splitlines() == ["2026-11-18-a-finding", "candidates: none"]


def test_an_evidence_file_in_the_old_folder_is_not_a_candidate(world, monkeypatch, capsys):
    # The migration ran: docs/trackers/frictions/ holds evidence files, not entries, and the
    # entries are in the collection. A hit on an evidence file would list a friction twice.
    world.friction_rows = [
        row("Evidence — edit tool drops the final newline", path="docs/trackers/frictions/edit-newline.md", rid="f"),
    ]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0, out
    assert out.splitlines() == ["2026-11-18-a-finding", "candidates: none"]


def test_a_friction_in_the_migrated_folder_is_a_candidate(world, monkeypatch, capsys):
    world.friction_rows = [
        row("Edit tool drops the final newline", path="docs/boxes/quality/frictions/2026-11-11-f.md", rid="f"),
    ]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0, out
    assert out.splitlines()[1:] == [
        "candidates:",
        "- [[2026-11-11-f]]: Edit tool drops the final newline",
    ]
def test_a_bug_candidate_is_still_named_by_its_path(world, monkeypatch, capsys):
    # The readme rule: a bug is cited by its file, a friction by its entry key.
    world.bug_rows = [
        row("Edit tool drops the final newline", path="docs/issues/2026-11-01-x.md", rid="b"),
    ]
    code, out = run(world, monkeypatch, capsys, good())
    assert code == 0, out
    assert out.splitlines()[1:] == [
        "candidates:",
        "- docs/issues/2026-11-01-x.md: Edit tool drops the final newline",
    ]


