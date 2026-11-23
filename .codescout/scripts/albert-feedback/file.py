"""File one finding in the albert-feedback ledger, scrubbed and checked for duplicates.

Input is one JSON object, as the first argument or on stdin:
    {"entry_kind": "bug", "title": "...", "status": "open",
     "fields": {"severity": "med", "surface": "...", "build": "..."}}
`status` is optional and goes through unchanged; the verb never picks `known` or `fixed`.
The body comes raw from stdin with `--text`, so it never passes through JSON escaping:
    codescout box albert-feedback file '{"entry_kind": "bug", "title": "...", "fields": {...}}' \
        --text body - <<'EOF'
    **Did:** ... Backslashes and tabs stay as they are.
    EOF
`--text <field> <file>` reads a file instead. `--encoded` says the JSON came from `jq` or
`json.dumps`. A whole object on stdin works too: `codescout box albert-feedback file < entry.json`.

Output: the new entry's key on the first line, then `candidates:` and up to three lines
`- <path, id or [[entry key]]>: <title>` (open bugs and frictions that look like the same finding;
a friction is named by its entry key, as a `known` entry cites it), or
`candidates: none`. The entry is filed either way.

A refusal prints `NOT DONE — <reason>` and exits 2:
  - another absolute path is left after the checkout root became `<project>`;
  - a live entry of this ledger has the same title (case, spacing and punctuation aside);
  - the input is not what the contract says.
The entry is created through `codescout.doc.create`, the one write door; this verb opens no file.
"""
import os
import re
import sys

import codescout

COLLECTION = "albert-feedback"
OPEN_BUG_STATUSES = ["open", "taken", "investigating"]
FRICTIONS_DIR = "docs/trackers/ledgers/frictions/"
# A collection readme is no entry. Entry keys start with a date, so no entry of a box carries
# this name.
NOT_ENTRIES = {"readme.md"}
BUGS_BOX_DIR = "docs/trackers/ledgers/bugs/"
MAX_CANDIDATES = 3
REFUSAL = "NOT DONE — "

# A path that belongs to someone's machine: a home or temp directory, or a Windows drive path.
# Neither branch starts right after a word character, a dot or a hyphen: that keeps the `s:/` of
# `https://` and the `/home/x` of `https://example.com/home/x` (a URL path) out, while
# `file:///home/x` and `(/home/x)` still match.
_END = r"""[^\s"'`<>)\]},;]*"""
FOREIGN_PATH = re.compile(
    r"(?<![\w.\-])(?:/(?:home|Users|tmp)/" + _END + r"|[A-Za-z]:[\\/]" + _END + r")"
)
STOPWORDS = {
    "the", "and", "for", "with", "that", "this", "from", "into", "when", "but", "not",
    "are", "was", "does", "did", "has", "have", "its", "but", "than", "then",
}


class Refusal(Exception):
    """The verb refuses to file; the message is the reason."""


def refuse(reason):
    return Refusal(reason)


def read_input():
    try:
        data, rest = codescout.read_input()
    except codescout.InputError as e:
        raise refuse(str(e))
    if rest:
        raise refuse("unexpected argument(s): " + " ".join(rest))
    for name in ("entry_kind", "title", "body"):
        value = data.get(name)
        if not isinstance(value, str) or not value.strip():
            raise refuse(f"`{name}` is missing or empty; it must be a non-empty string")
    fields = data.get("fields", {})
    if not isinstance(fields, dict):
        raise refuse("`fields` must be a JSON object such as {\"severity\": \"low\"}")
    for name in ("severity", "surface", "build"):
        value = fields.get(name)
        if not isinstance(value, str) or not value.strip():
            raise refuse(f"`fields.{name}` is missing or empty; it must be a non-empty string")
    status = data.get("status")
    if status is not None and not isinstance(status, str):
        raise refuse("`status` must be a string when given")
    return data


def roots():
    """The checkout root as given and as resolved, longest first."""
    given = os.environ.get("CODESCOUT_PROJECT", "").rstrip("/")
    found = {given, os.path.realpath(given).rstrip("/")} if given else set()
    return sorted((r for r in found if r), key=len, reverse=True)


def scrub(value, patterns):
    """Replace the checkout root with `<project>` in a string; leave other values alone."""
    if not isinstance(value, str):
        return value
    for pattern in patterns:
        value = pattern.sub("<project>", value)
    return value


def root_patterns():
    # The root counts only when it ends the name: `<root>.worktrees/x` is another directory.
    return [re.compile(re.escape(r) + r"(?![\w.\-])") for r in roots()]


def foreign_paths(texts):
    seen = []
    for text in texts:
        if isinstance(text, str):
            for match in FOREIGN_PATH.findall(text):
                if match not in seen:
                    seen.append(match)
    return seen


