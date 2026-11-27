"""Write the `## Fix provenance` section of a bug entry from one or more commits.

    codescout box bugs provenance <entry-key> <sha>... [--branch B] [--replace]

For each commit the verb asks the helper for the full SHA and the patch-id (`git show <sha> |
git patch-id --stable`), then writes the section that the fix-anchor check reads (`- **SHA:**` and
`- **patch-id:**`, one pair for each commit, in the order given) through `codescout.box.edit`. A
first run appends the section after the last line of the entry. A later run replaces the heading
and its pair bullets and keeps every other line. A commit that is already there keeps its bullets
as a person wrote them (a SHA abbreviated to 7 or more characters, a note after the branch). A
later run must name every commit the section records, or pass `--replace` to drop the ones it
leaves out. The same commit given twice makes one pair.

The verb does not close the entry: `codescout box bugs close <entry> fixed` does that.
`<entry-key>` is the exact key that `codescout box bugs list` prints. The branch in each bullet is
the current branch, or `--branch B` (needed on a detached HEAD).

Output: the entry key on one line; `; status landed` follows it when the entry was of class `open` and moved to `landed`
(a terminal, `landed` or other-class entry keeps its status). When the catalog has no row for the box readme, the key is followed by `; the readme of this box is not in the catalog, so the status was not checked`. The two writes are not atomic: when the status
move is refused, the section is already written, the verb prints `FAILED AFTER WRITING — <reason>` (the
section is written, only the status move failed) and exits 1.

A refusal prints `NOT DONE — <reason>` and exits 2, and writes nothing:
  - no entry key, no commit, or an option the verb does not know;
  - the key names no entry of this box, or an entry that is not a bug;
  - a SHA that is no commit, or a commit with no patch-id (a merge, an empty commit);
  - a detached HEAD and no `--branch`;
  - the section records a commit that the run does not name (and no `--replace`), or holds a pair
    bullet after other text, which a rewrite would duplicate;
  - an empty body, or a refusal of the core `edit` (for example, two copies of the old text).
"""
import re
import sys

import codescout

REFUSAL = "NOT DONE — "
FAILED_AFTER_WRITING = "FAILED AFTER WRITING — "
LANDED = "landed"
NOT_CHECKED = "; the readme of this box is not in the catalog, so the status was not checked"
HEADING = "## Fix provenance"
SHA_PREFIX = "- **SHA:**"
PATCH_PREFIX = "- **patch-id:**"
HEX_RUN = re.compile(r"[0-9a-fA-F]{7,}")


class Refusal(Exception):
    """The verb refuses to write; the message is the reason."""


class WrittenThenFailed(Exception):
    """The section is written and a later step failed; the message says what is written."""


def is_same_commit(recorded, full):
    """Whether a SHA written in an entry (full, or abbreviated to 7 or more characters) is `full`."""
    recorded = recorded.strip().lower()
    return len(recorded) >= 7 and full.lower().startswith(recorded)


def provenance_section(pairs, branch, kept=None):
    """The section text for `pairs` of `(sha, patch_id)`, with no final newline.

    `kept` maps a SHA as an entry records it to the `(sha line, patch-id line, patch-id)` that
    are already there. A commit that stays keeps its SHA line as a person wrote it (the branch
    and any note after it) and its patch-id line when the id is the same; a changed id gets a
    fresh line. An entry may record a SHA abbreviated to 7 or more characters, or a shortened
    patch-id: a prefix of the full value is the same value.
    """
    kept = kept or {}
    lines = [HEADING, ""]
    for sha, patch_id in pairs:
        old_sha, old_patch, old_id = next(
            (v for recorded, v in kept.items() if is_same_commit(recorded, sha)),
            (None, None, None),
        )
        lines.append(old_sha or f"{SHA_PREFIX} `{sha}` (`{branch}`)")
        if old_patch and old_id and len(old_id) >= 7 and patch_id.lower().startswith(old_id.lower()):
            lines.append(old_patch)
        else:
            lines.append(f"{PATCH_PREFIX} `{patch_id}`")
    return "\n".join(lines)


def bullet_value(line, prefix):
    """The commit or patch-id that a pair bullet records: the first run of 7 or more hex digits
    after `prefix`, whatever surrounds it (backticks, bold, a link, a note), else None."""
    found = HEX_RUN.search(line.lstrip()[len(prefix):])
    return found.group(0) if found else None


