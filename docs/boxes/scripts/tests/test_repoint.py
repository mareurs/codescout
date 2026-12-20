"""Tests for the root verb `repoint`: rewrite the citations of moved documents, in any box.

The verb is loaded by path, with a fake `codescout` module in `sys.modules`: no test runs a real
binary or touches the real catalog. The cited documents are real files in `tmp_path`, because the
verb reads them; the fake door records every `doc.update`.
"""
import importlib.util
import io
import json
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parent.parent / "repoint.py"
REPO = Path(__file__).resolve().parents[4]
assert (REPO / "Cargo.toml").is_file(), f"{REPO} is not the repository root (no Cargo.toml)"
HELPER_PATH = REPO / "src" / "cli" / "py" / "codescout.py"
REFUSAL = "NOT DONE — "

OLD = "docs/issues/2026-11-19-a-bug.md"
NEW = "docs/boxes/quality/bugs/2026-11-22-a-bug.md"
MOVES = {OLD: NEW}


class FakeCodescout(types.ModuleType):
    class CodescoutError(Exception):
        pass

    def __init__(self):
        super().__init__("codescout")
        self.rows = []
        self.updates = []
        fake = self

        class Doc:
            def find_iter(self, *, page=200, **filters):
                return iter(fake.rows)

            def update(self, **args):
                fake.updates.append(args)
                return {"id": args["id"], "updated": True}

        self.doc = Doc()


