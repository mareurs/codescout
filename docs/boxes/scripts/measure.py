"""File the numbers of the runtime experiment: grown boxes, closure per week, root-first sessions.

Counts three things about the root ledger `runtime/runtime` and files them as one `measurement` entry
that names the method, the window and the blind spot of each number:

- Emergence: collection readmes under `docs/boxes/` with the line `**Grown from:** [[runtime-runtime]]`
  (or `[[runtime]]`), entries that left `runtime/runtime` as `promoted` in the window, and
  `decision` entries with `not_a_box` and no `archived:` line.
- Closure: per ISO week, the entries opened and closed (from the `log:` of each entry), the net open
  count at the end of the week, and the age of the oldest open entry.
- Navigation: from `usage.db`, the root sessions whose first `call:box` row is the root view (key `null`,
  verb `open`), the `call:box` rows whose refusal says `no collection`, and the `memory` rows with
  `box: "runtime"`.

Usage: codescout box runtime/runtime measure [--days N] [--dry-run] [--db PATH]

Run it as a verb of the root ledger (`codescout box runtime/runtime measure`), which commits the entry it
files.
The key-less `codescout box measure` runs it as a root verb, which commits nothing, so it refuses to
file there; its `--dry-run` works in both forms.

`--days` is the window, 30 by default. `--db` names another usage.db; the default is the `.codescout/usage.db`
of this checkout, or of its main checkout when this is a linked worktree. `--dry-run` prints the entry and files nothing.

The ledger files and the database are opened read-only. The entry is created through
`codescout.doc.create`, the one write door; this verb opens no file for writing.

Output: the new entry's key on one line (with `--dry-run`, the title and body that would be filed).
A refusal prints `NOT DONE — <reason>; <remedy>` and exits 2.
"""
import argparse
import datetime
import json
import os
import pathlib
import re
import sqlite3
import sys

import codescout

REFUSAL = "NOT DONE — "
DEFAULT_DB = ".codescout/usage.db"
DEFAULT_DAYS = 30
BOXES = "docs/boxes"
# A folder of a collection that holds no collection: attached files of an entry, and verbs.
SUPPORT_FOLDERS = {"files", "scripts"}
# The address of the root ledger, which `codescout box runtime/runtime measure` runs under.
LEDGER_KEY = "runtime/runtime"
TOPIC = "runtime-experiment"
# The terminal statuses of the `runtime` ledger when its readme cannot be read; the readme's
# `statuses:` block is read first ([`terminal_statuses`]). Any other status is open.
TERMINAL = frozenset({"done", "promoted", "dropped", "superseded"})
NOT_ENTRIES = {"readme.md", "index.md", "statistics.md"}
# A readme cites the root ledger by its readme key, `runtime-runtime`, or by its box, `runtime`.
GROWN_FROM = re.compile(r"^\*\*Grown from:\*\*.*\[\[runtime(?:-runtime)?\]\]", re.MULTILINE)
LOG_ITEM = re.compile(r"^(\d{4}-\d{2}-\d{2}) (.+) (\S+)$")
DATE = "%Y-%m-%d"


class Refusal(Exception):
    """The verb refuses to measure or file; the message is the reason and the remedy."""


# ---------------------------------------------------------------------------------------------
# The ledger files


def _unquote(value):
    value = value.strip()
    if len(value) >= 2 and value[0] == value[-1] == "'":
        return value[1:-1].replace("''", "'")
    if len(value) >= 2 and value[0] == value[-1] == '"':
        return value[1:-1]
    return value


def parse_frontmatter(text):
    """The top-level keys of a frontmatter block as `{key: text}`, and its `log` items as a list.

    Not a YAML parser: it reads `key: value` lines and the `- item` lines under `log:`, which is the
    whole of what this verb needs. Returns `None` for a file with no frontmatter block.
    """
    lines = text.split("\n")
    if not lines or lines[0].strip() != "---":
        return None
    end = None
    for i in range(1, len(lines)):
        if lines[i].strip() == "---":
            end = i
            break
    if end is None:
        return None
    fields, log, in_log = {}, [], False
    for line in lines[1:end]:
        if in_log and line.lstrip().startswith("- "):
            log.append(_unquote(line.lstrip()[2:]))
            continue
        in_log = False
        if not line or line[0] in " \t#-" or ":" not in line:
            continue
        key, _, value = line.partition(":")
        if key == "log":
            in_log = value.strip() == ""
            continue
        fields[key] = _unquote(value)
    return fields, log


