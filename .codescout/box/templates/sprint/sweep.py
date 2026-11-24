"""List what is still open in a sprint box and print the command that places each entry.

Read-only: the verb creates, updates and closes nothing. It reads the box through the core,
`codescout box <key> list --json`, and prints; a person or an agent runs the commands it prints.

    codescout box <key> sweep

Output:
  - `nothing open in <box>; run: codescout box <box> end, then git rm -rq .codescout/box/scripts/<box> && rm -rf
    .codescout/box/state/<box>` when no entry is open (`end` archives the entries and leaves the copy of this
    verb and the state folder behind);
  - otherwise `<n> open in <box>:`, then for each kind present (decision, invariant, lesson, residual,
    bug, note, then any other kind) a header `<kind> (<count>)`, with a hint where the destination asks
    something of the entry, and one line per open entry,
    `  codescout box <box> <command>  # <title>`. A kind with no destination prints
    `  # <title> (kind <kind>: sweep.py has no destination for it)`.
A refusal (`NOT DONE — <reason>`, exit 2): the core could not list the box, or its answer holds no
`entries` list.
"""
import os
import re
import shlex
import sys

import codescout

REFUSAL = "NOT DONE — "
# The print order: what must be decided first comes first, the notes that need no place come last.
GROUPS = ("decision", "invariant", "lesson", "residual", "bug", "note")
# kind -> the command after `codescout box <box> `, with `{key}` for the quoted entry key. A promote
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


def sweep_lines(box, entries):
    """The lines to print for the open `entries` of the box `box`."""
    open_entries = [e for e in entries if e.get("status") == "open"]
    if not open_entries:
        return [
            f"nothing open in {box}; run: codescout box {box} end, "
            f"then git rm -rq .codescout/box/scripts/{box} && rm -rf .codescout/box/state/{box}"
        ]
    by_kind = {}
    for e in open_entries:
        by_kind.setdefault(e.get("kind"), []).append(e)
    order = [k for k in GROUPS if k in by_kind] + [k for k in by_kind if k not in GROUPS]
    lines = [f"{len(open_entries)} open in {box}:"]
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
    return lines


def main(argv=None):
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
    print("\n".join(sweep_lines(box, entries)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
