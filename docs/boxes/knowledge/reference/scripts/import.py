"""Move one memory topic of `.codescout/memories/` into this collection, as a new entry.

    codescout box knowledge/reference import '{"topic": "research/some-topic"}'
    codescout box knowledge/reference import '{"topic": "research/some-topic", "apply": true}'

Without `"apply": true` the verb is a dry run: it prints the plan and writes nothing. With it, the
verb files one entry through `codescout.box.add`, the core `add`, so the cap of the readme and the
cut at `## ` headings apply as for any entry. The entry is `in-force`, with `revisit_by` from the
input (default: 90 days from today).

What it keeps: the H1 as the title (else the topic's last name) and the body whole. What it adds:
one line at the top, `Moved from the topic ... on <today>`, with the date of `updated` in the
topic's `.metadata.toml` when that file exists. A `## ` heading whose title a live entry of this
collection already has, or that repeats inside the topic, is renamed `<title>: <heading>` (and ` (2)`
when that is taken too), because the core refuses the whole add on such a clash. When the body is
over the cap, every `## ` heading gets that prefix, because the core makes each section an entry of
its own and a title such as `Done` says nothing in a ledger of many topics. The plan lists each rename.

What it does not do, because a verb writes only through the door of the box and runs no `git`:
the anchors, the stub and the delete of the topic. The plan prints the paths of the sidecar
`<topic>.anchors.toml` as one `reaffirm` line to run on the new entry (`reaffirm --anchor` replaces
the whole list and hashes it, so one call names every path), and the text of the stub. A topic with no read in
the last 30 days and no citer is deleted instead of stubbed (`git rm`); the inventory says which.

Output: the plan, one line each; with `apply`, the key of the new entry.

A refusal prints `NOT DONE — <reason>` and exits 2: no such topic; a topic that is a stub already;
a live entry with the same title; a name that is not a topic name; a body that the core refuses.

Maintain it as any verb (see `.codescout/harness.md`, "Add a verb"): its test is
`docs/boxes/knowledge/reference/scripts/tests/test_import.py`. Delete both when the topic store
holds no shared topic that should move.
"""
import datetime
import os
import re
import sys

import codescout

REFUSAL = "NOT DONE — "
TOPIC_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9_.-]*(/[A-Za-z0-9][A-Za-z0-9_.-]*)*")
NOT_ENTRIES = {"readme.md", "index.md"}
ENTRY_CAP = 8192  # `entry_cap` of this collection's readme


class Refusal(Exception):
    """The verb refuses to run; the message is the reason."""


def normalise(title):
    """Lowercase, punctuation removed, whitespace collapsed."""
    return " ".join(re.sub(r"[^\w\s]", "", title.lower()).split())


def split_title(text, name):
    """(title, body) of a topic: its H1 and the rest, or the last name and all of it."""
    match = re.match(r"\s*# (.+?)[ \t]*\n", text)
    if match:
        return match.group(1).strip(), text[match.end():].lstrip("\n")
    return name.rsplit("/", 1)[-1], text.lstrip("\n")


def rename_headings(title, body, taken, prefix_all=False):
    """The body with each clashing `## ` heading renamed, and the list of (old, new).

    With `prefix_all` every heading is renamed `<title>: <heading>`: a body over the cap is cut at
    its headings, each section becomes an entry of its own, and a title such as `Done` says nothing
    in a ledger of many topics.

    `taken` holds the normalised titles of the live entries; a heading inside a code fence is not
    a heading. A clash is a heading that a live entry already has, or that an earlier heading of
    this body has (or got through a rename).
    """
    seen, renames, out, fence = set(taken), [], [], False
    for line in body.split("\n"):
        if line.lstrip().startswith("```"):
            fence = not fence
        match = None if fence else re.match(r"## (.+?)\s*$", line)
        if match:
            heading = match.group(1)
            new = f"{title}: {heading}" if prefix_all else heading
            if normalise(new) in seen:
                new = f"{title}: {heading}"
            n = 2
            while normalise(new) in seen:
                new = f"{title}: {heading} ({n})"
                n += 1
            seen.add(normalise(new))
            if new != heading:
                renames.append((heading, new))
                line = f"## {new}"
        out.append(line)
    return "\n".join(out), renames