def parse_log_item(text):
    """`(date, kind, from_status, to_status)` for a log line, or `None` when it does not read.

    The grammar is `<date> <status> created <actor>`, `<date> <from> -> <to> <actor>` and
    `<date> <status> confirmed <actor>`; a `confirmed` item changes nothing and is left out (`None`).
    """
    match = LOG_ITEM.match(text)
    if not match:
        return None
    try:
        date = datetime.datetime.strptime(match.group(1), DATE).date()
    except ValueError:
        return None
    event = match.group(2)
    if " -> " in event:
        before, _, after = event.partition(" -> ")
        return date, "changed", before, after
    if event.endswith(" created"):
        return date, "created", None, event[: -len(" created")]
    return None


def ledger_dir():
    """The root ledger's folder, repository-relative: the collection folder `codescout box` gives a
    verb of the root ledger, else (the key-less `codescout box measure`, which has no box variables)
    its place in the layout, `docs/boxes/runtime/runtime`."""
    try:
        return codescout.box.dir()
    except codescout.CodescoutError:
        return f"{BOXES}/{LEDGER_KEY}"

def terminal_statuses(root):
    """The statuses of class `terminal` in the `statuses:` block of the ledger's readme.

    The block is the one the box reads: `  <status>: <class>` lines under a top-level `statuses:`.
    When the readme is missing, has no such block or names no terminal status, the answer is
    [`TERMINAL`].
    """
    path = pathlib.Path(root) / ledger_dir() / "readme.md"
    try:
        lines = path.read_text(encoding="utf-8").split("\n")
    except (OSError, UnicodeDecodeError):
        return TERMINAL
    if not lines or lines[0].strip() != "---":
        return TERMINAL
    found, inside = set(), False
    for line in lines[1:]:
        if line.strip() == "---":
            break
        if line and line[0] not in " \t":
            inside = line.split(":", 1)[0].strip() == "statuses"
            continue
        if inside and ":" in line:
            name, _, cls = line.strip().partition(":")
            if _unquote(cls) == "terminal":
                found.add(_unquote(name))
    return frozenset(found) or TERMINAL



def read_entries(root):
    """The entries of the `runtime` ledger, from its folder: `(entries, unreadable)`.

    An entry is a dict with `name`, `status`, `entry_kind`, `not_a_box`, `archived` (the entry has an
    `archived:` line in its frontmatter) and `events` (the readable log items, oldest first).
    `unreadable` counts the files with no frontmatter block (not entries) and the entries with no
    readable log item. An archived entry is counted from its log like any other.
    """
    folder = pathlib.Path(root) / ledger_dir()
    entries, unreadable = [], 0
    for path in sorted(folder.glob("*.md")):
        if path.name in NOT_ENTRIES:
            continue
        try:
            parsed = parse_frontmatter(path.read_text(encoding="utf-8"))
        except (OSError, UnicodeDecodeError):
            parsed = None
        if parsed is None:
            unreadable += 1
            continue
        fields, log = parsed
        events = [e for e in (parse_log_item(item) for item in log) if e is not None]
        if not events:
            unreadable += 1
        entries.append(
            {
                "name": path.stem,
                "status": fields.get("status", ""),
                "entry_kind": fields.get("entry_kind", ""),
                "not_a_box": fields.get("not_a_box", ""),
                "archived": "archived" in fields,
                "events": events,
            }
        )
    return entries, unreadable


