"""Print the open lessons of this box, one line each, for the scout to read before it scouts.

    codescout box <address> lessons

Read-only. Output, one line per open `lesson` entry, newest key last:
    - <Applies when>: <Rule> [[<key>]]
`nothing to apply: no open lessons in <address>` when there are none. A lesson that lacks a `**Rule:**`
line prints its title in place of the rule, so a malformed entry still reaches the scout; `check` reports it.
A refusal (`NOT DONE — <reason>`, exit 2): the core could not list the box, its answer holds no `entries`
list, a file cannot be read, or the verb was given an argument.
"""
import os
import re
import sys

import codescout

REFUSAL = "NOT DONE — "
RULE = re.compile(r"^\*\*Rule:\*\*[ \t]*(.+)$", re.MULTILINE)
APPLIES = re.compile(r"^\*\*Applies when:\*\*[ \t]*(.+)$", re.MULTILINE)


def one_line(text):
    return re.sub(r"\s+", " ", str(text)).strip()


def line_for(entry, body):
    """The output line of one lesson whose file text is `body`."""
    rule = RULE.search(body)
    applies = APPLIES.search(body)
    rule_text = one_line(rule.group(1)) if rule else one_line(entry.get("title", ""))
    if applies:
        return f"- {one_line(applies.group(1))}: {rule_text} [[{entry['key']}]]"
    return f"- {rule_text} [[{entry['key']}]]"


def main(argv=None):
    args = sys.argv[1:] if argv is None else argv
    if args:
        print(f"{REFUSAL}lessons takes no arguments, and `{args[0]}` was given; usage: codescout box <key> lessons")
        return 2
    box = codescout.box.key()
    root = os.environ.get("CODESCOUT_PROJECT", ".")
    where = ["--project", root] if os.environ.get("CODESCOUT_PROJECT") else []
    try:
        answer = codescout.run("box", *where, box, "list", "--json")
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    entries = answer.get("entries") if isinstance(answer, dict) else None
    if not isinstance(entries, list):
        print(f"{REFUSAL}`codescout box {box} list --json` returned no `entries` list")
        return 2
    lessons = sorted(
        (e for e in entries if e.get("kind") == "lesson" and e.get("status") == "open"),
        key=lambda e: str(e.get("key", "")),
    )
    if not lessons:
        print(f"nothing to apply: no open lessons in {box}")
        return 0
    lines = []
    for entry in lessons:
        try:
            with open(os.path.join(root, entry["path"]), encoding="utf-8") as f:
                body = f.read()
        except OSError as e:
            print(f"{REFUSAL}cannot read {entry.get('path')}: {e}")
            return 2
        lines.append(line_for(entry, body))
    print("\n".join(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main())
