"""Count doc actions called through MCP and runs of codescout py, and file the numbers.

Counts, in this checkout's usage.db, the `doc` actions called through MCP, the `doc` calls made through
the door (`tool_name 'call:doc'`, written by `codescout call`) in a section of their own, and the runs of
`codescout py`, `codescout call doc` and `codescout box`, and files them as a measurement. Sessions are
root sessions: a subagent counts under its root. A run is a command that starts with the phrase; a row that
only names it is a mention.

Usage: codescout box residuals measure-usage [--days N | --since DATE] [--exclude-session ID]... [--db PATH] [--dry-run]

`--days` is the window, 14 by default. `--since` starts the window at a UTC date (`YYYY-MM-DD`) or time
(`'YYYY-MM-DD HH:MM:SS'`) instead, for a window that begins on the day a path became available; it
excludes `--days`. `--exclude-session` names a root session whose rows, and those of its subagents, are
left out of every count (repeat it for more); the entry names the sessions and how many rows it removed.
The entry gives the rate per day of the window. `--db` names another usage.db; the default is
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
DEFAULT_DAYS = 14
DIRECTION = "memory-and-surface"
# The `tool_name` of a call through `codescout call doc`: the door writes it, the MCP server never does.
DOOR_TOOL = "call:doc"
# Every door row's `tool_name` starts with this (`call:<tool>`); no MCP tool carries it. The window
# counts and the tool list leave out all of them, not only `call:doc`.
DOOR_ROW = "substr(tool_name, 1, 5) = 'call:'"
# A native Read/Edit/Write that `codescout box at` saw is a `native:<Tool>` row; no MCP tool carries
# it either, and the window counts and the tool list leave it out.
NATIVE_ROW = "substr(tool_name, 1, 7) = 'native:'"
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



def exclusion(sessions):
    """The SQL and the parameters that leave out every row of the given root sessions.

    A subagent counts under its root session, so excluding the root excludes its subagents. A row with
    no session id is never excluded: `coalesce` keeps it where a bare `not in` would drop it.
    """
    if not sessions:
        return "", ()
    marks = ", ".join("?" for _ in sessions)
    return f" and coalesce({ROOT_SESSION}, '') not in ({marks})", tuple(sessions)


def measure(conn, since, exclude=()):
    """The numbers for the rows of `tool_calls` called at or after `since` (UTC, `YYYY-MM-DD HH:MM:SS`).

    `exclude` names root sessions whose rows are left out of every count of the window; the rows left
    out are counted apart, in `excluded`.
    """
    excluded_sessions = list(dict.fromkeys(exclude))
    ex, ex_params = exclusion(excluded_sessions)
    first_ever = conn.execute("select min(called_at) from tool_calls").fetchone()[0]
    rows, session_ids, sessions, first, last = conn.execute(
        f"select count(*), count(distinct cc_session_id), count(distinct {ROOT_SESSION}), "
        f"min(called_at), max(called_at) from tool_calls where called_at >= ? and not ({DOOR_ROW}) and not ({NATIVE_ROW}){ex}",
        (since, *ex_params),
    ).fetchone()
    tools = dict(
        conn.execute(
            f"select tool_name, count(*) from tool_calls where called_at >= ? and not ({DOOR_ROW}) and not ({NATIVE_ROW}){ex} "
            "group by tool_name order by count(*) desc, tool_name",
            (since, *ex_params),
        ).fetchall()
    )
    doc_actions = dict(
        conn.execute(
            "select coalesce(case when json_valid(input_json) then json_extract(input_json, '$.action') end, "
            f"'(no action)'), count(*) from tool_calls where tool_name = 'doc' and called_at >= ?{ex} "
            "group by 1 order by count(*) desc, 1",
            (since, *ex_params),
        ).fetchall()
    )
    doc_sessions = conn.execute(
        f"select count(distinct {ROOT_SESSION}) from tool_calls where tool_name = 'doc' and called_at >= ?{ex}",
        (since, *ex_params),
    ).fetchone()[0]
    runs = {label: {"runs": 0, "sessions": set(), "mentions": 0} for label, _ in PHRASES}
    command = _command_clause()
    rows_with_command = conn.execute(
        f"select {ROOT_SESSION}, {command} from tool_calls "
        f"where tool_name = 'run_command' and called_at >= ? and {command} like '%codescout%'{ex}",
        (since, *ex_params),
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
    door_calls, door_sessions, door_failed, door_no_session = conn.execute(
        f"select count(*), count(distinct {ROOT_SESSION}), coalesce(sum(outcome != 'success'), 0), "
        "coalesce(sum(cc_session_id is null), 0) "
        f"from tool_calls where tool_name = ? and called_at >= ?{ex}",
        (DOOR_TOOL, since, *ex_params),
    ).fetchone()
    door_actions = dict(
        conn.execute(
            "select coalesce(case when json_valid(input_json) then json_extract(input_json, '$.action') end, "
            f"'(no action)'), count(*) from tool_calls where tool_name = ? and called_at >= ?{ex} "
            "group by 1 order by count(*) desc, 1",
            (DOOR_TOOL, since, *ex_params),
        ).fetchall()
    )
    door = {
        "calls": door_calls,
        "sessions": door_sessions,
        "failed": door_failed,
        "no_session": door_no_session,
        "actions": door_actions,
    }
    door_unparsed = conn.execute(
        "select count(*) from tool_calls where tool_name = ? and called_at >= ? and json_valid(input_json) "
        f"and json_extract(input_json, '$._door.unparsed') is not null{ex}",
        (DOOR_TOOL, since, *ex_params),
    ).fetchone()[0]
    text_present = "coalesce(json_array_length(json_extract(input_json, '$._door.text')), 0) > 0"
    short_form = "json_extract(input_json, '$._door.via') = 'doc-verb'"
    # A short-form call with no session id was made by a hook, a script or a shell, not by an agent
    # (the Stop hook's `doc find` writes one at every Stop), so it must not count as agent use.
    agent_short_form = f"({short_form} and cc_session_id is not null)"
    door_input = dict(
        zip(
            (
                "text_calls",
                "text_failed",
                "encoded_calls",
                "guard_refusals",
                "short_form_calls",
                "short_form_failed",
                "short_form_no_session",
            ),
            conn.execute(
                f"select coalesce(sum({text_present}), 0), "
                f"coalesce(sum({text_present} and outcome != 'success'), 0), "
                "coalesce(sum(json_extract(input_json, '$._door.encoded') = 1), 0), "
                "coalesce(sum(error_msg like '%decoded from an escape%'), 0), "
                f"coalesce(sum({agent_short_form}), 0), "
                f"coalesce(sum({agent_short_form} and outcome != 'success'), 0), "
                f"coalesce(sum({short_form} and cc_session_id is null), 0) "
                f"from tool_calls where tool_name = ? and called_at >= ? and json_valid(input_json){ex}",
                (DOOR_TOOL, since, *ex_params),
            ).fetchone(),
        )
    )
    other_door_calls = conn.execute(
        f"select count(*) from tool_calls where called_at >= ? and {DOOR_ROW} and tool_name != ?{ex}",
        (since, DOOR_TOOL, *ex_params),
    ).fetchone()[0]
    excluded_rows = 0
    if excluded_sessions:
        marks = ", ".join("?" for _ in excluded_sessions)
        excluded_rows = conn.execute(
            f"select count(*) from tool_calls where called_at >= ? and coalesce({ROOT_SESSION}, '') in ({marks})",
            (since, *excluded_sessions),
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
        "door_unparsed": door_unparsed,
        "door_input": door_input,
        "other_door_calls": other_door_calls,
        "excluded": {"sessions": excluded_sessions, "rows": excluded_rows},
        "run_command": tools.get("run_command", 0),
        "runs": runs,
    }


def span_days(since, now):
    """The length of the window in days: from `since` (UTC text) to `now`."""
    start = datetime.datetime.strptime(since, "%Y-%m-%d %H:%M:%S")
    return (now.replace(tzinfo=None) - start).total_seconds() / 86400


def excluded_lines(result):
    """The paragraph that names the excluded root sessions, or nothing when none was excluded."""
    excluded = result["excluded"]
    if not excluded["sessions"]:
        return []
    named = ", ".join(f"`{session}`" for session in excluded["sessions"])
    return [f"**Excluded root sessions:** {named} ({excluded['rows']} rows in the window).", ""]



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
        *excluded_lines(result),
        f"**`doc` through MCP:** {doc_total} calls from {result['doc_sessions']} root sessions. By `action`:",
        "",
    ]
    lines += [f"- {name}: {count}" for name, count in result["doc_actions"].items()] or ["- none"]
    door = result["door"]
    if door["calls"]:
        lines += [
            "",
            f"**`doc` through the door (`codescout call doc` and the short form):** {door['calls']} calls from "
            f"{door['sessions']} root sessions, {door['failed']} failed. By `action`:",
            "",
        ]
        lines += [f"- {name}: {count}" for name, count in door["actions"].items()]
        if door["no_session"]:
            lines += [
                "",
                f"Of the door calls, {door['no_session']} have no session id (a hook, a script or a shell) and "
                f"{door['calls'] - door['no_session']} come from agents.",
            ]
    else:
        lines += ["", "**`doc` through the door (`codescout call doc` and the short form):** none."]
    if door["calls"]:
        door_input = result["door_input"]
        lines += [
            "",
            "**Door calls by input form:**",
            "",
            f"- with `--text`: {door_input['text_calls']} ({door_input['text_failed']} failed)",
            f"- with `--encoded`: {door_input['encoded_calls']}",
            f"- refused by the control-character guard: {door_input['guard_refusals']}",
            f"- of which by the short form (`codescout doc get|find|create|update`): {door_input['short_form_calls']} "
            f"({door_input['short_form_failed']} failed)",
            f"- short-form calls with no session id (a hook, a script or a shell; not counted above): "
            f"{door_input['short_form_no_session']}",
            "",
            "A short-form verb that fails before it reaches the door (the `--semantic` embedder check, an "
            "invalid `--extra`, a stdin error) writes no row, so the short form's failed count is a floor.",
        ]
    if result.get("door_unparsed"):
        lines += [
            "",
            f"**Door calls whose input was not JSON:** {result['door_unparsed']} (failed calls of the input "
            "stage, counted in `failed` above; they are not tool errors and have no `action`).",
        ]
    if result["other_door_calls"]:
        lines += [
            "",
            f"**Other door calls:** {result['other_door_calls']} calls through the door to tools other than `doc` "
            "(`call:<tool>` rows). They are in neither the window counts nor the lists above.",
        ]
    span = span_days(result["since"], now)
    if span > 0:
        lines += [
            "",
            f"**Rate per day:** `doc` through MCP {doc_total / span:.2f}, through the door "
            f"{(door['calls'] - door['no_session']) / span:.2f} (the calls with a session id; "
            f"window of {span:.1f} days).",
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
        "- The door records a call from the parse of its input onward. An input that is not JSON, a control "
        "character decoded from an escape, and a `--text` source that cannot be read are failed rows; a row "
        "whose input was not JSON has no `action` and is counted as `(no action)`. A call refused before the tool "
        "without a row (an unknown tool, input that is not an object, a `workspace` key, no project) and a run "
        "that never starts are not rows. The window "
        "counts and the tool list above are MCP calls only; the door rows are in their own section. "
        "A binary built before the door recorded usage writes no door row, so \"none\" there may be "
        "\"not recorded\".",
    ]
    return title, "\n".join(lines) + "\n"


def parse_since(text):
    """`--since` as the UTC text `YYYY-MM-DD HH:MM:SS`: a date alone means midnight."""
    for pattern in ("%Y-%m-%d %H:%M:%S", "%Y-%m-%d"):
        try:
            return datetime.datetime.strptime(text, pattern).strftime("%Y-%m-%d %H:%M:%S")
        except ValueError:
            continue
    raise Refusal(f"--since {text!r} is not a UTC date or time: use YYYY-MM-DD or 'YYYY-MM-DD HH:MM:SS'")


def parse_args(argv):
    parser = argparse.ArgumentParser(prog=f"codescout box {codescout.box.key()} measure-usage", add_help=True)
    parser.add_argument("--days", type=int, default=None)
    parser.add_argument("--since", default=None)
    parser.add_argument("--exclude-session", action="append", default=[])
    parser.add_argument("--db", default=None)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args(argv)
    if args.days is not None and args.since is not None:
        raise Refusal("--days and --since both set the start of the window; give one")
    if args.days is None:
        args.days = DEFAULT_DAYS
    if args.days < 1:
        raise Refusal("--days must be 1 or more")
    args.since_text = parse_since(args.since) if args.since is not None else None
    if any(not session.strip() for session in args.exclude_session):
        raise Refusal("--exclude-session needs a non-empty root session id")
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
    if args.since_text is not None:
        since = args.since_text
        if span_days(since, now) <= 0:
            raise Refusal(f"--since {args.since!r} is not in the past")
        days = round(span_days(since, now), 1)
    else:
        since = (now - datetime.timedelta(days=args.days)).strftime("%Y-%m-%d %H:%M:%S")
        days = args.days
    conn, label = open_db(args)
    try:
        result = measure(conn, since, args.exclude_session)
    except sqlite3.Error as e:
        raise Refusal(f"the usage database could not be read: {e}")
    finally:
        conn.close()
    command_line = f"codescout box {codescout.box.key()} measure-usage " + " ".join(argv)
    title, body = render(result, days, label, command_line.strip(), now)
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
