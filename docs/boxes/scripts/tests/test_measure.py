"""Tests for the root verb `measure`, which files the numbers of the runtime experiment.

The verb is loaded by path, with a fake `codescout` module in `sys.modules`. The ledger tree and the
usage database are built in `tmp_path`, so no test touches a real checkout, `usage.db` or box.
"""
import datetime
import importlib.util
import json
import sqlite3
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parent.parent / "measure.py"
# A Sunday: the last day of ISO week 2026-W46.
NOW = datetime.datetime(2026, 11, 15, 12, 0, tzinfo=datetime.timezone.utc)
REFUSAL = "NOT DONE — "
LEDGER = Path("docs") / "boxes" / "runtime" / "runtime"
BOXES = Path("docs") / "boxes"


class FakeCodescout(types.ModuleType):
    class CodescoutError(Exception):
        pass

    def __init__(self):
        super().__init__("codescout")
        self.creates = []
        self.create_result = {"key": "2026-11-15-the-numbers", "id": "x"}
        fake = self

        class Doc:
            def create(self, **args):
                fake.creates.append(args)
                return fake.create_result

        class Box:
            # The address of the root ledger, as `codescout box runtime/runtime measure` sets it.
            def key(self):
                return "runtime/runtime"

            def dir(self):
                return str(LEDGER)

        self.doc = Doc()
        self.box = Box()