def sidecar_paths(root, name):
    """The paths of the `[[anchors]]` of the topic's sidecar; empty when it has none."""
    try:
        with open(os.path.join(root, ".codescout", "memories", name + ".anchors.toml"), encoding="utf-8") as handle:
            return re.findall(r'(?m)^path = "([^"]+)"', handle.read())
    except OSError:
        return []


def updated_date(root, name):
    """`updated` of the topic's `.metadata.toml`, or None."""
    try:
        with open(os.path.join(root, ".codescout", "memories", name + ".metadata.toml"), encoding="utf-8") as handle:
            match = re.search(r'(?m)^updated = "([^"]+)"', handle.read())
    except OSError:
        return None
    return match.group(1) if match else None


def live_titles():
    prefix = codescout.box.dir().rstrip("/") + "/"
    rows = codescout.doc.find_iter(filter={"rel_path": {"contains": prefix}})
    out = []
    for row in rows:
        path = row.get("rel_path") or row.get("abs_path") or ""
        if os.path.basename(path) not in NOT_ENTRIES:
            out.append(str(row.get("title", "")))
    return out


def plan(data):
    name = data.get("topic")
    if not isinstance(name, str) or not TOPIC_NAME.fullmatch(name) or ".." in name:
        raise Refusal("`topic` must be a topic name such as `gate-speed` or `research/gate-speed`")
    apply = data.get("apply", False)
    if not isinstance(apply, bool):
        raise Refusal("`apply` must be true or false")
    root = os.environ.get("CODESCOUT_PROJECT", ".")
    today = datetime.date.today()
    revisit = data.get("revisit_by") or (today + datetime.timedelta(days=90)).isoformat()
    path = os.path.join(root, ".codescout", "memories", name + ".md")
    try:
        with open(path, encoding="utf-8") as handle:
            text = handle.read()
    except OSError as e:
        raise Refusal(f"cannot read the topic {name}: {e.strerror or e}")
    title, body = split_title(text, name)
    if re.search(r"moved to the box", body[:400], re.I):
        raise Refusal(f"the topic {name} is a stub already: {body[:120].strip()!r}")
    lives = live_titles()
    if normalise(title) in {normalise(t) for t in lives}:
        raise Refusal(f"a live entry already has the title {title!r}; update that entry instead")
    taken = {normalise(t) for t in lives}
    body, renames = rename_headings(title, body, taken, prefix_all=len(body.encode()) > ENTRY_CAP)
    updated = updated_date(root, name)
    head = f"**Moved from the topic `{name}` on {today.isoformat()}.**" + (f" The topic was last updated {updated}." if updated else "")
    entry = {"kind": "reference", "title": title, "status": "in-force",
             "fields": {"revisit_by": revisit}, "body": f"{head}\n\n{body}"}
    return name, entry, renames, sidecar_paths(root, name), apply


def import_topic():
    try:
        data, rest = codescout.read_input()
    except codescout.InputError as e:
        raise Refusal(str(e))
    if rest:
        raise Refusal("unexpected argument(s): " + " ".join(rest))
    name, entry, renames, anchors, apply = plan(data)
    print(f"topic {name}: title {entry['title']!r}, {len(entry['body'].encode())} bytes")
    for old, new in renames:
        print(f"rename heading {old!r} -> {new!r}")
    if not apply:
        print("dry run: nothing written; send \"apply\": true to file it")
        return
    key = codescout.box.add(**entry)
    print(key)
    if anchors:
        print(f"next, anchors: codescout box {codescout.box.key()} reaffirm {key} " + " ".join(f"--anchor {p}" for p in anchors))
    print(f'next, stub: memory(action="write", topic="{name}", content="# {entry["title"]}\\n\\n'
          f'Moved to the box `{codescout.box.key()}`: `codescout box {codescout.box.key()} show {key} --full`.")')


def main():
    try:
        import_topic()
    except Refusal as e:
        print(f"{REFUSAL}{e}")
        return 2
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
