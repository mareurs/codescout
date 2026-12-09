"""List what is still open in a sprint box and print the command that places each entry.

Read-only: the verb creates, updates and closes nothing. It reads the box through the core,
`codescout box <address> list --json`, and prints; a person or an agent runs the commands it prints.
The address `<box>/<collection>` is the one the verb runs under (`codescout.box.key()`).

    codescout box <address> sweep

Output:
  - `nothing open in <address>; run: codescout box <address> end, then the git line it prints` when no entry
    is open (`end` writes `ended:` into the readme and removes the copy of this verb and the state folder);
  - otherwise `<n> open in <address>:`, then for each kind present (decision, invariant, lesson, residual,
    bug, note, then any other kind) a header `<kind> (<count>)`, with a hint where the destination asks
    something of the entry, and one line per open entry,
    `  codescout box <address> <command>  # <title>`. A kind with no destination prints
    `  # <title> (kind <kind>: sweep.py has no destination for it)`.
  - what `end` will refuse, after the open entries: `stuck (<n>)`, an entry whose status the readme does not
    declare (it is neither open nor terminal), and `unjudged (<n>)`, a file the core cannot read as an entry.
    With no open entry the first line is `nothing open in <address>, but end will refuse:`.
A refusal (`NOT DONE — <reason>`, exit 2): the core could not list the box, its answer holds no `entries`
list, or the verb was given an argument.
"""
import os
import re
import shlex
import sys

import codescout

REFUSAL = "NOT DONE — "
# The statuses the readme declares terminal; `open` is the one status that is not.
TERMINAL = ("done", "promoted", "dropped")
# The print order: what must be decided first comes first, the notes that need no place come last.
GROUPS = ("decision", "invariant", "lesson", "residual", "bug", "note")
# kind -> the command after `codescout box <address> `, with `{key}` for the quoted entry key. A promote
# to a box files a new entry that holds the text; `--to-file` would only note a path and move no text.
COMMANDS = {
    "decision": "promote {key} --to adr --kind decision",
    "invariant": "promote {key} --to laws --kind law",
    "lesson": "promote {key} --to laws --kind gotcha",
    "residual": "promote {key} --to residuals --kind residual",
    "bug": "promote {key} --to bugs --kind bug",
    "note": "close {key} done",
}
# A group header may say what the destination asks of the entry, which `promote` cannot check.
HINTS = {
    "decision": " — adr needs a **Scope:** line and an **Unanchored:** line; check with codescout box adr check",
}


def command_for(kind, key):
    """The command that places an entry of `kind`, or None when the kind has no destination."""
    template = COMMANDS.get(kind)
    return template.format(key=shlex.quote(key)) if template else None


def _one_line(text):
    return re.sub(r"\s+", " ", str(text)).strip()


def sweep_lines(box, entries, unjudged=()):
    """The lines to print for the entries of the box `box`, and for the `unjudged` files, as (path, why)."""
    open_entries = [e for e in entries if e.get("status") == "open"]
    stuck = [e for e in entries if e.get("status") not in ("open", *TERMINAL)]
    if not (open_entries or stuck or unjudged):
        return [f"nothing open in {box}; run: codescout box {box} end, then the git line it prints"]
    by_kind = {}
    for e in open_entries:
        by_kind.setdefault(e.get("kind"), []).append(e)
    order = [k for k in GROUPS if k in by_kind] + [k for k in by_kind if k not in GROUPS]
    if open_entries:
        lines = [f"{len(open_entries)} open in {box}:"]
    else:
        lines = [f"nothing open in {box}, but end will refuse:"]
    for kind in order:
        group = by_kind[kind]
        lines.append(f"{kind} ({len(group)}){HINTS.get(kind, '')}")
        for e in group:
            title = _one_line(e.get("title", ""))
            command = command_for(kind, str(e.get("key", "")))
            if command:
                lines.append(f"  codescout box {box} {command}  # {title}")
            else:
                lines.append(f"  # {title} (kind {kind}: sweep.py has no destination for it)")
    if stuck:
        lines.append(f"stuck ({len(stuck)}) — end refuses a status the readme does not declare")
        for e in stuck:
            key = shlex.quote(str(e.get("key", "")))
            lines.append(
                f"  # {_one_line(e.get('title', ''))} (status {_one_line(e.get('status'))}; "
                f"close it: codescout box {box} close {key} done|dropped)"
            )
    if unjudged:
        lines.append(f"unjudged ({len(unjudged)}) — end refuses a file it cannot read as an entry")
        for path, why in unjudged:
            lines.append(f"  # {_one_line(path)} ({_one_line(why)})")
    return lines


def _unjudged(answer):
    """The files the core could not read as entries, as (path, why): its `unparsed` and `unread` lists."""
    files = [(str(p), "does not parse as an entry") for p in answer.get("unparsed") or []]
    for item in answer.get("unread") or []:
        if isinstance(item, dict):
            files.append((str(item.get("path", "")), str(item.get("reason", "cannot be read"))))
    return files


def main(argv=None):
    args = sys.argv[1:] if argv is None else argv
    if args:
        print(f"{REFUSAL}sweep takes no arguments, and `{args[0]}` was given; usage: codescout box <key> sweep")
        return 2
    box = codescout.box.key()
    # The core finds a box from the working directory unless told the project, and the verb starts
    # wherever the caller did: `codescout box --project <main> <key> sweep` must read <main>.
    project = os.environ.get("CODESCOUT_PROJECT")
    where = ["--project", project] if project else []
    try:
        answer = codescout.run("box", *where, box, "list", "--json")
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    entries = answer.get("entries") if isinstance(answer, dict) else None
    if not isinstance(entries, list):
        print(f"{REFUSAL}`codescout box {box} list --json` returned no `entries` list")
        return 2
    print("\n".join(sweep_lines(box, entries, _unjudged(answer))))
    return 0


if __name__ == "__main__":
    sys.exit(main())
