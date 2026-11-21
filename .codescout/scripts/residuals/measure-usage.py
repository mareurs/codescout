"""Count doc actions called through MCP and runs of codescout py, and file the numbers.

Counts, in this checkout's usage.db, the `doc` actions called through MCP, the `doc` calls made through
the door (`tool_name 'call:doc'`, written by `codescout call`) in a section of their own, and the runs of
`codescout py`, `codescout call doc` and `codescout box`, and files them as a measurement. Sessions are
root sessions: a subagent counts under its root. A run is a command that starts with the phrase; a row that
only names it is a mention.

Usage: codescout box residuals measure-usage [--days N] [--db PATH] [--dry-run]

`--days` is the window, 14 by default. `--db` names another usage.db; the default is
`.codescout/usage.db` of this checkout. `--dry-run` prints the entry and files nothing.

The database is opened read-only. The entry is created through `codescout.doc.create`, the one
write door; this verb opens no file for writing.

Output: the new entry's key on one line (with `--dry-run`, the title and body that would be filed).
A refusal prints `NOT DONE — <reason>` and exits 2.
"""
import argparse
import datetime
import os
import pathlib
import re
import sqlite3
import sys

import codescout

REFUSAL = "NOT DONE — "
DEFAULT_DB = ".codescout/usage.db"
DIRECTION = "memory-and-surface"
# The `tool_name` of a call through `codescout call doc`: the door writes it, the MCP server never does.
DOOR_TOOL = "call:doc"
# Every door row's `tool_name` starts with this (`call:<tool>`); no MCP tool carries it. The window
# counts and the tool list leave out all of them, not only `call:doc`.
DOOR_ROW = "substr(tool_name, 1, 5) = 'call:'"
SOURCE = "docs/superpowers/specs/2026-11-17-python-script-runner-design.md"
# A run_command whose command text holds the phrase is a mention. It is a run only when a part of
# the command starts with the phrase (see `invocations`). A command can hold more than one phrase,
# so the counts overlap and are not summed.
PHRASES = (
    ("codescout py", "codescout py"),
    ("codescout call doc", "codescout call doc"),
    ("codescout box", "codescout box"),
)
# `cc_session_id` is `<session>` for a main session and `<session>/<agent>` for a subagent.
ROOT_SESSION = (
    "case when instr(cc_session_id, '/') > 0 then substr(cc_session_id, 1, instr(cc_session_id, '/') - 1) "
    "else cc_session_id end"
)
_QUOTED = re.compile(r"\"(?:[^\"\\]|\\.)*\"|'[^']*'")
_PART_BREAK = re.compile(r"[;&|(\n]")
_ENV_ASSIGNMENT = re.compile(r"[A-Za-z_][A-Za-z0-9_]*=\S*$")


class Refusal(Exception):
    """The verb refuses to measure or file; the message is the reason."""


def _command_clause():
    return "case when json_valid(input_json) then json_extract(input_json, '$.command') end"


def invocations(command):
    """The phrase labels that `command` runs, as opposed to the ones it only names.

    Quoted text is dropped and so is everything after a heredoc marker. The rest is cut at `;`, `&`,
    `|`, `(` and a newline. A part runs a phrase when, after its `NAME=value` words, it starts with
    `codescout` (any directory) and the words of the phrase. This is a rule, not a proof for each row.
    """
    head = _QUOTED.sub('""', command).split("<<", 1)[0]
    found = set()
    for part in _PART_BREAK.split(head):
        words = part.split()
        while words and _ENV_ASSIGNMENT.match(words[0]):
            words = words[1:]
        if not words or os.path.basename(words[0]) != "codescout":
            continue
        for label, phrase in PHRASES:
            tail = phrase.split()[1:]
            if words[1 : 1 + len(tail)] == tail:
                found.add(label)
    return found