def grown_boxes(root):
    """The addresses of the collections under `docs/boxes/` whose readme holds a `Grown from` line for
    the root ledger, sorted.

    Only collection readmes (`docs/boxes/<box>/<folder…>/readme.md`, any depth) are read: a quoted line
    in an entry or a session log is no grown box, and a `readme.md` below a `files`, `scripts` or hidden
    folder is a file of an entry or a verb. A collection is named by the folders between `docs/boxes/`
    and its readme, joined by `/`.
    """
    base = pathlib.Path(root) / BOXES
    ledger = (pathlib.Path(root) / ledger_dir()).resolve()
    found = []
    for path in sorted(base.glob("*/**/readme.md")):
        folders = path.parent.relative_to(base).parts
        # `docs/boxes/scripts/` is the root verbs folder, not a box: nothing below it is a collection.
        if folders[0] == "scripts" or len(folders) < 2 or any(
            f in SUPPORT_FOLDERS or f.startswith(".") for f in folders[1:]
        ):
            continue
        if path.parent.resolve() == ledger:
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            continue
        if GROWN_FROM.search(text):
            found.append("/".join(folders))
    return found


def status_at(entry, day):
    """The status of `entry` at the end of `day` by its log, or `None` before its first item."""
    status = None
    for date, kind, _before, after in entry["events"]:
        if date > day:
            break
        status = after
    return status


def is_open(status, terminal=TERMINAL):
    return status is not None and status not in terminal


def week_spans(since, today):
    """`(label, first, last)` for each ISO week that overlaps `since`..`today`, clipped to that window."""
    monday = since - datetime.timedelta(days=since.weekday())
    spans = []
    while monday <= today:
        first = max(monday, since)
        last = min(monday + datetime.timedelta(days=6), today)
        year, week, _ = monday.isocalendar()
        spans.append((f"{year}-W{week:02d}", first, last))
        monday += datetime.timedelta(days=7)
    return spans


def closure(entries, since, today, terminal=TERMINAL):
    """The weekly opened, closed and net open counts, and the oldest entry still open."""
    weeks = []
    for label, first, last in week_spans(since, today):
        opened = closed = 0
        for entry in entries:
            for date, kind, before, after in entry["events"]:
                if not first <= date <= last:
                    continue
                if kind == "created" and is_open(after, terminal):
                    opened += 1
                elif kind == "changed" and after in terminal and is_open(before, terminal):
                    closed += 1
                elif kind == "changed" and is_open(after, terminal) and before in terminal:
                    opened += 1
        net = sum(1 for entry in entries if is_open(status_at(entry, last), terminal))
        weeks.append({"week": label, "first": first, "last": last, "opened": opened, "closed": closed, "net": net})
    oldest = None
    for entry in entries:
        if is_open(status_at(entry, today), terminal) and entry["events"]:
            age = (today - entry["events"][0][0]).days
            if oldest is None or age > oldest[1]:
                oldest = (entry["name"], age)
    return weeks, oldest


def emergence(root, entries, since, today):
    promoted = []
    for entry in entries:
        for date, kind, _before, after in entry["events"]:
            if kind == "changed" and after == "promoted" and since <= date <= today:
                promoted.append(entry["name"])
                break
    rejected = [
        entry["not_a_box"]
        for entry in entries
        if entry["entry_kind"] == "decision" and entry["not_a_box"] and not entry["archived"]
    ]
    return {"grown": grown_boxes(root), "promoted": promoted, "rejected": rejected}


# ---------------------------------------------------------------------------------------------
# The usage database


def navigation(conn, since):
    """The root-first share, the `no collection` refusals and the memory writes into `runtime`."""
    have = {r[1] for r in conn.execute("pragma table_info(tool_calls)")}
    agent_client = (
        " and (client_name is null or client_name = 'door' or "
        "(client_name like 'door:%' and client_name not like 'door:hook%'))"
        if "client_name" in have
        else ""
    )
    not_hook_caller = " and not (json_valid(input_json) and json_extract(input_json, '$.caller') is not null)"
    first = {}
    rows = conn.execute(
        "select cc_session_id, input_json from tool_calls where tool_name = 'call:box' and called_at >= ? "
        f"and cc_session_id is not null{agent_client} order by called_at, id",
        (since,),
    ).fetchall()
    for session, input_json in rows:
        if session in first:
            continue
        try:
            data = json.loads(input_json) if input_json else None
        except ValueError:
            data = None
        if isinstance(data, dict) and data.get("caller"):
            # A program (the SessionStart hook) called for itself: not the agent's call.
            continue
        first[session] = isinstance(data, dict) and data.get("key") is None and data.get("verb") == "open"
    refused = conn.execute(
        "select count(*) from tool_calls where tool_name = 'call:box' and called_at >= ? "
        f"and cc_session_id is not null{not_hook_caller}{agent_client} "
        "and coalesce(error_msg, '') like '%no collection%'",
        (since,),
    ).fetchone()[0]
    memory = conn.execute(
        "select count(*) from tool_calls where tool_name = 'memory' and called_at >= ? "
        "and json_valid(input_json) and json_extract(input_json, '$.box') = 'runtime'",
        (since,),
    ).fetchone()[0]
    return {
        "sessions": len(first),
        "root_first": sum(1 for v in first.values() if v),
        "no_collection": refused,
        "memory_runtime": memory,
    }