@pytest.fixture
def world(monkeypatch, tmp_path):
    fake = FakeCodescout()
    spec = importlib.util.spec_from_file_location("codescout_helper_under_test", HELPER_PATH)
    helper = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(helper)
    fake.read_input = helper.read_input
    fake.InputError = helper.InputError
    monkeypatch.setitem(sys.modules, "codescout", fake)
    spec = importlib.util.spec_from_file_location("repoint_under_test", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    fake.verb = module
    fake.dir = tmp_path
    return fake


def doc(world, name, body, front="kind: plan\nstatus: active\n"):
    path = world.dir / name
    path.write_text(f"---\n{front}---\n{body}", encoding="utf-8")
    row = {"id": "id-" + name, "abs_path": str(path)}
    world.rows.append(row)
    return path


def run(world, monkeypatch, capsys, payload):
    monkeypatch.setattr(sys, "argv", ["repoint.py", json.dumps(payload)])
    monkeypatch.setattr(sys, "stdin", io.StringIO(""))
    code = world.verb.main()
    return code, capsys.readouterr().out


def test_a_dry_run_reports_and_writes_nothing(world, monkeypatch, capsys):
    doc(world, "plan.md", f"See `{OLD}`.\n")
    code, out = run(world, monkeypatch, capsys, {"moves": MOVES})
    assert code == 0 and world.updates == []
    assert "plan.md" in out and "dry run" in out


def test_apply_rewrites_the_path_the_stem_and_the_id_in_the_body(world, monkeypatch, capsys):
    path = doc(world, "plan.md", f"Path `{OLD}`, key [[2026-11-19-a-bug]], id 273ad508f18451e8, abs /r/{OLD}.\n")
    code, out = run(
        world, monkeypatch, capsys,
        {"moves": MOVES, "ids": {"273ad508f18451e8": "c0db1c2d72f7e3ad"}, "apply": True},
    )
    assert code == 0
    [update] = world.updates
    assert update["id"] == "id-plan.md"
    assert update["patch"]["body"] == (
        f"Path `{NEW}`, key [[2026-11-22-a-bug]], id c0db1c2d72f7e3ad, abs /r/{NEW}.\n"
    )


def test_apply_says_how_many_documents_it_will_write_before_the_first_write(world, monkeypatch, capsys):
    doc(world, "a.md", f"See `{OLD}`.\n")
    doc(world, "b.md", f"And `{OLD}` and `{OLD}`.\n")
    code, out = run(world, monkeypatch, capsys, {"moves": MOVES, "apply": True})
    lines = out.splitlines()
    assert code == 0
    # A call killed half way leaves this line and the `rewrote` lines before it: the reader sees the
    # target and what was written (bug 2026-12-18-box-repoint-apply-with-many-skipped-documents).
    assert lines[0] == "writing 2 document(s), 3 citation(s)"
    assert [line.split(":")[0] for line in lines[1:3]] == ["rewrote a.md", "rewrote b.md"]


def test_a_dry_run_and_a_run_that_changes_nothing_print_no_writing_line(world, monkeypatch, capsys):
    doc(world, "a.md", f"See `{OLD}`.\n")
    _, out = run(world, monkeypatch, capsys, {"moves": MOVES})
    assert "writing" not in out
    world.rows.clear()
    doc(world, "c.md", "Cites nothing.\n")
    _, out = run(world, monkeypatch, capsys, {"moves": MOVES, "apply": True})
    assert "writing" not in out and "nothing to repoint" in out


def test_the_help_says_how_long_apply_can_take_and_that_a_rerun_is_safe(world):
    text = world.verb.__doc__
    assert "timeout_secs" in text and "30 s" in text and "safe to run again" in text


def test_the_frontmatter_is_never_rewritten_and_is_reported(world, monkeypatch, capsys):
    doc(world, "plan.md", "No citation here.\n", front=f"kind: plan\nrelated:\n- {OLD}\n")
    code, out = run(world, monkeypatch, capsys, {"moves": MOVES, "apply": True})
    assert code == 0 and world.updates == []
    assert "frontmatter" in out and "plan.md" in out


def test_a_longer_name_that_contains_an_old_stem_is_left_alone(world, monkeypatch, capsys):
    doc(world, "plan.md", "Other: [[2026-11-19-a-bug-with-a-longer-name]] and [[2026-11-19-a-bug]].\n")
    run(world, monkeypatch, capsys, {"moves": MOVES, "apply": True})
    assert world.updates[0]["patch"]["body"] == (
        "Other: [[2026-11-19-a-bug-with-a-longer-name]] and [[2026-11-22-a-bug]].\n"
    )


def test_a_rewrite_is_one_pass_so_a_to_b_and_b_to_c_do_not_chain(world, monkeypatch, capsys):
    doc(world, "plan.md", "[[one]] and [[two]]\n")
    run(world, monkeypatch, capsys, {"moves": {"docs/x/one.md": "docs/y/two.md", "docs/x/two.md": "docs/y/three.md"}, "apply": True})
    assert world.updates[0]["patch"]["body"] == "[[two]] and [[three]]\n"


def test_a_relative_link_to_an_old_stem_is_not_guessed_and_is_reported(world, monkeypatch, capsys):
    doc(world, "plan.md", "[a bug](../issues/2026-11-19-a-bug.md)\n")
    code, out = run(world, monkeypatch, capsys, {"moves": MOVES, "apply": True})
    assert code == 0 and world.updates == []
    assert "not rewritten" in out and "plan.md" in out


def test_a_document_named_in_skip_is_left_alone_and_reported(world, monkeypatch, capsys):
    skipped = doc(world, "busy.md", f"See {OLD}\n")
    doc(world, "plan.md", f"See {OLD}\n")
    code, out = run(world, monkeypatch, capsys, {"moves": MOVES, "apply": True, "skip": ["busy.md"]})
    assert code == 0
    assert [u["id"] for u in world.updates] == ["id-plan.md"]
    assert "skipped" in out and "busy.md" in out and str(skipped) in out


def test_a_row_named_by_rel_path_and_key_is_read_under_the_git_root(world, monkeypatch, capsys):
    # On an opted-in checkout `find` names a document by its git-root-relative `rel_path` and its
    # `key`, with no `abs_path` and no `id` (E4c-2). The project here is a subfolder of its git
    # repository: the file is read under the git root, not under the project, and the update names
    # the document by its key.
    (world.dir / ".git").mkdir()
    project = world.dir / "sub"
    project.mkdir()
    monkeypatch.setenv("CODESCOUT_PROJECT", str(project))
    path = world.dir / "docs" / "plan.md"
    path.parent.mkdir()
    path.write_text(f"---\nkind: plan\n---\nSee `{OLD}`.\n", encoding="utf-8")
    world.rows.append({"key": "plan", "rel_path": "docs/plan.md"})
    code, out = run(world, monkeypatch, capsys, {"moves": MOVES, "apply": True})
    assert code == 0, out
    assert "unreadable" not in out, out
    [update] = world.updates
    assert update["id"] == "plan"
    assert update["patch"]["body"] == f"See `{NEW}`.\n"


def test_skip_must_be_a_list_of_strings(world, monkeypatch, capsys):
    code, out = run(world, monkeypatch, capsys, {"moves": MOVES, "skip": "busy.md"})
    assert code == 2 and out.startswith(REFUSAL)


def test_a_document_without_frontmatter_is_reported_and_never_sent_to_the_door(world, monkeypatch, capsys):
    path = world.dir / "bare.md"
    path.write_text(f"No frontmatter. See {OLD}\n", encoding="utf-8")
    world.rows.append({"id": "id-bare", "abs_path": str(path)})
    code, out = run(world, monkeypatch, capsys, {"moves": MOVES, "apply": True})
    assert code == 0 and world.updates == []
    assert "no frontmatter" in out and "bare.md" in out


def test_a_document_that_cites_nothing_is_not_touched(world, monkeypatch, capsys):
    doc(world, "plan.md", "Nothing moved is named here.\n")
    code, out = run(world, monkeypatch, capsys, {"moves": MOVES, "apply": True})
    assert code == 0 and world.updates == [] and "nothing to repoint" in out


def test_an_unreadable_file_is_reported_and_the_run_goes_on(world, monkeypatch, capsys):
    world.rows.append({"id": "gone", "abs_path": str(world.dir / "gone.md")})
    doc(world, "plan.md", f"See {OLD}\n")
    code, out = run(world, monkeypatch, capsys, {"moves": MOVES, "apply": True})
    assert code == 0 and len(world.updates) == 1 and "gone.md" in out


@pytest.mark.parametrize(
    "payload",
    [
        {},
        {"moves": {}},
        {"moves": ["a"]},
        {"moves": {"a": 1}},
        {"moves": {"a": {}}},
        {"moves": {"a": {"bogus": "x"}}},
        {"moves": MOVES, "ids": ["x"]},
        {"moves": MOVES, "apply": "yes"},
    ],
)
def test_input_that_is_not_the_contract_is_refused(world, monkeypatch, capsys, payload):
    code, out = run(world, monkeypatch, capsys, payload)
    assert code == 2 and out.startswith(REFUSAL) and world.updates == []


def test_archived_documents_are_skipped_and_boxes_archive_is_not(world, monkeypatch, capsys):
    # 1. Under docs/issues/archive/: skipped before reading.
    arch_dir = world.dir / "docs" / "issues" / "archive"
    arch_dir.mkdir(parents=True)
    arch_file = arch_dir / "old.md"
    arch_file.write_text(f"---\nkind: issue\nstatus: fixed\n---\nSee `{OLD}`.\n", encoding="utf-8")
    world.rows.append({"id": "id-arch-dir", "abs_path": str(arch_file), "status": "fixed"})

    # 2. Frontmatter archived: line.
    doc(world, "in-place.md", f"See `{OLD}`.\n", front="kind: bug\nstatus: fixed\narchived: 2026-12-01\n")

    # 3. Row status archived.
    st_file = world.dir / "st-arch.md"
    st_file.write_text(f"---\nkind: issue\nstatus: archived\n---\nSee `{OLD}`.\n", encoding="utf-8")
    world.rows.append({"id": "id-st-arch", "abs_path": str(st_file), "status": "archived"})

    # 4. A box named `archive` under docs/boxes/ is NOT treated as an archive dir.
    box_arch = world.dir / "docs" / "boxes" / "archive" / "items"
    box_arch.mkdir(parents=True)
    box_file = box_arch / "live.md"
    box_file.write_text(f"---\nkind: entry\nstatus: open\n---\nSee `{OLD}`.\n", encoding="utf-8")
    world.rows.append({"id": "id-box-arch", "abs_path": str(box_file), "status": "open"})

    code, out = run(world, monkeypatch, capsys, {"moves": MOVES, "apply": True})
    assert code == 0, out
    assert [u["id"] for u in world.updates] == ["id-box-arch"]


def test_skip_matches_a_directory_on_segment_boundaries(world, monkeypatch, capsys):
    plans = world.dir / "docs" / "plans"
    plans.mkdir(parents=True)
    p1 = plans / "a.md"
    p1.write_text(f"---\nkind: plan\n---\nSee `{OLD}`.\n", encoding="utf-8")
    world.rows.append({"id": "id-p1", "abs_path": str(p1)})

    plans_v2 = world.dir / "docs" / "plans-v2"
    plans_v2.mkdir(parents=True)
    p2 = plans_v2 / "b.md"
    p2.write_text(f"---\nkind: plan\n---\nSee `{OLD}`.\n", encoding="utf-8")
    world.rows.append({"id": "id-p2", "abs_path": str(p2)})

    for skip_arg in (["docs/plans"], ["docs/plans/"]):
        world.updates.clear()
        code, out = run(world, monkeypatch, capsys, {"moves": MOVES, "apply": True, "skip": skip_arg})
        assert code == 0, out
        assert [u["id"] for u in world.updates] == ["id-p2"]
        assert "skipped" in out and "a.md" in out


def test_dry_run_previews_touched_lines_and_apply_stays_compact(world, monkeypatch, capsys):
    doc(world, "plan.md", f"Intro.\nHistory line citing `{OLD}`.\nFooter.\n")
    code, dry_out = run(world, monkeypatch, capsys, {"moves": MOVES})
    assert code == 0 and world.updates == []
    assert f"  L2: History line citing `{OLD}`." in dry_out

    code, apply_out = run(world, monkeypatch, capsys, {"moves": MOVES, "apply": True})
    assert code == 0
    assert "  L2:" not in apply_out


def test_split_ledger_rewrites_mapped_entries_and_flags_unmapped_ones(world, monkeypatch, capsys):
    old_tracker = "docs/trackers/windows-platform-support.md"
    notes_file = "docs/research/2026-11-25-windows-platform-support-notes.md"
    win38 = "docs/boxes/windows/2026-11-25-win-38.md"
    split_moves = {
        old_tracker: {
            "file": notes_file,
            "entries": {"WIN-38": win38},
        }
    }
    doc(
        world,
        "plan.md",
        (
            "[[windows-platform-support:WIN-38]]\n"
            f"WIN-38 in {old_tracker}\n"
            f"WIN-99 in {old_tracker}\n"
            "[[windows-platform-support:WIN-99]]\n"
            f"Notes moved to {old_tracker}\n"
        ),
    )
    code, out = run(world, monkeypatch, capsys, {"moves": split_moves, "apply": True})
    assert code == 0, out
    [update] = world.updates
    assert update["patch"]["body"] == (
        "[[2026-11-25-win-38]]\n"
        f"WIN-38 in {win38}\n"
        f"WIN-99 in {old_tracker}\n"
        "[[windows-platform-support:WIN-99]]\n"
        f"Notes moved to {notes_file}\n"
    )
    assert "unmapped split entry `WIN-99`" in out


def test_build_and_patterns_remain_compatible_for_repoint_files(world):
    paths, keys, idmap = world.verb.build(MOVES, {"273ad508f18451e8": "c0db1c2d72f7e3ad"})
    rewrite, leftover = world.verb.patterns(paths, keys, idmap)
    assert rewrite.search(OLD) and rewrite.search("2026-11-19-a-bug") and leftover.search(OLD)
