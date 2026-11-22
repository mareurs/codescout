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

VERB_PATH = Path(__file__).resolve().parents[1] / ".codescout" / "scripts" / "measure.py"
# A Sunday: the last day of ISO week 2026-W46.
NOW = datetime.datetime(2026, 11, 15, 12, 0, tzinfo=datetime.timezone.utc)
REFUSAL = "NOT DONE — "
LEDGER = Path("docs") / "trackers" / "ledgers" / "runtime"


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
            def key(self):
                return "runtime"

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


def test_emergence_counts_grown_boxes_and_rejections(world):
    box = world.root / "docs" / "trackers" / "ledgers" / "notes"
    box.mkdir(parents=True)
    (box / "readme.md").write_text("---\nkind: collection\n---\n\n**Grown from:** [[runtime]]\n", encoding="utf-8")
    other = world.root / "docs" / "trackers" / "ledgers" / "other"
    other.mkdir(parents=True)
    (other / "readme.md").write_text("---\nkind: collection\n---\n\n**Grown from:** [[horizon]]\n", encoding="utf-8")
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
    assert "grown boxes: 1" in body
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
            ("memory", stamp(1), json.dumps({"box": "horizon", "action": "write"}), "s1"),
            ("memory", stamp(1), json.dumps({"topic": "x"}), "s1"),
        ],
    )
    body = file_it(world, db=db)
    assert "root-first sessions: 2 of 4" in body
    assert "box calls that named no collection: 1" in body
    assert "memory writes into runtime: 1" in body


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
    assert call["collection"] == "runtime"
    assert call["extra"]["topics"] == ["runtime-experiment"]


def test_every_section_names_method_window_and_blind_spot(world):
    body = file_it(world)
    for section in ("## Emergence", "## Closure", "## Navigation"):
        text = body.split(section, 1)[1].split("\n## ", 1)[0]
        for word in ("Method:", "Window:", "Blind spot:"):
            assert word in text, f"{section} has no {word}"


def test_the_window_defaults_to_30_days_and_days_changes_it(world):
    body = file_it(world)
    assert "2026-10-16" in body
    world.creates.clear()
    body = file_it(world, argv=["--days", "7"])
    assert "2026-11-08" in body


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
    assert capsys.readouterr().out.startswith(REFUSAL)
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