def measure(conn, since):
    """The numbers for the rows of `tool_calls` called at or after `since` (UTC, `YYYY-MM-DD HH:MM:SS`)."""
    first_ever = conn.execute("select min(called_at) from tool_calls").fetchone()[0]
    rows, session_ids, sessions, first, last = conn.execute(
        f"select count(*), count(distinct cc_session_id), count(distinct {ROOT_SESSION}), "
        f"min(called_at), max(called_at) from tool_calls where called_at >= ? and not ({DOOR_ROW})",
        (since,),
    ).fetchone()
    tools = dict(
        conn.execute(
            f"select tool_name, count(*) from tool_calls where called_at >= ? and not ({DOOR_ROW}) "
            "group by tool_name order by count(*) desc, tool_name",
            (since,),
        ).fetchall()
    )
    doc_actions = dict(
        conn.execute(
            "select coalesce(case when json_valid(input_json) then json_extract(input_json, '$.action') end, "
            "'(no action)'), count(*) from tool_calls where tool_name = 'doc' and called_at >= ? "
            "group by 1 order by count(*) desc, 1",
            (since,),
        ).fetchall()
    )
    doc_sessions = conn.execute(
        f"select count(distinct {ROOT_SESSION}) from tool_calls where tool_name = 'doc' and called_at >= ?",
        (since,),
    ).fetchone()[0]
    runs = {label: {"runs": 0, "sessions": set(), "mentions": 0} for label, _ in PHRASES}
    command = _command_clause()
    rows_with_command = conn.execute(
        f"select {ROOT_SESSION}, {command} from tool_calls "
        f"where tool_name = 'run_command' and called_at >= ? and {command} like '%codescout%'",
        (since,),
    ).fetchall()
    for session, text in rows_with_command:
        ran = invocations(text)
        for label, phrase in PHRASES:
            if label in ran:
                runs[label]["runs"] += 1
                runs[label]["sessions"].add(session)
            elif phrase in text:
                runs[label]["mentions"] += 1
    runs = {
        label: {"runs": data["runs"], "sessions": len(data["sessions"]), "mentions": data["mentions"]}
        for label, data in runs.items()
    }
    door_calls, door_sessions, door_failed = conn.execute(
        f"select count(*), count(distinct {ROOT_SESSION}), coalesce(sum(outcome != 'success'), 0) "
        "from tool_calls where tool_name = ? and called_at >= ?",
        (DOOR_TOOL, since),
    ).fetchone()
    door_actions = dict(
        conn.execute(
            "select coalesce(case when json_valid(input_json) then json_extract(input_json, '$.action') end, "
            "'(no action)'), count(*) from tool_calls where tool_name = ? and called_at >= ? "
            "group by 1 order by count(*) desc, 1",
            (DOOR_TOOL, since),
        ).fetchall()
    )
    door = {"calls": door_calls, "sessions": door_sessions, "failed": door_failed, "actions": door_actions}
    other_door_calls = conn.execute(
        f"select count(*) from tool_calls where called_at >= ? and {DOOR_ROW} and tool_name != ?",
        (since, DOOR_TOOL),
    ).fetchone()[0]
    return {
        "since": since,
        "first_row_in_database": first_ever,
        "rows": rows,
        "sessions": sessions,
        "session_ids": session_ids,
        "first": first,
        "last": last,
        "tools": tools,
        "doc_actions": doc_actions,
        "doc_sessions": doc_sessions,
        "door": door,
        "other_door_calls": other_door_calls,
        "run_command": tools.get("run_command", 0),
        "runs": runs,
    }


