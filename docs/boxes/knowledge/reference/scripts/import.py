"""Move one memory topic of `.codescout/memories/` into this collection, as a new entry.

    codescout box knowledge/reference import '{"topic": "research/some-topic"}'
    codescout box knowledge/reference import '{"topic": "research/some-topic", "apply": true}'

Without `"apply": true` the verb is a dry run: it prints the plan and writes nothing. With it, the
verb files one entry through `codescout.box.add`, the core `add`, so the cap of the readme and the
cut at `## ` headings apply as for any entry. The entry is `in-force`, with `revisit_by` from the
input (default: 90 days from today).

A `## ` section that is too big for the cap on its own is cut at blank lines into parts titled
`(1 of N) <heading>`, `(2 of N) <heading>`: a key is the title cut at about 58 characters, so the
marker comes first or two parts of one long heading would get the same key.

What it keeps: the H1 as the title (else the topic's last name) and the body whole. What it adds:
one line at the top, `Moved from the topic ... on <today>`, with the date of `updated` in the
topic's `.metadata.toml` when that file exists. A `## ` heading whose title a live entry of this
collection already has, or that repeats inside the topic, is renamed `<short title>: <heading>` (and ` (2)`
when that is taken too), because the core refuses the whole add on such a clash. When the body is
over the cap, every `## ` heading gets that prefix (the short title is the title up to its first
` — `, `:` or ` (`, at most 30 characters), because the core makes each section an entry of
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


PREFIX_MAX = 30
# A section that the core cannot file whole: the cap, less room for its `Part of` line.
SECTION_MAX = ENTRY_CAP - 300


def split_block(block):
    """A block that is over SECTION_MAX on its own (a long list with no blank line), cut at line
    boundaries outside a code fence; any other block whole."""
    if len(block.encode()) <= SECTION_MAX:
        return [block]
    pieces, cur, fence = [], [], False
    for line in block.split("\n"):
        if line.lstrip().startswith("```"):
            fence = not fence
        if not fence and cur and len(("\n".join(cur) + "\n" + line).encode()) > SECTION_MAX:
            pieces.append("\n".join(cur))
            cur = []
        cur.append(line)
    pieces.append("\n".join(cur))
    return pieces


def split_oversize_sections(body):
    """The body with each `## ` section over SECTION_MAX bytes cut into parts `## (1 of N) H`.

    A cut falls on a blank line outside a code fence, so no byte is lost and no paragraph is
    split; the parts are the section's own text in order. A block with no blank line inside that
    is itself over the limit (a long list) is cut at line boundaries outside a code fence.
    """
    sections, current, fence = [], [], False
    for line in body.split("\n"):
        if line.lstrip().startswith("```"):
            fence = not fence
        if not fence and re.match(r"## ", line) and current:
            sections.append(current)
            current = []
        current.append(line)
    sections.append(current)
    out, changed = [], False
    for lines in sections:
        text = "\n".join(lines)
        if not lines[0].startswith("## ") or len(text.encode()) <= SECTION_MAX:
            out.append(text.rstrip("\n"))
            continue
        heading = lines[0][3:].strip()
        blocks, block, fence = [], [], False
        for line in lines[1:]:
            if line.lstrip().startswith("```"):
                fence = not fence
            if not fence and not line.strip() and block:
                blocks.append("\n".join(block))
                block = []
            elif line.strip() or fence:
                block.append(line)
        if block:
            blocks.append("\n".join(block))
        blocks = [piece for b in blocks for piece in split_block(b)]
        parts, cur = [], ""
        for b in blocks:
            joined = (cur + "\n\n" + b) if cur else b
            if cur and len(joined.encode()) > SECTION_MAX:
                parts.append(cur)
                cur = b
            else:
                cur = joined
        if cur:
            parts.append(cur)
        if len(parts) == 1:
            out.append(text.rstrip("\n"))
            continue
        changed = True
        for i, part in enumerate(parts, 1):
            out.append(f"## ({i} of {len(parts)}) {heading}\n\n{part}")
    return "\n\n".join(out) + "\n" if changed else body


def short_title(title):
    """The topic's title cut for use as a prefix: before the first ` — `, `:` or ` (`, then at a word
    boundary within PREFIX_MAX characters. A key is the title cut at about 58 characters, so a long
    prefix would give each child the key of the index entry."""
    head = re.split(r" — |: | \(", title, maxsplit=1)[0].strip() or title
    if len(head) > PREFIX_MAX:
        head = head[:PREFIX_MAX].rsplit(" ", 1)[0]
    return head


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
    short = short_title(title)
    for line in body.split("\n"):
        if line.lstrip().startswith("```"):
            fence = not fence
        match = None if fence else re.match(r"## (.+?)\s*$", line)
        if match:
            heading = match.group(1)
            new = f"{short}: {heading}" if prefix_all else heading
            if normalise(new) in seen:
                new = f"{short}: {heading}"
            n = 2
            while normalise(new) in seen:
                new = f"{short}: {heading} ({n})"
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
    body = split_oversize_sections(body)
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