def kept_bullets(lines):
    """`{sha: (sha line, patch-id line, patch-id)}` for each pair of bullets in `lines`, bare or in
    backticks."""
    kept = {}
    for i, line in enumerate(lines):
        if line.lstrip().startswith(SHA_PREFIX):
            sha = bullet_value(line, SHA_PREFIX)
            following = lines[i + 1] if i + 1 < len(lines) else ""
            if sha and following.lstrip().startswith(PATCH_PREFIX):
                kept[sha] = (line, following, bullet_value(following, PATCH_PREFIX))
    return kept


def fence_run(text):
    """`(char, length, rest)` of the fence run that starts `text`, else None."""
    stripped = text.lstrip()
    if stripped[:1] in ("`", "~"):
        length = len(stripped) - len(stripped.lstrip(stripped[0]))
        if length >= 3:
            return stripped[0], length, stripped[length:]
    return None


def fence_flags(lines):
    """For each line, whether it is inside a code fence (the fence lines themselves are).

    A run shorter than the opening one is content, not a closing line.
    """
    flags, opened = [], None
    for line in lines:
        run = fence_run(line)
        flags.append(opened is not None or run is not None)
        if opened is None:
            if run:
                opened = (run[0], run[1])
        elif run and run[0] == opened[0] and run[1] >= opened[1] and not run[2].strip():
            opened = None
    return flags


def plan_edit(body, pairs, branch, replace=False):
    """The `(old, new)` for `codescout.box.edit` that puts the provenance of `pairs` in `body`.

    With a `## Fix provenance` heading outside a fence, `old` is that heading and the pair bullets
    under it (a blank line between two pairs is part of them), and the lines after them stay. A
    commit that is already there keeps its bullets (see `provenance_section`). The verb refuses
    when the section holds a pair bullet after other text, because a rewrite would leave two
    sets of pairs, and when the section records a commit that `pairs` leaves out, unless
    `replace` is true. Without a heading, `old` is the shortest run of trailing lines that occurs
    once in `body`, and `new` is that run, one blank line, then the section.
    """
    if not body.strip():
        raise Refusal("the entry body is empty; write its sections first")
    lines = body.split("\n")
    flags = fence_flags(lines)
    bullets = (SHA_PREFIX, PATCH_PREFIX)

    def is_bullet(k):
        return not flags[k] and lines[k].lstrip().startswith(bullets)

    start = next((i for i, l in enumerate(lines) if not flags[i] and l.rstrip() == HEADING), None)
    if start is not None:
        end = i = start + 1
        while True:
            j = i
            while j < len(lines) and not lines[j].strip():
                j += 1
            if j < len(lines) and is_bullet(j):
                end = i = j + 1
            else:
                break
        for k in range(end, len(lines)):
            if not flags[k] and re.match(r"#{1,2} ", lines[k]):
                break
            if is_bullet(k):
                raise Refusal(
                    f"line {k + 1} of the body is a SHA or patch-id bullet that follows other text "
                    "in the section, so a rewrite would leave two sets of pairs; tidy the section "
                    "by hand first"
                )
        region = lines[start:end]
        kept = kept_bullets(region)
        # Every SHA bullet of the section records a commit, whether or not a patch-id bullet follows it
        # at once: a recorded commit that the run leaves out is never dropped without a word.
        recorded = [bullet_value(l, SHA_PREFIX) for l in region if l.lstrip().startswith(SHA_PREFIX)]
        dropped = [r for r in recorded if r and not any(is_same_commit(r, full) for full, _ in pairs)]
        if dropped and not replace:
            raise Refusal(
                f"the entry records {', '.join(r[:9] for r in dropped)}, which you did not name; "
                "name every commit of the fix, or pass --replace to drop it"
            )
        return "\n".join(region), provenance_section(pairs, branch, kept)
    tail = body.rstrip("\n").split("\n")
    for n in range(1, len(tail) + 1):
        old = "\n".join(tail[-n:])
        if body.count(old) == 1:
            break
    return old, old + "\n\n" + provenance_section(pairs, branch)


