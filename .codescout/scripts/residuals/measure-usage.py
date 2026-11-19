"""Count doc actions called through MCP and runs of codescout py, and file the numbers.

Counts, in this checkout's usage.db, the `doc` actions called through MCP and the runs of
`codescout py`, `codescout call doc` and `codescout box`, and files them as a measurement.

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
import sqlite3
import sys

import codescout

REFUSAL = "NOT DONE — "
DEFAULT_DB = ".codescout/usage.db"
DIRECTION = "memory-and-surface"
SOURCE = "docs/superpowers/specs/2026-11-17-python-script-runner-design.md"
# A run_command whose command text holds the phrase. A command can hold more than one phrase, so
# the counts overlap and are not summed.
PHRASES = (
    ("codescout py", "codescout py"),
    ("codescout call doc", "codescout call doc"),
    ("codescout box", "codescout box"),
)


class Refusal(Exception):
    """The verb refuses to measure or file; the message is the reason."""


def _command_clause():
    return "case when json_valid(input_json) then json_extract(input_json, '$.command') end"


def measure(conn, since):
    """The numbers for the rows of `tool_calls` called at or after `since` (UTC, `YYYY-MM-DD HH:MM:SS`)."""
    first_ever = conn.execute("select min(called_at) from tool_calls").fetchone()[0]
    rows, sessions, first, last = conn.execute(
        "select count(*), count(distinct cc_session_id), min(called_at), max(called_at) "
        "from tool_calls where called_at >= ?",
        (since,),
    ).fetchone()
    tools = dict(
        conn.execute(
            "select tool_name, count(*) from tool_calls where called_at >= ? "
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
        "select count(distinct cc_session_id) from tool_calls where tool_name = 'doc' and called_at >= ?",
        (since,),
    ).fetchone()[0]
    runs = {}
    command = _command_clause()
    for label, phrase in PHRASES:
        calls, distinct = conn.execute(
            f"select count(*), count(distinct cc_session_id) from tool_calls "
            f"where tool_name = 'run_command' and called_at >= ? and {command} like ?",
            (since, f"%{phrase}%"),
        ).fetchone()
        runs[label] = {"runs": calls, "sessions": distinct}
    return {
        "since": since,
        "first_row_in_database": first_ever,
        "rows": rows,
        "sessions": sessions,
        "first": first,
        "last": last,
        "tools": tools,
        "doc_actions": doc_actions,
        "doc_sessions": doc_sessions,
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
        f"{result['sessions']} sessions. The first row of the whole database is from {result['first_row_in_database']}.",
        "",
        f"**`doc` through MCP:** {doc_total} calls from {result['doc_sessions']} sessions. By `action`:",
        "",
    ]
    lines += [f"- {name}: {count}" for name, count in result["doc_actions"].items()] or ["- none"]
    lines += [
        "",
        f"**`run_command`:** {result['run_command']} calls. Those whose command text holds the phrase:",
        "",
    ]
    lines += [
        f"- `{label}`: {data['runs']} runs from {data['sessions']} sessions"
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
        "- The `run_command` counts match the text of the command. A call through a shell variable, "
        "through `python -m`, through a script that calls codescout, or made by a verb is not counted, "
        "so each count is a lower bound. The counts overlap: a command with two phrases is in both.",
        "- A row whose `input_json` is missing or is not valid JSON has no `action` and is counted "
        "as `(no action)`.",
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