def linked_main_root(git_root):
    """The main checkout a linked worktree at `git_root` names, or `None`.

    Reads the `gitdir:` line of the `.git` file, which has the shape `<main>/.git/worktrees/<name>`; a
    relative pointer is resolved against `git_root`. This is the file-system rule of
    `worktree_main_root` in `src/util/path_security.rs`.
    """
    dot_git = git_root / ".git"
    if not dot_git.is_file():
        return None
    try:
        text = dot_git.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return None
    for line in text.splitlines():
        if line.startswith("gitdir:"):
            gitdir = pathlib.Path(os.path.normpath(git_root / line[len("gitdir:"):].strip()))
            admin = gitdir.parent
            if admin.name == "worktrees" and admin.parent.name == ".git":
                return admin.parent.parent
            return None
    return None


def usage_root(root):
    """The folder whose `.codescout/usage.db` the door writes the rows of a project at `root` to, and how
    it was found: `(folder, how)`.

    The door's rule (`record_call` in `src/usage/door.rs`): the lock root is the nearest folder from
    `root` up to the git root (the nearest ancestor with a `.git`, else `root`) that holds
    `.codescout/project.toml`, else the git root; a lock root that is the git root of a linked worktree
    is replaced by the main checkout. `how` is `"door"` when the rule resolved the folder, and
    `"fallback"` when the git root has a `.git` file that names no linked worktree (a submodule, an
    unreadable pointer), so the main checkout could not be resolved and the git root stands in.
    """
    root = pathlib.Path(os.path.abspath(root))
    git_root = next((d for d in (root, *root.parents) if (d / ".git").exists()), root)
    lock_root = git_root
    for directory in (root, *root.parents):
        if (directory / ".codescout" / "project.toml").is_file():
            lock_root = directory
            break
        if directory == git_root:
            break
    if lock_root == git_root:
        main = linked_main_root(git_root)
        if main is not None:
            return main, "door"
        if (git_root / ".git").is_file():
            return lock_root, "fallback"
    return lock_root, "door"


def open_db(args):
    """`(connection or None, source, why)`. `source` is `None` for the database the door writes for this
    checkout, else `(path, chosen)` with `chosen` the text that says how the path was picked; `why` is the
    reason there is no connection."""
    root = os.environ.get("CODESCOUT_PROJECT", "")
    if args.db:
        path = pathlib.Path(args.db)
        source = (str(path), "chosen by `--db`")
    else:
        folder, how = usage_root(root)
        path = folder / DEFAULT_DB
        source = (
            None
            if how == "door"
            else (
                str(path),
                "chosen by fallback: the `.git` file of this checkout names no linked worktree, so no main "
                "checkout was resolved",
            )
        )
    if not path.is_file():
        return None, source, f"no usage database at {path}"
    return sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True), source, None


# ---------------------------------------------------------------------------------------------
# The entry