def render(result, days, db_label, command_line, now):
    """The title and the markdown body of the measurement entry."""
    title = f"Usage: doc actions through MCP and codescout py runs, {days} days to {now:%Y-%m-%d %H:%MZ}"
    doc_total = sum(result["doc_actions"].values())
    lines = [
        f"**Method:** read-only queries on the `tool_calls` table of `{db_label}`, rows called at or after "
        f"{result['since']} (UTC).",
        "",
        f"**Command:** `{command_line}`",
        "",
        f"**Window:** {result['first']} to {result['last']}: {result['rows']} calls from "
        f"{result['sessions']} root sessions ({result['session_ids']} session ids; a subagent has its own id "
        f"and counts under its root session). The first row of the whole database is from "
        f"{result['first_row_in_database']}.",
        "",
        f"**`doc` through MCP:** {doc_total} calls from {result['doc_sessions']} root sessions. By `action`:",
        "",
    ]
    lines += [f"- {name}: {count}" for name, count in result["doc_actions"].items()] or ["- none"]
    door = result["door"]
    if door["calls"]:
        lines += [
            "",
            f"**`doc` through the door (`codescout call doc`):** {door['calls']} calls from "
            f"{door['sessions']} root sessions, {door['failed']} failed. By `action`:",
            "",
        ]
        lines += [f"- {name}: {count}" for name, count in door["actions"].items()]
    else:
        lines += ["", "**`doc` through the door (`codescout call doc`):** none."]
    if result["other_door_calls"]:
        lines += [
            "",
            f"**Other door calls:** {result['other_door_calls']} calls through the door to tools other than `doc` "
            "(`call:<tool>` rows). They are in neither the window counts nor the lists above.",
        ]
    lines += [
        "",
        f"**`run_command`:** {result['run_command']} calls. Those that run the phrase, and the rows that only "
        "name it (a commit message, a search, a report):",
        "",
    ]
    lines += [
        f"- `{label}`: {data['runs']} runs from {data['sessions']} root sessions; {data['mentions']} mentions"
        for label, data in result["runs"].items()
    ]
    lines += [
        "",
        "**Tools called in the window:** "
        + ", ".join(f"{name} {count}" for name, count in list(result["tools"].items())[:12]),
        "",
        "**What the instrument cannot see:**",
        "",
        "- It records this machine only. It is not a sample of other users: its rows come from the "
        "checkouts and worktrees on this machine, which `project_root` names.",
        "- A run is a command, or a part of one cut at `;`, `&`, `|`, `(` or a newline, that starts with "
        "the phrase once quoted text and anything after a heredoc marker are dropped. A call through a "
        "shell variable, through `python -m`, through a wrapper script, through a script that calls "
        "codescout, or made by a verb is not counted, so each run count is a lower bound. The rule is "
        "a count, not a proof for each row. The counts overlap: a command with two phrases is in both.",
        "- A row whose `input_json` is missing or is not valid JSON has no `action` and is counted "
        "as `(no action)`.",
        "- The door records a call that reaches the tool. A call refused before the tool (an unknown tool, "
        "input that is not an object, no project) and a run that never starts are not rows. The window "
        "counts and the tool list above are MCP calls only; the door rows are in their own section. "
        "A binary built before the door recorded usage writes no door row, so \"none\" there may be "
        "\"not recorded\".",
    ]
    return title, "\n".join(lines) + "\n"


def parse_args(argv):
    parser = argparse.ArgumentParser(prog="codescout box residuals measure-usage", add_help=True)
    parser.add_argument("--days", type=int, default=14)
    parser.add_argument("--db", default=None)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args(argv)
    if args.days < 1:
        raise Refusal("--days must be 1 or more")
    return args


def open_db(args):
    root = os.environ.get("CODESCOUT_PROJECT", "")
    path = pathlib.Path(args.db) if args.db else pathlib.Path(root) / DEFAULT_DB
    if not path.is_file():
        raise Refusal(f"no usage database at {path}")
    label = args.db if args.db else DEFAULT_DB
    return sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True), label


def run(argv, now=None):
    args = parse_args(argv)
    now = now or datetime.datetime.now(datetime.timezone.utc)
    since = (now - datetime.timedelta(days=args.days)).strftime("%Y-%m-%d %H:%M:%S")
    conn, label = open_db(args)
    try:
        result = measure(conn, since)
    except sqlite3.Error as e:
        raise Refusal(f"the usage database could not be read: {e}")
    finally:
        conn.close()
    command_line = "codescout box residuals measure-usage " + " ".join(argv)
    title, body = render(result, args.days, label, command_line.strip(), now)
    if args.dry_run:
        print(title)
        print()
        print(body)
        return
    created = codescout.doc.create(
        collection=codescout.box.key(),
        kind="measurement",
        title=title,
        extra={"direction": DIRECTION, "source": SOURCE},
        body=body,
        status="done",
    )
    key = created.get("key") if isinstance(created, dict) else None
    if not key:
        raise Refusal(f"the entry was created but the answer names no key: {created!r}")
    print(key)


def main(argv=None):
    try:
        run(sys.argv[1:] if argv is None else argv)
    except Refusal as e:
        print(f"{REFUSAL}{e}")
        return 2
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
