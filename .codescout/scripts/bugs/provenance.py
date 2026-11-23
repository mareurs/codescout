"""Write the `## Fix provenance` section of a bug entry from one or more commits.

    codescout box bugs provenance <entry-key> <sha>... [--branch B]

For each commit the verb asks the helper for the full SHA and the patch-id (`git show <sha> |
git patch-id --stable`), then writes the section that the fix-anchor check reads (`- **SHA:**` and
`- **patch-id:**`, one pair for each commit, in the order given) through `codescout.box.edit`. A
first run appends the section after the last line of the entry. A later run replaces the heading
and its pair bullets and keeps every other line. The same commit given twice makes one pair.

The verb does not close the entry: `codescout box bugs close <entry> fixed` does that.
`<entry-key>` is the exact key that `codescout box bugs list` prints. The branch in each bullet is
the current branch, or `--branch B` (needed on a detached HEAD).

Output: the entry key on one line.

A refusal prints `NOT DONE — <reason>` and exits 2, and writes nothing:
  - no entry key, no commit, or an option the verb does not know;
  - the key names no entry of this box, or an entry that is not a bug;
  - a SHA that is no commit, or a commit with no patch-id (a merge, an empty commit);
  - a detached HEAD and no `--branch`;
  - an empty body, or a refusal of the core `edit` (for example, two copies of the old text).
"""
import sys

import codescout

REFUSAL = "NOT DONE — "
HEADING = "## Fix provenance"
SHA_PREFIX = "- **SHA:**"
PATCH_PREFIX = "- **patch-id:**"


class Refusal(Exception):
    """The verb refuses to write; the message is the reason."""


def provenance_section(pairs, branch, kept=None):
    """The section text for `pairs` of `(sha, patch_id)`, with no final newline.

    `kept` maps a SHA to the `(sha line, patch-id line, patch-id)` already in the entry. A commit
    that stays keeps its SHA line as a person wrote it (the branch and any note after it), and its
    patch-id line when the id is the same; a changed id gets a fresh line.
    """
    kept = kept or {}
    lines = [HEADING, ""]
    for sha, patch_id in pairs:
        old_sha, old_patch, old_id = kept.get(sha, (None, None, None))
        lines.append(old_sha or f"{SHA_PREFIX} `{sha}` (`{branch}`)")
        if old_patch and old_id == patch_id:
            lines.append(old_patch)
        else:
            lines.append(f"{PATCH_PREFIX} `{patch_id}`")
    return "\n".join(lines)
def backticked(line):
    """The text of the first backtick pair in `line`, else None."""
    parts = line.split("`")
    return parts[1] if len(parts) >= 3 else None


def kept_bullets(lines):
    """`{sha: (sha line, patch-id line, patch-id)}` for each pair of bullets in `lines`."""
    kept = {}
    for i, line in enumerate(lines):
        if line.lstrip().startswith(SHA_PREFIX):
            sha = backticked(line)
            following = lines[i + 1] if i + 1 < len(lines) else ""
            if sha and following.lstrip().startswith(PATCH_PREFIX):
                kept[sha] = (line, following, backticked(following))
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


def plan_edit(body, pairs, branch):
    """The `(old, new)` for `codescout.box.edit` that puts the provenance of `pairs` in `body`.

    With a `## Fix provenance` heading outside a fence, `old` is that heading and the pair bullets
    under it, and the lines after them stay; a commit that is already there keeps its bullets
    (see `provenance_section`). Without a heading, `old` is the shortest run of trailing lines
    that occurs once in `body`, and `new` is that run, one blank line, then the section.
    """
    if not body.strip():
        raise Refusal("the entry body is empty; write its sections first")
    lines = body.split("\n")
    flags = fence_flags(lines)
    start = next((i for i, l in enumerate(lines) if not flags[i] and l.rstrip() == HEADING), None)
    if start is not None:
        end = start + 1
        i = end
        while i < len(lines) and not lines[i].strip():
            i += 1
        while i < len(lines) and not flags[i] and lines[i].lstrip().startswith(
            (SHA_PREFIX, PATCH_PREFIX)
        ):
            i += 1
            end = i
        region = lines[start:end]
        return "\n".join(region), provenance_section(pairs, branch, kept_bullets(region))
    tail = body.rstrip("\n").split("\n")
    for n in range(1, len(tail) + 1):
        old = "\n".join(tail[-n:])
        if body.count(old) == 1:
            break
    return old, old + "\n\n" + provenance_section(pairs, branch)


def parse(argv):
    """`(entry key, shas, branch or None)` from the arguments of the verb."""
    branch, words, i = None, [], 0
    while i < len(argv):
        arg = argv[i]
        if arg == "--branch":
            if i + 1 >= len(argv):
                raise Refusal("`--branch` needs a branch name")
            branch, i = argv[i + 1], i + 2
        elif arg.startswith("--branch="):
            branch, i = arg.split("=", 1)[1], i + 1
        elif arg.startswith("--"):
            raise Refusal(f"unknown option {arg}; the one option is --branch B")
        else:
            words.append(arg)
            i += 1
    if not words:
        raise Refusal(
            "give an entry key and one or more commits: "
            "codescout box bugs provenance <entry-key> <sha>... [--branch B]"
        )
    if len(words) == 1:
        raise Refusal(f"give at least one commit after the entry key {words[0]}")
    return words[0], words[1:], branch


def find_entry(key):
    tail = f"{codescout.box.dir().rstrip('/')}/{key}.md"
    rows = codescout.doc.find_iter(filter={"rel_path": {"contains": tail}})
    for row in rows:
        if str(row.get("abs_path", "")).endswith(tail):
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


def write_provenance(argv):
    key, shas, branch = parse(argv)
    row = find_entry(key)
    entry = codescout.doc.get(id=row["id"], full=True)
    if (entry.get("extra") or {}).get("entry_kind") != "bug":
        raise Refusal(f"{key} is not a bug entry; only a bug entry has a fix provenance")
    pairs = resolve(shas)
    if branch is None:
        try:
            branch = codescout.git.branch()
        except codescout.CodescoutError:
            raise Refusal("HEAD is detached, so the branch is unknown: pass --branch B")
    old, new = plan_edit(entry.get("body") or "", pairs, branch)
    codescout.box.edit(key, old, new)
    print(key)


def main():
    try:
        write_provenance(sys.argv[1:])
    except Refusal as e:
        print(f"{REFUSAL}{e}")
        return 2
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
