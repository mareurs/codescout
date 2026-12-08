"""Tests for the `measure-usage` verb of the `residuals` box.

The verb is loaded by path, with a fake `codescout` module in `sys.modules`. The usage database is
a small SQLite file built here with the columns the verb reads, so no test touches the real one.
"""
import datetime
import importlib.util
import json
import sqlite3
import sys
import types
from pathlib import Path

import pytest

VERB_PATH = Path(__file__).resolve().parent.parent / "measure-usage.py"
NOW = datetime.datetime(2026, 11, 18, 12, 0, tzinfo=datetime.timezone.utc)
REFUSAL = "NOT DONE — "


class FakeCodescout(types.ModuleType):
    class CodescoutError(Exception):
        pass

    def __init__(self):
        super().__init__("codescout")
        self.creates = []
        self.create_result = {"key": "2026-11-18-usage", "id": "x"}
        fake = self

        class Doc:
            def create(self, **args):
                fake.creates.append(args)
                return fake.create_result

        class Box:
            def key(self):
                return "residuals"

        self.doc = Doc()
        self.box = Box()


@pytest.fixture
def world(monkeypatch):
    fake = FakeCodescout()
    monkeypatch.setitem(sys.modules, "codescout", fake)
    spec = importlib.util.spec_from_file_location("residuals_measure_usage_under_test", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    fake.verb = module
    return fake


def stamp(days_ago):
    return (NOW - datetime.timedelta(days=days_ago)).strftime("%Y-%m-%d %H:%M:%S")


def make_db(path, rows):
    conn = sqlite3.connect(path)
    conn.execute(
        "create table tool_calls (id integer primary key autoincrement, tool_name text not null, "
        "called_at text not null, input_json text, cc_session_id text, outcome text not null default 'success', "
        "error_msg text)"
    )
    # A row is (tool_name, called_at, input_json, cc_session_id), then an optional outcome and an optional
    # error message.
    conn.executemany(
        "insert into tool_calls (tool_name, called_at, input_json, cc_session_id, outcome, error_msg) "
        "values (?, ?, ?, ?, ?, ?)",
        [(*row, *(("success", None)[len(row) - 4 :])) for row in rows],
    )
    conn.commit()
    conn.close()
    return path


def doc_row(action, session, days_ago=1):
    return ("doc", stamp(days_ago), '{"action": "%s"}' % action, session)


def command_row(command, session, days_ago=1):
    return ("run_command", stamp(days_ago), json.dumps({"command": command}), session)


ROWS = [
    doc_row("update", "s1"),
    doc_row("update", "s1"),
    doc_row("get", "s2"),
    ("doc", stamp(1), None, "s2"),
    ("doc", stamp(1), '{"action":', "s3"),  # cut off: not valid JSON
    command_row("codescout py x.py", "s1"),
    command_row("cd x && codescout py -", "s2"),
    command_row("codescout call doc {}", "s1"),
    command_row("codescout box residuals add", "s3"),
    command_row("codescout py a && codescout box b", "s3"),
    command_row("ls", "s1"),
    ("run_command", stamp(1), '{"command": "codescout py', "s2"),  # cut off: not valid JSON
    ("read_file", stamp(1), '{"path": "a"}', "s1"),
    # Outside a 14-day window: none of these may be counted.
    doc_row("update", "s9", days_ago=30),
    command_row("codescout py old.py", "s9", days_ago=30),
]


def measure(world, tmp_path, rows=ROWS, days=14, exclude=()):
    db = make_db(tmp_path / "usage.db", rows)
    conn = sqlite3.connect(db)
    try:
        return world.verb.measure(conn, stamp(days), exclude)
    finally:
        conn.close()


def test_it_counts_doc_actions_and_puts_unreadable_input_under_no_action(world, tmp_path):
    result = measure(world, tmp_path)
    assert result["doc_actions"] == {"update": 2, "(no action)": 2, "get": 1}
    assert result["doc_sessions"] == 3


def test_it_counts_the_runs_that_hold_each_phrase_and_the_overlap_is_not_summed(world, tmp_path):
    result = measure(world, tmp_path)
    assert result["runs"] == {
        "codescout py": {"runs": 3, "sessions": 3, "mentions": 0},
        "codescout call doc": {"runs": 1, "sessions": 1, "mentions": 0},
        "codescout box": {"runs": 2, "sessions": 1, "mentions": 0},
    }
    assert result["run_command"] == 7


def test_a_subagent_id_is_counted_with_its_root_session(world, tmp_path):
    rows = [
        doc_row("get", "r1"),
        doc_row("get", "r1/a1"),
        doc_row("get", "r1/a2"),
        doc_row("get", "r2/a1"),
        command_row("codescout py x", "r1/a1"),
        command_row("codescout py y", "r1"),
    ]
    result = measure(world, tmp_path, rows)
    assert result["sessions"] == 2 and result["session_ids"] == 4
    assert result["doc_sessions"] == 2
    assert result["runs"]["codescout py"] == {"runs": 2, "sessions": 1, "mentions": 0}


INVOCATIONS = [
    ("codescout py x.py", {"codescout py"}),
    ("cd x && codescout py -", {"codescout py"}),
    ("FOO=1 codescout box residuals add", {"codescout box"}),
    ('/home/u/bin/codescout call doc \'{"action": "get"}\'', {"codescout call doc"}),
    ("echo hi; codescout box", {"codescout box"}),
    ("(codescout py -)", {"codescout py"}),
    ("x=$(codescout call doc '{}')", {"codescout call doc"}),
    ("codescout box residuals add <<'EOF'\n{\"title\": \"x\"}\nEOF", {"codescout box"}),
    ("codescout py a && codescout box b", {"codescout py", "codescout box"}),
]
MENTIONS = [
    'git commit -m "fix codescout py and codescout box"',
    "git log --grep='codescout call doc'",
    "grep -rn 'codescout py' docs",
    "cat <<'EOF'\ncodescout box residuals add\nEOF",
    'echo "run: a; codescout py x"',
    "ls codescout-box-notes",
    "grep box src/cli",
    "python3 call doc",
]


@pytest.mark.parametrize("command,labels", INVOCATIONS)
def test_a_command_that_starts_with_the_phrase_is_an_invocation(world, command, labels):
    assert world.verb.invocations(command) == labels


@pytest.mark.parametrize("command", MENTIONS)
def test_a_command_that_only_names_the_phrase_is_not_an_invocation(world, command):
    assert world.verb.invocations(command) == set()


def test_a_mention_is_counted_apart_from_a_run(world, tmp_path):
    rows = [command_row("codescout py x", "s1")] + [command_row(c, "s2") for c in MENTIONS[:4]]
    result = measure(world, tmp_path, rows)
    assert result["runs"]["codescout py"] == {"runs": 1, "sessions": 1, "mentions": 2}
    assert result["runs"]["codescout box"] == {"runs": 0, "sessions": 0, "mentions": 2}
    assert result["runs"]["codescout call doc"] == {"runs": 0, "sessions": 0, "mentions": 1}



def door_row(action, session, outcome="success", days_ago=1):
    return ("call:doc", stamp(days_ago), '{"action": "%s"}' % action, session, outcome)


DOOR_ROWS = [
    doc_row("get", "s1"),
    doc_row("get", "s1"),
    doc_row("update", "s2"),
    door_row("get", "s3"),
    door_row("create", "s4", outcome="recoverable_error"),
]


def test_the_door_rows_are_a_section_of_their_own(world, tmp_path):
    result = measure(world, tmp_path, DOOR_ROWS)
    assert result["door"] == {
        "calls": 2,
        "sessions": 2,
        "failed": 1,
        "no_session": 0,
        "actions": {"create": 1, "get": 1},
    }
    _, body = world.verb.render(result, 14, "usage.db", "cmd", NOW)
    assert "**`doc` through MCP:** 3 calls from 2 root sessions." in body
    assert "**`doc` through the door (`codescout call doc` and the short form):** 2 calls from 2 root sessions, 1 failed." in body
    assert "- get: 1" in body and "- create: 1" in body


def test_the_mcp_count_is_unchanged_by_door_rows(world, tmp_path):
    (tmp_path / "without").mkdir()
    without = measure(world, tmp_path / "without", [r for r in DOOR_ROWS if r[0] == "doc"])
    with_door = measure(world, tmp_path, DOOR_ROWS)
    for key in ("rows", "sessions", "session_ids", "doc_actions", "doc_sessions", "tools"):
        assert with_door[key] == without[key], key
    assert "call:doc" not in with_door["tools"]


def test_a_database_with_no_door_rows_says_none(world, tmp_path):
    result = measure(world, tmp_path, [r for r in DOOR_ROWS if r[0] == "doc"])
    assert result["door"] == {"calls": 0, "sessions": 0, "failed": 0, "no_session": 0, "actions": {}}
    _, body = world.verb.render(result, 14, "usage.db", "cmd", NOW)
    assert "**`doc` through the door (`codescout call doc` and the short form):** none." in body


def test_the_door_section_names_what_the_door_cannot_see(world, tmp_path):
    _, body = world.verb.render(measure(world, tmp_path, DOOR_ROWS), 14, "usage.db", "cmd", NOW)
    assert "refused before the tool" in body


def unparsed_door_row(session, days_ago=1):
    """A door call whose input was not JSON: no `action`, the text kept under `_door.unparsed`."""
    recorded = json.dumps({"_door": {"unparsed": "{not json"}})
    return ("call:doc", stamp(days_ago), recorded, session, "recoverable_error")


def test_door_calls_with_an_input_that_was_not_json_are_counted_apart_from_tool_errors(world, tmp_path):
    result = measure(world, tmp_path, DOOR_ROWS + [unparsed_door_row("s5")])
    assert result["door_unparsed"] == 1
    assert result["door"]["failed"] == 2, "an input-stage refusal is a failed row"
    assert result["door"]["actions"]["(no action)"] == 1
    _, body = world.verb.render(result, 14, "usage.db", "cmd", NOW)
    assert "**Door calls whose input was not JSON:** 1" in body
    (tmp_path / "plain").mkdir()
    plain = measure(world, tmp_path / "plain", DOOR_ROWS)
    assert plain["door_unparsed"] == 0
    _, plain_body = world.verb.render(plain, 14, "usage.db", "cmd", NOW)
    assert "**Door calls whose input was not JSON:**" not in plain_body


def other_door_row(tool, session):
    return (f"call:{tool}", stamp(1), '{"path": "a"}', session)


def test_a_door_call_of_another_tool_stays_out_of_the_mcp_counts(world, tmp_path):
    base = [r for r in DOOR_ROWS if r[0] == "doc"]
    (tmp_path / "without").mkdir()
    without = measure(world, tmp_path / "without", base)
    other_rows = [other_door_row("read_file", "s5"), other_door_row("box", "s6"), other_door_row("py", "s7")]
    with_other = measure(world, tmp_path, base + other_rows)
    for key in ("rows", "sessions", "session_ids", "first", "last", "tools", "doc_actions", "doc_sessions"):
        assert with_other[key] == without[key], key
    assert not [name for name in with_other["tools"] if name.startswith("call:")]
    assert without["other_door_calls"] == 0
    assert with_other["other_door_calls"] == 3, "call:box and call:py rows are door rows too"
    assert with_other["door"]["calls"] == 0, "the doc section stays about call:doc"


def test_a_native_row_stays_out_of_the_mcp_counts(world, tmp_path):
    base = [r for r in DOOR_ROWS if r[0] == "doc"]
    (tmp_path / "without").mkdir()
    without = measure(world, tmp_path / "without", base)
    native = [("native:Read", stamp(1), '{"path": "a"}', "s8"), ("native:Edit", stamp(1), '{"path": "a"}', "s9")]
    with_native = measure(world, tmp_path, base + native)
    for key in ("rows", "sessions", "session_ids", "first", "last", "tools", "doc_actions", "doc_sessions",
                "other_door_calls"):
        assert with_native[key] == without[key], key


def test_the_entry_names_the_door_calls_of_other_tools(world, tmp_path):
    doc_only = [r for r in DOOR_ROWS if r[0] == "doc"]
    _, body = world.verb.render(
        measure(world, tmp_path, doc_only + [other_door_row("read_file", "s5")]), 14, "usage.db", "cmd", NOW
    )
    assert "1 calls through the door to tools other than `doc`" in body
    (tmp_path / "quiet").mkdir()
    _, quiet = world.verb.render(measure(world, tmp_path / "quiet", doc_only), 14, "usage.db", "cmd", NOW)
    assert "tools other than `doc`" not in quiet


def two_session_rows():
    return [
        doc_row("get", "builder"),
        doc_row("update", "builder/agent1"),  # a subagent counts under its root session
        doc_row("get", "other"),
        ("doc", stamp(1), '{"action": "find"}', None),  # no session id at all
        command_row("codescout py x.py", "builder"),
        door_row("get", "builder"),
        door_row("get", "other"),
    ]


def test_an_excluded_session_and_its_subagents_leave_every_count(world, tmp_path):
    result = measure(world, tmp_path, two_session_rows(), exclude=("builder",))
    assert result["doc_actions"] == {"get": 1, "find": 1}
    assert result["doc_sessions"] == 1
    assert result["runs"]["codescout py"]["runs"] == 0
    assert result["door"]["calls"] == 1
    assert result["door"]["sessions"] == 1
    assert result["sessions"] == 1


def test_a_row_without_a_session_id_is_not_taken_for_an_excluded_session(world, tmp_path):
    kept = measure(world, tmp_path, two_session_rows(), exclude=("builder",))
    assert kept["rows"] == 2, "the 'other' doc row and the row with no session id remain"


def test_the_entry_counts_and_names_what_the_exclusion_removed(world, tmp_path):
    rows = two_session_rows()
    result = measure(world, tmp_path, rows, exclude=("builder",))
    assert result["excluded"] == {"sessions": ["builder"], "rows": 4}
    _, body = world.verb.render(result, 14, "usage.db", "cmd", NOW)
    assert "**Excluded root sessions:** `builder` (4 rows in the window)." in body
    (tmp_path / "plain").mkdir()
    plain = measure(world, tmp_path / "plain", rows)
    assert plain["excluded"] == {"sessions": [], "rows": 0}
    _, plain_body = world.verb.render(plain, 14, "usage.db", "cmd", NOW)
    assert "Excluded root sessions" not in plain_body


def test_the_entry_gives_the_rate_per_day_of_the_window(world, tmp_path):
    rows = [doc_row("get", "a", days_ago=1)] * 4 + [door_row("get", "b", days_ago=1)] * 2
    _, body = world.verb.render(measure(world, tmp_path, rows, days=2), 2, "usage.db", "cmd", NOW)
    assert "**Rate per day:** `doc` through MCP 2.00, through the door 1.00 (the calls with a session id; window of 2.0 days)." in body


def test_since_starts_the_window_at_a_date_and_excludes_sessions(world, tmp_path, capsys):
    rows = [
        doc_row("get", "a", days_ago=10),
        doc_row("get", "a", days_ago=2),
        doc_row("get", "b", days_ago=1),
    ]
    db = make_db(tmp_path / "usage.db", rows)
    since = (NOW - datetime.timedelta(days=3)).strftime("%Y-%m-%d")
    world.verb.run(["--db", str(db), "--since", since, "--exclude-session", "b", "--dry-run"], now=NOW)
    out = capsys.readouterr().out
    assert "1 calls from 1 root sessions" in out
    assert f"at or after {since} 00:00:00" in out
    assert "**Excluded root sessions:** `b` (1 rows in the window)." in out
    assert f"--since {since}" in out


# The verb names the collection it runs in, so one copy serves a `residuals` collection in any box.
def test_the_command_line_of_the_entry_names_the_address_the_verb_runs_under(
    world, monkeypatch, tmp_path, capsys
):
    monkeypatch.setattr(world.box, "key", lambda: "other/residuals")
    db = make_db(tmp_path / "usage.db", [doc_row("get", "a", days_ago=1)])
    world.verb.run(["--db", str(db), "--dry-run"], now=NOW)
    assert "codescout box other/residuals measure-usage" in capsys.readouterr().out


@pytest.mark.parametrize(
    "argv",
    [
        ["--days", "3", "--since", "2026-11-10"],
        ["--since", "yesterday"],
        ["--since", "2026-13-40"],
        ["--exclude-session", ""],
        ["--since", "2099-01-01"],
    ],
)
def test_a_bad_since_or_exclusion_is_a_refusal_and_files_nothing(world, tmp_path, argv, capsys):
    db = make_db(tmp_path / "usage.db", ROWS)
    assert world.verb.main(["--db", str(db), *argv]) == 2
    assert capsys.readouterr().out.startswith(REFUSAL)
    assert world.creates == []







def test_a_row_older_than_the_window_is_not_counted(world, tmp_path):
    result = measure(world, tmp_path)
    assert result["rows"] == 13
    assert result["first_row_in_database"] == stamp(30)
    (tmp_path / "wide").mkdir()
    wide = measure(world, tmp_path / "wide", days=60)
    assert wide["doc_actions"]["update"] == 3 and wide["runs"]["codescout py"]["runs"] == 4


def test_a_dry_run_prints_the_entry_and_files_nothing(world, tmp_path, capsys):
    db = make_db(tmp_path / "usage.db", ROWS)
    world.verb.run(["--db", str(db), "--dry-run"], now=NOW)
    out = capsys.readouterr().out
    assert out.startswith("Usage: doc actions through MCP and codescout py runs, 14 days to 2026-11-18 12:00Z")
    assert "- update: 2" in out and "`codescout py`: 3 runs from 3 root sessions" in out
    assert world.creates == []


def test_it_files_one_finished_measurement_with_its_direction_and_source(world, tmp_path, capsys):
    db = make_db(tmp_path / "usage.db", ROWS)
    world.verb.run(["--db", str(db), "--days", "7"], now=NOW)
    assert capsys.readouterr().out == "2026-11-18-usage\n"
    (args,) = world.creates
    assert args["collection"] == "residuals" and args["kind"] == "measurement"
    assert args["status"] == "done"
    assert args["extra"] == {
        "direction": "memory-and-surface",
        "source": "docs/superpowers/specs/2026-11-17-python-script-runner-design.md",
    }
    assert args["title"].startswith("Usage: doc actions through MCP and codescout py runs, 7 days to ")
    assert "**What the instrument cannot see:**" in args["body"]
    assert "lower bound" in args["body"]
    assert str(db) in args["body"]  # a database named by --db is named as given


def test_the_default_database_is_named_relative_to_the_checkout(world, tmp_path, monkeypatch):
    (tmp_path / ".codescout").mkdir()
    make_db(tmp_path / ".codescout" / "usage.db", ROWS)
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    world.verb.run([], now=NOW)
    (args,) = world.creates
    assert "`.codescout/usage.db`" in args["body"]
    assert str(tmp_path) not in args["body"]


def test_the_connection_the_verb_opens_refuses_a_write(world, tmp_path):
    import argparse

    db = make_db(tmp_path / "usage.db", ROWS)
    conn, _ = world.verb.open_db(argparse.Namespace(db=str(db)))
    try:
        with pytest.raises(sqlite3.OperationalError, match="readonly"):
            conn.execute("delete from tool_calls")
    finally:
        conn.close()


def test_the_database_is_opened_read_only_and_is_left_as_it_was(world, tmp_path):
    db = make_db(tmp_path / "usage.db", ROWS)
    before = db.read_bytes()
    world.verb.run(["--db", str(db)], now=NOW)
    assert db.read_bytes() == before


@pytest.mark.parametrize("argv", [["--days", "0"], ["--db", "/nonexistent/usage.db"]])
def test_a_bad_window_or_a_missing_database_is_a_refusal_and_files_nothing(world, argv, capsys):
    assert world.verb.main(argv) == 2
    assert capsys.readouterr().out.startswith(REFUSAL)
    assert world.creates == []


def test_a_file_that_is_not_a_usage_database_is_a_refusal(world, tmp_path, capsys):
    bad = tmp_path / "usage.db"
    bad.write_text("this is not sqlite")
    assert world.verb.main(["--db", str(bad)]) == 2
    assert capsys.readouterr().out.startswith(REFUSAL + "the usage database could not be read")
    assert world.creates == []


def test_a_failure_of_the_door_is_a_refusal_not_a_traceback(world, tmp_path, capsys):
    db = make_db(tmp_path / "usage.db", ROWS)

    def boom(**_):
        raise FakeCodescout.CodescoutError("the collection is unknown")

    world.doc.create = boom
    assert world.verb.main(["--db", str(db)]) == 2
    assert capsys.readouterr().out.startswith(REFUSAL + "codescout failed: ")


GUARD_ERROR = (
    "`/body` holds a \\t decoded from an escape in the JSON text, probably a `\\` sequence such as "
    "`C:\\temp` written by hand: …C:\\temp\\new…"
)


def text_row(session, pointers, encoded=False, outcome="success", error=None, days_ago=1):
    """A door call that used `--text` and/or `--encoded`: the door notes both under `_door`."""
    body = {"action": "update", "_door": {"text": pointers, "encoded": encoded}}
    return ("call:doc", stamp(days_ago), json.dumps(body), session, outcome, error)


NO_INPUT_FORMS = {
    "text_calls": 0,
    "text_failed": 0,
    "encoded_calls": 0,
    "guard_refusals": 0,
    "short_form_calls": 0,
    "short_form_failed": 0,
    "short_form_no_session": 0,
}

TEXT_ROWS = [
    text_row("s1", ["/patch/body"]),
    text_row("s2", ["/body"], outcome="recoverable_error", error="segment `patch` does not exist"),
    text_row("s3", [], encoded=True),
    text_row("s3", ["/body"], encoded=True),
    ("call:doc", stamp(1), '{"action": "create"}', "s4", "recoverable_error", GUARD_ERROR),
    door_row("get", "s5"),
    text_row("s9", ["/body"], days_ago=30),  # outside the window: not counted
]


def test_it_counts_door_calls_by_input_form_and_the_guard_refusals(world, tmp_path):
    result = measure(world, tmp_path, TEXT_ROWS)
    assert result["door_input"] == {
        "text_calls": 3,
        "text_failed": 1,
        "encoded_calls": 2,
        "guard_refusals": 1,
        "short_form_calls": 0,
        "short_form_failed": 0,
        "short_form_no_session": 0,
    }


def test_the_input_form_counts_are_in_the_rendered_entry(world, tmp_path):
    _, body = world.verb.render(measure(world, tmp_path, TEXT_ROWS), 14, "usage.db", "cmd", NOW)
    assert "**Door calls by input form:**" in body
    assert "- with `--text`: 3 (1 failed)" in body
    assert "- with `--encoded`: 2" in body
    assert "- refused by the control-character guard: 1" in body


def test_a_window_with_no_door_calls_prints_no_input_form_section(world, tmp_path):
    result = measure(world, tmp_path, [r for r in DOOR_ROWS if r[0] == "doc"])
    assert result["door_input"] == NO_INPUT_FORMS
    _, body = world.verb.render(result, 14, "usage.db", "cmd", NOW)
    assert "Door calls by input form" not in body


def test_door_calls_that_used_no_flag_count_zero_in_every_input_form(world, tmp_path):
    result = measure(world, tmp_path, DOOR_ROWS)
    assert result["door_input"] == NO_INPUT_FORMS
    _, body = world.verb.render(result, 14, "usage.db", "cmd", NOW)
    assert "- with `--text`: 0 (0 failed)" in body


def verb_row(action, session, outcome="success", days_ago=1):
    """A call of `codescout doc get|find|create|update`: the door's row with `_door.via` = `doc-verb`."""
    body = {"action": action, "_door": {"via": "doc-verb", "text": [], "encoded": False}}
    return ("call:doc", stamp(days_ago), json.dumps(body), session, outcome)


VERB_ROWS = [
    verb_row("get", "s1"),
    verb_row("create", "s2", outcome="recoverable_error"),
    door_row("get", "s3"),  # the JSON form: no `via`
    verb_row("get", "s9", days_ago=30),  # outside the window: not counted
    # No session id: a hook (the Stop hook's `doc find`), a script or a shell. It is a door call and a
    # short-form call, but no agent made it, so it is counted apart.
    verb_row("find", None),
    verb_row("find", None, outcome="recoverable_error"),
]

SHORT_FORM_LINE = "- of which by the short form (`codescout doc get|find|create|update`): "


def test_it_counts_the_short_form_apart_from_the_json_form(world, tmp_path):
    result = measure(world, tmp_path, VERB_ROWS)
    assert result["door"]["calls"] == 5, "a verb call is a door call too, with or without a session id"
    assert result["door_input"]["short_form_calls"] == 2, "only a call that has a session id is an agent's"
    assert result["door_input"]["short_form_failed"] == 1
    assert result["door_input"]["short_form_no_session"] == 2, "the calls with no session id, failed ones included"


def test_the_door_headline_names_the_calls_that_have_no_session_id(world, tmp_path):
    result = measure(world, tmp_path, VERB_ROWS)
    assert result["door"]["no_session"] == 2, "every door row with no session id, failed ones included"
    _, body = world.verb.render(result, 14, "usage.db", "cmd", NOW)
    assert "5 calls from 3 root sessions, 2 failed." in body, "the total is unchanged"
    assert "Of the door calls, 2 have no session id (a hook, a script or a shell) and 3 come from agents." in body


def test_a_window_whose_door_calls_all_have_a_session_id_prints_no_such_line(world, tmp_path):
    _, body = world.verb.render(measure(world, tmp_path, DOOR_ROWS), 14, "usage.db", "cmd", NOW)
    assert "have no session id" not in body


def test_the_door_rate_per_day_counts_the_calls_that_have_a_session_id(world, tmp_path):
    rows = [door_row("get", "s1", days_ago=1), door_row("get", None, days_ago=1), door_row("get", None, days_ago=1)]
    _, body = world.verb.render(measure(world, tmp_path, rows, days=2), 2, "usage.db", "cmd", NOW)
    assert "through the door 0.50 (the calls with a session id; window of 2.0 days)" in body


def test_the_short_form_line_is_in_the_rendered_entry(world, tmp_path):
    _, body = world.verb.render(measure(world, tmp_path, VERB_ROWS), 14, "usage.db", "cmd", NOW)
    assert SHORT_FORM_LINE + "2 (1 failed)" in body
    assert "- short-form calls with no session id (a hook, a script or a shell; not counted above): 2" in body


def test_the_short_form_failed_count_is_named_a_floor_because_early_failures_leave_no_row(world, tmp_path):
    _, body = world.verb.render(measure(world, tmp_path, VERB_ROWS), 14, "usage.db", "cmd", NOW)
    assert "writes no row" in body and "is a floor" in body
    assert "`--semantic`" in body


def test_a_window_with_door_calls_and_none_from_a_verb_prints_zero_for_the_short_form(world, tmp_path):
    _, body = world.verb.render(measure(world, tmp_path, DOOR_ROWS), 14, "usage.db", "cmd", NOW)
    assert SHORT_FORM_LINE + "0 (0 failed)" in body