@pytest.fixture
def world(monkeypatch, tmp_path):
    fake = FakeCodescout()
    monkeypatch.setitem(sys.modules, "codescout", fake)
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    (tmp_path / LEDGER).mkdir(parents=True)
    spec = importlib.util.spec_from_file_location("root_measure_under_test", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    fake.verb = module
    fake.root = tmp_path
    return fake


def entry(world, name, status="open", log=(), kind="note", extra=""):
    """Write one entry file of the runtime ledger. `log` items are the text of each log line."""
    lines = ["---", "kind: entry", f"status: {status}", f"title: {name}", f"entry_kind: {kind}"]
    if extra:
        lines.append(extra)
    if log:
        lines.append("log:")
        lines.extend(f"- '{item}'" for item in log)
    lines += ["---", "", "body", ""]
    (world.root / LEDGER / f"{name}.md").write_text("\n".join(lines), encoding="utf-8")


def make_db(path, rows):
    conn = sqlite3.connect(path)
    conn.execute(
        "create table tool_calls (id integer primary key autoincrement, tool_name text not null, "
        "called_at text not null, input_json text, cc_session_id text, agent_id text, "
        "outcome text not null default 'success', error_msg text)"
    )
    conn.executemany(
        "insert into tool_calls (tool_name, called_at, input_json, cc_session_id, error_msg) "
        "values (?, ?, ?, ?, ?)",
        [(*row, *((None,) * (5 - len(row)))) for row in rows],
    )
    conn.commit()
    conn.close()
    return path


def stamp(days_ago):
    return (NOW - datetime.timedelta(days=days_ago)).strftime("%Y-%m-%d %H:%M:%S")


def box_row(session, key, verb, days_ago=1, error=None):
    return ("call:box", stamp(days_ago), json.dumps({"key": key, "verb": verb, "args": []}), session, error)


def empty_db(world):
    path = world.root / "usage.db"
    return path if path.exists() else make_db(path, [])


def file_it(world, db=None, argv=()):
    """Run the verb, not a dry run, and return the body of the one entry it created."""
    db = db or empty_db(world)
    code = world.verb.run([*argv, "--db", str(db)], now=NOW)
    assert code == 0
    assert len(world.creates) == 1
    return world.creates[0]["body"]


def readme(world, statuses):
    """Write the ledger's readme with a `statuses:` block of `{status: class}`."""
    lines = ["---", "kind: collection", "statuses:"]
    lines += [f"  {name}: {cls}" for name, cls in statuses.items()]
    lines += ["initial_status: open", "---", "", "# Runtime", ""]
    (world.root / LEDGER / "readme.md").write_text("\n".join(lines), encoding="utf-8")


def test_superseded_closes_an_entry_when_the_readme_cannot_be_read(world):
    # The ledger declares `superseded: terminal`; without a readme the verb's own list must hold it.
    entry(world, "2026-11-02-a", status="superseded", log=["2026-11-02 open created codescout:s1", "2026-11-10 open -> superseded codescout:s1"])
    body = file_it(world)
    assert "2026-W46: opened 0, closed 1, net open 0" in body


def test_the_terminal_statuses_come_from_the_readme(world):
    # The readme names `retired` terminal and leaves `done` out: the readme wins over the fallback.
    readme(world, {"open": "open", "done": "open", "retired": "terminal"})
    entry(world, "2026-11-02-a", status="retired", log=["2026-11-02 open created codescout:s1", "2026-11-10 open -> retired codescout:s1"])
    entry(world, "2026-11-03-b", status="done", log=["2026-11-03 open created codescout:s1", "2026-11-10 open -> done codescout:s1"])
    body = file_it(world)
    assert "2026-W46: opened 0, closed 1, net open 1" in body
    assert "closed by a change to `retired` (the terminal statuses of the ledger's readme)" in body


def test_a_readme_with_no_terminal_status_falls_back_to_the_verbs_list(world):
    readme(world, {"open": "open"})
    entry(world, "2026-11-02-a", status="done", log=["2026-11-02 open created codescout:s1", "2026-11-10 open -> done codescout:s1"])
    body = file_it(world)
    assert "2026-W46: opened 0, closed 1, net open 0" in body


def test_the_navigation_blind_spot_names_the_session_start_hook(world):
    body = file_it(world)
    assert "SessionStart hook" in body
    assert "A row that names a `caller`" in body


def test_emergence_counts_grown_boxes_and_rejections(world):
    box = world.root / BOXES / "work" / "notes"
    box.mkdir(parents=True)
    (box / "readme.md").write_text("---\nkind: collection\n---\n\n**Grown from:** [[runtime]]\n", encoding="utf-8")
    other = world.root / BOXES / "work" / "other"
    other.mkdir(parents=True)
    (other / "readme.md").write_text("---\nkind: collection\n---\n\n**Grown from:** [[knowledge-horizon]]\n", encoding="utf-8")
    entry(
        world,
        "2026-11-10-not-a-box",
        status="done",
        kind="decision",
        extra="not_a_box: scratch",
        log=["2026-11-10 done created codescout:s1"],
    )
    entry(world, "2026-11-10-plain-decision", status="done", kind="decision", log=["2026-11-10 done created codescout:s1"])
    body = file_it(world)
    assert "grown boxes: 1 (work/notes)" in body
    assert "rejected candidates: 1" in body


def test_emergence_counts_entries_promoted_in_the_window(world):
    entry(
        world,
        "2026-11-01-a",
        status="promoted",
        log=["2026-11-01 open created codescout:s1", "2026-11-12 open -> promoted codescout:s1"],
    )
    entry(
        world,
        "2026-09-01-old",
        status="promoted",
        log=["2026-09-01 open created codescout:s1", "2026-09-05 open -> promoted codescout:s1"],
    )
    body = file_it(world)
    assert "promoted out of runtime in the window: 1" in body


def test_closure_counts_per_week(world):
    entry(world, "2026-11-02-a", status="done", log=["2026-11-02 open created codescout:s1", "2026-11-10 open -> done codescout:s1"])
    entry(world, "2026-11-03-b", log=["2026-11-03 open created codescout:s1"])
    body = file_it(world)
    assert "2026-W45: opened 2, closed 0, net open 2" in body
    assert "2026-W46: opened 0, closed 1, net open 1" in body
    # The oldest entry still open was opened on 2026-11-03: 12 days before NOW's date.
    assert "oldest open entry: 2026-11-03-b, 12 days" in body


def test_a_reopened_entry_counts_open_again(world):
    entry(
        world,
        "2026-11-02-a",
        log=[
            "2026-11-02 open created codescout:s1",
            "2026-11-04 open -> done codescout:s1",
            "2026-11-11 done -> open codescout:s1",
        ],
    )
    body = file_it(world)
    assert "2026-W45: opened 1, closed 1, net open 0" in body
    # The reopening in W46 counts as an opening, so opened less closed keeps matching the net count.
    assert "2026-W46: opened 1, closed 0, net open 1" in body


def test_an_entry_with_no_readable_log_is_named_and_counted_nowhere_else(world):
    entry(world, "2026-11-02-nolog")
    body = file_it(world)
    assert "entries with no readable log: 1" in body
    assert "net open 0" in body


def test_a_row_that_names_a_caller_is_not_the_agents_first_call(world):
    hook = ("call:box", stamp(2), json.dumps({"key": None, "verb": "open", "args": [], "caller": "hook"}), "s1")
    db = make_db(
        world.root / "usage.db",
        [
            hook,
            box_row("s1", "frictions", "open", days_ago=1),
            hook[:3] + ("s2",),
            box_row("s2", None, "open", days_ago=1),
        ],
    )
    body = file_it(world, db=db)
    assert "root-first sessions: 1 of 2" in body


def test_navigation_share_of_root_first_sessions(world):
    db = make_db(
        world.root / "usage.db",
        [
            box_row("s1", None, "open", days_ago=2),
            box_row("s1", "frictions", "open", days_ago=1),
            box_row("s2", "frictions", "open", days_ago=3),
            box_row("s2", None, "open", days_ago=2),
            # A key-less call that is not the root view does not make a session root-first.
            box_row("s3", None, "list", days_ago=2),
            box_row("s3", None, "open", days_ago=1),
            box_row("s4", None, "open", days_ago=2),
            # Outside the 30-day window.
            box_row("s9", None, "open", days_ago=60),
            box_row("s1", "nope", "open", days_ago=1, error='exit code 2: no collection "nope" has a readme'),
            ("memory", stamp(1), json.dumps({"box": "runtime", "action": "write"}), "s1"),
            # A read is a memory row with box runtime too: the count is of rows, not of writes.
            ("memory", stamp(1), json.dumps({"box": "runtime", "action": "read"}), "s1"),
            ("memory", stamp(1), json.dumps({"box": "horizon", "action": "write"}), "s1"),
            ("memory", stamp(1), json.dumps({"topic": "x"}), "s1"),
        ],
    )
    body = file_it(world, db=db)
    assert "root-first sessions: 2 of 4" in body
    assert "box calls that named no collection: 1" in body
    assert "memory rows with box runtime (reads, lists and writes): 2" in body
    assert "memory writes" not in body


def test_a_missing_usage_database_is_said_in_the_section_and_the_rest_is_filed(world):
    code = world.verb.run(["--db", str(world.root / "absent.db")], now=NOW)
    assert code == 0
    body = world.creates[0]["body"]
    assert "not measured" in body
    assert "grown boxes: 0" in body


def test_dry_run_files_nothing(world, capsys):
    code = world.verb.run(["--dry-run", "--db", str(empty_db(world))], now=NOW)
    assert code == 0
    assert world.creates == []
    out = capsys.readouterr().out
    assert "grown boxes: 0" in out
    assert "Blind spot:" in out


def test_the_entry_is_a_measurement_with_its_topic(world):
    file_it(world)
    call = world.creates[0]
    assert call["kind"] == "measurement"
    assert call["collection"] == "runtime/runtime"
    assert call["extra"]["topics"] == ["runtime-experiment"]


def test_every_section_names_method_window_and_blind_spot(world):
    body = file_it(world)
    for section in ("## Emergence", "## Closure", "## Navigation"):
        text = body.split(section, 1)[1].split("\n## ", 1)[0]
        for word in ("Method:", "Window:", "Blind spot:"):
            assert word in text, f"{section} has no {word}"


def test_the_window_is_exactly_days_dates_ending_today(world):
    body = file_it(world)
    assert "2026-10-17 to 2026-11-15 (30 days, UTC dates)" in body
    assert "2026-10-16" not in body
    world.creates.clear()
    body = file_it(world, argv=["--days", "7"])
    assert "2026-11-09 to 2026-11-15 (7 days, UTC dates)" in body
    world.creates.clear()
    body = file_it(world, argv=["--days", "1"])
    assert "2026-11-15 to 2026-11-15 (1 day, UTC dates)" in body


def test_a_row_of_the_day_before_the_window_is_not_counted(world):
    db = make_db(
        world.root / "usage.db",
        [
            # 2026-10-17, the first date of the 30-day window.
            box_row("in", None, "open", days_ago=29),
            # 2026-10-16, the day before it.
            box_row("out", None, "open", days_ago=30),
        ],
    )
    assert "root-first sessions: 1 of 1" in file_it(world, db=db)


def test_an_entry_created_terminal_is_neither_opened_nor_closed(world):
    entry(world, "2026-11-10-born-done", status="done", log=["2026-11-10 done created codescout:s1"])
    body = file_it(world)
    assert "2026-W46: opened 0, closed 0, net open 0" in body
    assert "oldest open entry: none" in body


def test_a_blocked_entry_counts_as_open(world):
    entry(
        world,
        "2026-11-10-stuck",
        status="blocked",
        log=["2026-11-10 open created codescout:s1", "2026-11-11 open -> blocked codescout:s1"],
    )
    body = file_it(world)
    assert "2026-W46: opened 1, closed 0, net open 1" in body
    assert "oldest open entry: 2026-11-10-stuck, 5 days" in body


def test_an_archived_entry_is_counted_from_its_log(world):
    # An entry is archived by its `archived:` line, where it lies; it is counted from its log.
    entry(
        world,
        "2026-11-10-gone",
        status="done",
        extra="archived: 2026-11-13",
        log=["2026-11-10 open created codescout:s1", "2026-11-12 open -> done codescout:s1"],
    )
    # An archived decision is no live rejection.
    entry(
        world,
        "2026-11-10-old-decision",
        status="done",
        kind="decision",
        extra="not_a_box: gate\narchived: 2026-11-13",
        log=["2026-11-10 done created codescout:s1"],
    )
    body = file_it(world)
    assert "2026-W46: opened 1, closed 1, net open 0" in body
    assert "rejected candidates: 0" in body
    assert "An archived entry is not read" not in body


def test_a_grown_from_line_counts_only_in_a_readme(world):
    stream = world.root / BOXES / "work" / "worklog"
    stream.mkdir(parents=True)
    (stream / "2026-11-10-session.md").write_text(
        "---\nkind: entry\n---\n\nThe readme says:\n**Grown from:** [[runtime]]\n", encoding="utf-8"
    )
    assert "grown boxes: 0" in file_it(world)
    (stream / "readme.md").write_text("---\nkind: collection\n---\n\n**Grown from:** [[runtime]]\n", encoding="utf-8")
    world.creates.clear()
    assert "grown boxes: 1 (work/worklog)" in file_it(world)


def test_a_grown_from_line_names_the_root_ledger_by_its_readme_key_or_its_box(world):
    # `codescout box check` tells an agent to write the root ledger's readme key,
    # `[[runtime-runtime]]`; a line written before names `[[runtime]]`, the box readme.
    for name, cited in (("notes", "runtime-runtime"), ("logs", "runtime"), ("other", "runtime-other")):
        folder = world.root / BOXES / "work" / name
        folder.mkdir(parents=True)
        (folder / "readme.md").write_text(
            f"---\nkind: collection\n---\n\n**Grown from:** [[{cited}]]\n", encoding="utf-8"
        )
    assert "grown boxes: 2 (work/logs, work/notes)" in file_it(world)


def test_a_grown_from_line_names_a_nested_collection_by_its_folders(world):
    grown = "---\nkind: collection\n---\n\n**Grown from:** [[runtime]]\n"
    nested = world.root / BOXES / "harness" / "evals" / "cm"
    (nested / "files" / "e").mkdir(parents=True)
    (nested / "readme.md").write_text(grown, encoding="utf-8")
    # An attached file named readme.md is a file of an entry, not a collection, and a group holds no readme.
    (nested / "files" / "e" / "readme.md").write_text(grown, encoding="utf-8")
    flat = world.root / BOXES / "work" / "log"
    flat.mkdir(parents=True)
    (flat / "readme.md").write_text(grown, encoding="utf-8")
    assert world.verb.grown_boxes(world.root) == ["harness/evals/cm", "work/log"]
    assert "grown boxes: 2 (harness/evals/cm, work/log)" in file_it(world)


# mutation: drop `len(folders) < 2`, so a box readme names its box as a collection.
def test_a_box_readme_with_a_grown_from_line_names_no_collection(world):
    grown = "---\nkind: box\n---\n\n**Grown from:** [[runtime]]\n"
    box = world.root / BOXES / "work"
    box.mkdir(parents=True)
    (box / "readme.md").write_text(grown, encoding="utf-8")
    assert world.verb.grown_boxes(world.root) == []
    assert "grown boxes: 0" in file_it(world)


# mutation: drop `folders[0] == "scripts"`: `docs/boxes/scripts/` is the root verbs folder, no box.
def test_the_root_verbs_folder_is_no_box_for_a_grown_from_line(world):
    grown = "---\nkind: collection\n---\n\n**Grown from:** [[runtime]]\n"
    fixture = world.root / BOXES / "scripts" / "tests" / "fixtures"
    fixture.mkdir(parents=True)
    (fixture / "readme.md").write_text(grown, encoding="utf-8")
    flat = world.root / BOXES / "work" / "log"
    flat.mkdir(parents=True)
    (flat / "readme.md").write_text(grown, encoding="utf-8")
    assert world.verb.grown_boxes(world.root) == ["work/log"]


@pytest.mark.parametrize("argv", [["--days", "x"], ["--bogus"], ["--days"]])
def test_an_argument_error_is_one_refusal_line_and_exit_2(world, capsys, argv):
    code = world.verb.run(argv, now=NOW)
    assert code == 2
    captured = capsys.readouterr()
    assert captured.out.startswith(REFUSAL), captured
    assert captured.out.count("\n") == 1, captured
    assert "; " in captured.out
    assert captured.err == "", captured
    assert world.creates == []


def test_a_bad_days_value_is_refused_in_one_line(world, capsys):
    code = world.verb.run(["--days", "0"], now=NOW)
    assert code == 2
    out = capsys.readouterr().out
    assert out.startswith(REFUSAL)
    assert out.count("\n") == 1
    assert "; " in out


def test_a_missing_ledger_is_refused(world, capsys):
    (world.root / LEDGER).rmdir()
    code = world.verb.run(["--db", str(empty_db(world))], now=NOW)
    assert code == 2
    out = capsys.readouterr().out
    assert out.startswith(REFUSAL)
    assert "`codescout box new runtime --title Runtime`" in out
    assert world.creates == []


def test_prints_the_key_of_the_new_entry(world, capsys):
    file_it(world)
    assert capsys.readouterr().out.strip() == "2026-11-15-the-numbers"


def test_the_first_docstring_line_is_the_description(world):
    first = world.verb.__doc__.strip().splitlines()[0]
    assert first == "File the numbers of the runtime experiment: grown boxes, closure per week, root-first sessions."


def test_navigation_share_of_two_sessions_one_root_first(world):
    db = make_db(
        world.root / "usage.db",
        [box_row("s1", None, "open", days_ago=2), box_row("s2", "frictions", "open", days_ago=2)],
    )
    assert "root-first sessions: 1 of 2" in file_it(world, db=db)


def test_a_session_is_root_first_by_the_earlier_of_its_own_box_rows(world):
    # A subagent shares its parent's session id, so its box calls are rows of the same session: the
    # earlier row decides, whoever made the call.
    db = make_db(
        world.root / "usage.db",
        [
            box_row("early-open", None, "open", days_ago=3),
            box_row("early-open", "frictions", "open", days_ago=1),
            box_row("late-open", "frictions", "open", days_ago=3),
            box_row("late-open", None, "open", days_ago=1),
        ],
    )
    assert "root-first sessions: 1 of 2" in file_it(world, db=db)


def test_the_navigation_text_says_a_subagent_counts_under_the_session_it_shares(world):
    body = file_it(world)
    nav = body.split("## Navigation", 1)[1]
    assert "a subagent shares its parent's session id" in nav
    assert "first `call:box` row" in nav
    assert "subagent row is left out" not in nav
    assert "no `/`" not in nav


def git(*args, cwd):
    import subprocess

    subprocess.run(
        ["git", "-c", "user.name=t", "-c", "user.email=t@t", *args],
        cwd=cwd,
        check=True,
        capture_output=True,
    )


def test_a_linked_worktree_reads_the_usage_database_of_its_main_checkout(world, monkeypatch):
    main = world.root / "main"
    main.mkdir()
    git("init", "-q", cwd=main)
    git("commit", "-q", "--allow-empty", "-m", "init", cwd=main)
    worktree = world.root / "wt"
    git("worktree", "add", "-q", str(worktree), cwd=main)
    (main / ".codescout").mkdir()
    make_db(
        main / ".codescout" / "usage.db",
        [box_row("s1", None, "open"), box_row("s2", "frictions", "open"), box_row("s3", None, "open")],
    )
    # The worktree's own file is a decoy: the door never writes it.
    (worktree / ".codescout").mkdir()
    make_db(worktree / ".codescout" / "usage.db", [box_row("d1", "frictions", "open")])
    (worktree / LEDGER).mkdir(parents=True)
    monkeypatch.setenv("CODESCOUT_PROJECT", str(worktree))
    code = world.verb.run([], now=NOW)
    assert code == 0
    body = world.creates[0]["body"]
    assert "root-first sessions: 2 of 3" in body
    assert ".codescout/usage.db" in body
    nav = body.split("## Navigation", 1)[1]
    assert "the usage.db the door writes for this checkout (the main checkout's file when this is a linked worktree)" in nav
    assert "read: " not in nav


def test_a_plain_checkout_reads_its_own_usage_database(world):
    git("init", "-q", cwd=world.root)
    (world.root / ".codescout").mkdir()
    make_db(world.root / ".codescout" / "usage.db", [box_row("s1", None, "open")])
    assert world.verb.run([], now=NOW) == 0
    assert "root-first sessions: 1 of 1" in world.creates[0]["body"]


def test_the_blind_spot_says_linked_worktrees_are_in_the_database(world):
    nav = file_it(world).split("## Navigation", 1)[1]
    assert "a worktree has its own `usage.db`" not in nav
    assert "linked worktrees" in nav
    assert "other clones" in nav


def test_a_db_given_by_flag_is_named_as_read_and_chosen_by_the_flag(world):
    db = empty_db(world)
    nav = file_it(world, db=db).split("## Navigation", 1)[1]
    assert f"read: {db}" in nav
    assert "chosen by `--db`" in nav
    assert "the usage.db the door writes for this checkout" not in nav
    assert "of the main checkout of this repository" not in nav


def test_a_db_found_by_fallback_is_named_as_read_and_chosen_by_fallback(world, monkeypatch):
    # A `.git` file that names no linked worktree (the shape of a submodule): the main checkout is not
    # resolved, and the verb reads the usage.db of the project folder.
    project = world.root / "sub"
    project.mkdir()
    (project / ".git").write_text("gitdir: ../.git/modules/sub\n", encoding="utf-8")
    (project / ".codescout").mkdir()
    make_db(project / ".codescout" / "usage.db", [box_row("s1", None, "open")])
    (project / LEDGER).mkdir(parents=True)
    monkeypatch.setenv("CODESCOUT_PROJECT", str(project))
    assert world.verb.run([], now=NOW) == 0
    nav = world.creates[0]["body"].split("## Navigation", 1)[1]
    assert "root-first sessions: 1 of 1" in nav
    assert f"read: {project / '.codescout' / 'usage.db'}" in nav
    assert "chosen by fallback" in nav
    assert "the usage.db the door writes for this checkout" not in nav


def test_a_run_outside_the_root_ledger_refuses_to_file_and_a_dry_run_still_prints(world, capsys):
    # The key-less `codescout box measure` is a root verb: no box variables, and nothing it files
    # would be committed. Only `codescout box runtime/runtime measure` files the entry.
    def no_box():
        raise world.CodescoutError("CODESCOUT_BOX_KEY is not set")

    world.box.key = no_box
    world.box.dir = no_box
    entry(world, "2026-11-10-a", log=["2026-11-10 open created codescout:s1"])
    db = empty_db(world)
    code = world.verb.run(["--db", str(db)], now=NOW)
    out = capsys.readouterr().out
    assert code == 2
    assert out.startswith(REFUSAL + "not run as a verb of the root ledger"), out
    assert "codescout box runtime/runtime measure" in out, out
    assert world.creates == []
    # The dry run reads the root ledger at its place in the layout, docs/boxes/runtime/runtime.
    code = world.verb.run(["--dry-run", "--db", str(db)], now=NOW)
    out = capsys.readouterr().out
    assert code == 0
    assert "2026-W46: opened 1, closed 0, net open 1" in out, out
    assert world.creates == []


def test_the_entry_names_the_box_layout_and_the_address_it_runs_under(world):
    body = file_it(world)
    assert body.startswith("Filed by `codescout box runtime/runtime measure --db "), body
    assert "`docs/boxes/<box>/<collection>/readme.md`" in body, body
    assert "docs/trackers" not in body, body


def test_a_collection_named_runtime_in_another_box_is_not_the_root_ledger(world, capsys):
    # The root ledger is the address `runtime/runtime`; a `runtime` collection of another box is
    # an ordinary collection, and what it files is not the root ledger's numbers.
    world.box.key = lambda: "other/runtime"
    db = empty_db(world)
    code = world.verb.run(["--db", str(db)], now=NOW)
    out = capsys.readouterr().out
    assert code == 2
    assert out.startswith(REFUSAL + "not run as a verb of the root ledger"), out
    assert world.creates == []


def test_navigation_excludes_external_client_and_null_session_rows(world):
    db = world.root / "usage_clients.db"
    conn = sqlite3.connect(db)
    conn.execute(
        "create table tool_calls (id integer primary key autoincrement, tool_name text not null, "
        "called_at text not null, input_json text, cc_session_id text, error_msg text, client_name text)"
    )
    conn.executemany(
        "insert into tool_calls (tool_name, called_at, input_json, cc_session_id, error_msg, client_name) "
        "values (?, ?, ?, ?, ?, ?)",
        [
            # Real agent session: root-first + 1 no-collection refusal.
            ("call:box", stamp(2), json.dumps({"key": None, "verb": "open", "args": []}), "s-agent", None, "door:claude-code"),
            ("call:box", stamp(1), json.dumps({"key": "bad", "verb": "open", "args": []}), "s-agent", 'exit code 2: no collection "bad"', "door:claude-code"),
            # External poller (even if it carried a session id) and null-session poller refusals must be excluded.
            ("call:box", stamp(2), json.dumps({"key": "other", "verb": "list", "args": []}), "s-poller", None, "ext-poller"),
            ("call:box", stamp(1), json.dumps({"key": "gone", "verb": "open", "args": []}), "s-poller", 'exit code 2: no collection "gone"', "ext-poller"),
            ("call:box", stamp(1), json.dumps({"key": "gone2", "verb": "open", "args": []}), None, 'exit code 2: no collection "gone2"', "door"),
            # Companion hook and non-harness `door:*` helper refusals must be excluded.
            ("call:box", stamp(1), json.dumps({"key": "gone3", "verb": "open", "args": [], "caller": "hook"}), "s-agent", 'exit code 2: no collection "gone3"', "door:hook"),
            ("call:box", stamp(1), json.dumps({"key": "gone4", "verb": "open", "args": []}), "s-poller2", 'exit code 2: no collection "gone4"', "door:poller"),
            ("call:box", stamp(1), json.dumps({"key": "gone5", "verb": "open", "args": []}), "s-poller3", 'exit code 2: no collection "gone5"', "door:caller:claude-code"),
        ],
    )
    conn.commit()
    conn.close()
    body = file_it(world, db=db)
    assert "root-first sessions: 1 of 1" in body
    assert "box calls that named no collection: 1" in body