def parse(argv):
    """`(entry key, shas, branch or None, replace)` from the arguments of the verb."""
    branch, replace, words, i = None, False, [], 0
    while i < len(argv):
        arg = argv[i]
        if arg == "--branch":
            if i + 1 >= len(argv):
                raise Refusal("`--branch` needs a branch name")
            branch, i = argv[i + 1], i + 2
        elif arg.startswith("--branch="):
            branch, i = arg.split("=", 1)[1], i + 1
        elif arg == "--replace":
            replace, i = True, i + 1
        elif arg.startswith("--"):
            raise Refusal(f"unknown option {arg}; the options are --branch B and --replace")
        else:
            words.append(arg)
            i += 1
    if not words:
        raise Refusal(
            "give an entry key and one or more commits: "
            f"codescout box {codescout.box.key()} provenance <entry-key> <sha>... [--branch B] [--replace]"
        )
    if len(words) == 1:
        raise Refusal(f"give at least one commit after the entry key {words[0]}")
    return words[0], words[1:], branch, replace


def find_entry(key):
    """The catalog row of the entry `key` of this box. A row names its file by `abs_path`, else by
    `rel_path` (the derived read of a project-scope find carries only the second)."""
    tail = f"{codescout.box.dir().rstrip('/')}/{key}.md"
    rows = codescout.doc.find_iter(filter={"rel_path": {"contains": tail}})
    for row in rows:
        if str(row.get("abs_path") or row.get("rel_path") or "").endswith(tail):
            return row
    box = codescout.box.key()
    raise Refusal(
        f"no entry of box `{box}` has the key {key}; run `codescout box {box} list` for the keys"
    )


def resolve(shas):
    """The `(full sha, patch-id)` pairs of `shas`, in order, each commit once."""
    seen, pairs = set(), []
    for sha in shas:
        try:
            full, patch_id = codescout.git.patch_id(sha)
        except codescout.CodescoutError as e:
            raise Refusal(str(e))
        if full not in seen:
            seen.add(full)
            pairs.append((full, patch_id))
    return pairs


def declared_statuses():
    """The `status: class` map of the collection readme; empty when it cannot be found or read."""
    path = f"{codescout.box.dir().rstrip('/')}/readme.md"
    try:
        for row in codescout.doc.find_iter(filter={"rel_path": {"eq": path}}):
            readme = codescout.doc.get(id=row.get("id") or row.get("key"))
            return (readme.get("extra") or {}).get("statuses") or {}
    except codescout.CodescoutError:
        return {}
    return {}


def write_provenance(argv):
    key, shas, branch, replace = parse(argv)
    row = find_entry(key)
    # The next `doc` call names the row by its `id`, else by its `key` (the derived read drops `id`).
    entry = codescout.doc.get(id=row.get("id") or row.get("key"), full=True)
    if (entry.get("extra") or {}).get("entry_kind") != "bug":
        raise Refusal(f"{key} is not a bug entry; only a bug entry has a fix provenance")
    pairs = resolve(shas)
    if branch is None:
        try:
            branch = codescout.git.branch()
        except codescout.CodescoutError:
            raise Refusal("HEAD is detached, so the branch is unknown: pass --branch B")
    old, new = plan_edit(entry.get("body") or "", pairs, branch, replace)
    # Only an entry of class `open` moves to `landed`, and only in a box that declares `landed`; a terminal, `landed` or other-class entry keeps its status.
    status = entry.get("status")
    moves = False
    unchecked = False
    if status and status != LANDED:
        declared = declared_statuses()
        unchecked = not declared
        moves = declared.get(status) == "open" and declared.get(LANDED) == "open"
    codescout.box.edit(key, old, new)
    if not moves:
        print(key + NOT_CHECKED if unchecked else key)
        return
    try:
        codescout.box.edit(key, status=LANDED)
    except codescout.CodescoutError as e:
        raise WrittenThenFailed(
            f"the provenance section of {key} is written; only the status move to {LANDED} failed: {e}"
        )
    print(f"{key}; status {LANDED}")


def main():
    try:
        write_provenance(sys.argv[1:])
    except WrittenThenFailed as e:
        print(f"{FAILED_AFTER_WRITING}{e}")
        return 1
    except Refusal as e:
        print(f"{REFUSAL}{e}")
        return 2
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