def render(numbers, since, today, days, source, command_line):
    emerge, (weeks, oldest), unreadable, nav, nav_why = (
        numbers["emergence"],
        numbers["closure"],
        numbers["unreadable"],
        numbers["navigation"],
        numbers["navigation_why"],
    )
    window = f"{since.isoformat()} to {today.isoformat()} ({days} {'day' if days == 1 else 'days'}, UTC dates)"
    title = f"Runtime experiment numbers, {today.isoformat()}, {days} days"

    def names(items):
        return f" ({', '.join(items)})" if items else ""

    if source is None:
        read_text = (
            f"read `{DEFAULT_DB}`, the usage.db the door writes for this checkout (the main checkout's file "
            "when this is a linked worktree)"
        )
        blind_db = (
            "the rows of that database only: the door writes the rows of linked worktrees into it too, and "
            "the rows of other clones of the repository and of other machines are not in it."
        )
    else:
        read_text = f"read: {source[0]} ({source[1]})"
        blind_db = (
            "the rows of the file read only; whether the door writes that file for this checkout is not "
            "checked (the door writes the rows of linked worktrees into the main checkout's usage.db, and "
            "the rows of other clones of the repository and of other machines into no file of this checkout)."
        )

    lines = [
        f"Filed by `{command_line}` on {today.isoformat()}. Window of every number: {window}.",
        "",
        "## Emergence",
        "",
        "Method: read the collection readmes `docs/boxes/<box>/<collection>/readme.md` for the line "
        "`**Grown from:** [[runtime-runtime]]` or `[[runtime]]`; read the `log:` of each `runtime/runtime` entry, archived ones included, "
        "for a change to `promoted`; read the `decision` entries of `runtime/runtime` with no `archived:` line for "
        "`not_a_box`.",
        f"Window: {window}. Grown boxes are counted as they stand now, not by date; promotions are "
        "counted by the date of their log line; rejections are counted as they stand now.",
        "",
        f"- grown boxes: {len(emerge['grown'])}{names(emerge['grown'])}",
        f"- promoted out of runtime in the window: {len(emerge['promoted'])}{names(emerge['promoted'])}",
        f"- rejected candidates: {len(emerge['rejected'])}{names(emerge['rejected'])}",
        "",
        "Blind spot: the files only. A box whose readme lacks the `Grown from` line is not counted, and "
        "neither is a promotion whose `log:` line was edited away. An entry created before this verb "
        "existed has no promotion history except its `log:`. A rejection in an archived entry is not "
        "counted.",
        "",
        "## Closure",
        "",
        "Method: read the `log:` of each `runtime/runtime` entry, archived ones included. An entry is opened by a "
        "`created` item with a "
        "non-terminal status (or a change from a terminal status to a non-terminal one) and closed by a "
        f"change to {', '.join(f'`{s}`' for s in sorted(numbers.get('terminal', TERMINAL)))} (the terminal "
        "statuses of the ledger's readme). An entry created with a terminal status "
        "is neither opened nor closed. The net open count at the end of a "
        "week is the number of entries whose last log item up to that day leaves them non-terminal.",
        f"Window: {window}, by ISO week; the first and last week are clipped to the window.",
        "",
    ]
    for week in weeks:
        lines.append(
            f"- {week['week']}: opened {week['opened']}, closed {week['closed']}, net open {week['net']} "
            f"(to {week['last'].isoformat()})"
        )
    lines.append(
        f"- oldest open entry: {oldest[0]}, {oldest[1]} days" if oldest else "- oldest open entry: none"
    )
    lines.append(f"- entries with no readable log: {unreadable}")
    lines += [
        "",
        "Blind spot: the `log:` lines only. An entry whose `log:` is missing, cut off or edited by hand is "
        "in none of these counts (it is named above); an entry created before this verb existed has only "
        "the history its `log:` holds; the status in the frontmatter is not read, so an edit that skipped "
        "the log is not seen.",
        "",
        "## Navigation",
        "",
        f"Method: {read_text}, table `tool_calls`. A session is a "
        "`cc_session_id` with at least one `call:box` row in the window; a subagent shares its parent's "
        "session id, so its box calls count under the root session. A session is root-first when its first "
        "such row has `key` null and verb `open`. A refusal is a "
        "`call:box` row whose `error_msg` holds `no collection`. A memory row is a `memory` row whose "
        "input has `box` equal to `runtime`, whatever its action (reads, lists and writes).",
        f"Window: {window}, by `called_at`.",
        "",
    ]
    if nav is None:
        lines.append(f"- not measured: {nav_why}")
    else:
        lines += [
            f"- root-first sessions: {nav['root_first']} of {nav['sessions']}",
            f"- box calls that named no collection: {nav['no_collection']}",
            f"- memory rows with box runtime (reads, lists and writes): {nav['memory_runtime']}",
        ]
    lines += [
        "",
        f"Blind spot: {blind_db} A subagent's call can be the first "
        "`call:box` row of its session, so a session whose "
        "subagent opened the root view first counts as root-first. A row that names a `caller` (the "
        "SessionStart hook of codescout-companion sets it when it opens the root view) is left out; a row "
        "written before the hook set it, or by an older binary, has the same `key` null and verb `open` as "
        "an agent's, so such a session counts as root-first even when the agent never opened the root view. A session that began before the "
        "window counts from its first row in the window. A row with no `cc_session_id` is left out. A `call:box` row exists only for a call "
        "made through the binary with `usage.db` present. The transcript count of \"where should this go\" "
        "is a manual probe and is not here.",
    ]
    return title, "\n".join(lines) + "\n"