def normalise(title):
    """Lowercase, punctuation removed, whitespace collapsed."""
    return " ".join(re.sub(r"[^\w\s]", "", title.lower()).split())


def words(title):
    return {w for w in re.findall(r"[a-z0-9]+", title.lower()) if len(w) >= 3 and w not in STOPWORDS}


def relative(row):
    """The row's path relative to the checkout; the row id when the path lies outside it.

    `rel_path` is the checkout-relative path of a row without `repo`; a row of another repository
    (umbrella and all scopes name it in `repo`) has a `rel_path` relative to that repository, so it
    never answers here. The old `abs_path` is the fallback, then the id.
    """
    rel = row.get("rel_path")
    if isinstance(rel, str) and rel and not row.get("repo"):
        return rel
    path = row.get("abs_path")
    if isinstance(path, str):
        for root in roots():
            if path.startswith(root + "/"):
                return path[len(root) + 1 :]
    return str(row.get("id", "?"))
def citation(row):
    """How a candidate is named: a friction by its entry key, anything else as `relative` says.

    The ledger readme says a `known` entry cites a friction as `[[<entry key>]]`, so the line
    that the filer reads is the text the filer pastes.
    """
    path = relative(row)
    if path.startswith(FRICTIONS_DIR) and path.endswith(".md"):
        return f"[[{os.path.basename(path)[:-3]}]]"
    return path


def is_entry(row):
    path = row.get("rel_path")
    if not (isinstance(path, str) and path):
        path = row.get("abs_path")
    name = os.path.basename(path if isinstance(path, str) else relative(row))
    return name not in NOT_ENTRIES


def live_entries():
    """Entries of this ledger that are not archived: `find` hides archived rows by default."""
    prefix = codescout.box.dir().rstrip("/") + "/"
    rows = codescout.doc.find_iter(filter={"rel_path": {"contains": prefix}})
    return [r for r in rows if is_entry(r)]
def open_box_bugs():
    """Open bugs of the bugs box, read by its folder: the catalog has no `entry_kind` column.

    `find` hides archived rows by default, so only live entries come back. The status filter is
    the one the legacy bug search uses; it also drops the readme, whose status is `active`.
    """
    rows = codescout.doc.find_iter(filter={"rel_path": {"contains": BUGS_BOX_DIR}})
    return [r for r in rows if r.get("status") in OPEN_BUG_STATUSES]


def candidates(title):
    """Open bugs and frictions sharing words with `title`, best first, at most three."""
    wanted = words(title)
    if not wanted:
        return []
    needed = min(2, len(wanted))
    bugs = codescout.doc.find_iter(
        kind="bug", filter={"status": {"in": OPEN_BUG_STATUSES}}
    )
    frictions = list(codescout.doc.find_iter(filter={"rel_path": {"contains": FRICTIONS_DIR}}))
    scored = []
    for row in list(bugs) + open_box_bugs() + [r for r in frictions if is_entry(r)]:
        row_title = row.get("title")
        if not isinstance(row_title, str):
            continue
        shared = len(wanted & words(row_title))
        if shared >= needed:
            scored.append((-shared, citation(row), " ".join(row_title.split())))
    scored.sort()
    unique, seen = [], set()
    for item in scored:
        if item[1] not in seen:
            seen.add(item[1])
            unique.append(item)
    return unique[:MAX_CANDIDATES]


def file_entry():
    data = read_input()
    patterns = root_patterns()
    title = scrub(data["title"], patterns).strip()
    body = scrub(data["body"], patterns)
    fields = {k: scrub(v, patterns) for k, v in data.get("fields", {}).items()}

    leftovers = foreign_paths([title, body] + list(fields.values()))
    if leftovers:
        raise refuse(
            "another absolute path is left; write it as <project>/... or remove it: "
            + ", ".join(leftovers)
        )

    wanted = normalise(title)
    for row in live_entries():
        if normalise(str(row.get("title", ""))) == wanted:
            raise refuse(
                f"a live entry already has this title: {relative(row)}; "
                "do not file it again, update that entry instead"
            )

    found = candidates(title)

    args = {
        "collection": COLLECTION,
        "kind": data["entry_kind"],
        "title": title,
        "extra": fields,
        "body": body,
    }
    if data.get("status") is not None:
        args["status"] = data["status"]
    result = codescout.doc.create(**args)
    key = result.get("key") if isinstance(result, dict) else None
    if not key:
        raise refuse(f"the entry was created but the answer names no key: {result!r}")

    print(key)
    if found:
        print("candidates:")
        for _, path, row_title in found:
            print(f"- {path}: {row_title}")
    else:
        print("candidates: none")


def main():
    try:
        file_entry()
    except Refusal as e:
        print(f"{REFUSAL}{e}")
        return 2
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