class _Parser(argparse.ArgumentParser):
    """An argument parser whose error is one refusal line, not a usage block on stderr."""

    def error(self, message):
        raise Refusal(f"{message}; the flags are --days N, --db PATH and --dry-run (codescout box runtime/runtime measure --help)")



def parse_args(argv):
    parser = _Parser(prog="codescout box runtime/runtime measure", add_help=True)
    parser.add_argument("--days", type=int, default=DEFAULT_DAYS)
    parser.add_argument("--db", default=None)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args(argv)
    if args.days < 1:
        raise Refusal("--days must be 1 or more; give a whole number of days such as --days 30")
    return args


def _box_key():
    """The address this run has (`<box>/<collection>`), or `None` when it runs as a root verb (no box variables)."""
    try:
        return codescout.box.key()
    except codescout.CodescoutError:
        return None


def run(argv, now=None):
    """Measure and file (or print) the entry; return the exit code: 0, or 2 after a refusal."""
    try:
        return _run(argv, now)
    except Refusal as e:
        print(f"{REFUSAL}{e}")
        return 2
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}; read the error above and run the verb again")
        return 2


def _run(argv, now):
    args = parse_args(argv)
    if not args.dry_run and _box_key() != LEDGER_KEY:
        raise Refusal(
            "not run as a verb of the root ledger, so the entry would not be committed; "
            "run `codescout box runtime/runtime measure` (or add --dry-run to print it)"
        )
    now = now or datetime.datetime.now(datetime.timezone.utc)
    today = now.date()
    # The window is `days` dates ending today, both counted.
    since_day = today - datetime.timedelta(days=args.days - 1)
    root = os.environ.get("CODESCOUT_PROJECT", "")
    if not (pathlib.Path(root) / ledger_dir()).is_dir():
        raise Refusal(f"no ledger at {ledger_dir()}; create it with `codescout box new runtime --title Runtime`")
    entries, unreadable = read_entries(root)
    terminal = terminal_statuses(root)
    numbers = {
        "emergence": emergence(root, entries, since_day, today),
        "closure": closure(entries, since_day, today, terminal),
        "terminal": terminal,
        "unreadable": unreadable,
        "navigation": None,
        "navigation_why": "",
    }
    conn, source, why = open_db(args)
    if conn is None:
        numbers["navigation_why"] = why
    else:
        try:
            numbers["navigation"] = navigation(conn, since_day.strftime("%Y-%m-%d 00:00:00"))
        except sqlite3.Error as e:
            numbers["navigation_why"] = f"the usage database could not be read: {e}"
        finally:
            conn.close()
    command_line = ("codescout box runtime/runtime measure " + " ".join(argv)).strip()
    title, body = render(numbers, since_day, today, args.days, source, command_line)
    if args.dry_run:
        print(title)
        print()
        print(body)
        return 0
    created = codescout.doc.create(
        collection=codescout.box.key(),
        kind="measurement",
        title=title,
        extra={"topics": [TOPIC]},
        body=body,
        status="done",
    )
    key = created.get("key") if isinstance(created, dict) else None
    if not key:
        raise Refusal(f"the entry was created but the answer names no key: {created!r}; find it with `codescout box find`")
    print(key)
    return 0


def main(argv=None):
    return run(sys.argv[1:] if argv is None else argv)


if __name__ == "__main__":
    sys.exit(main())
