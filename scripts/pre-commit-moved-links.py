#!/usr/bin/env python3
"""Warn when a commit moves a markdown file to another folder and leaves its relative links dead.

A relative link is read from the folder of its file. A file that moves to another folder keeps the
text of its links, so a link that named a neighbour (`(other.md)`) now names a file that does not
exist there. The sibling check `pre-commit-orphaned-citations.sh` asks who cites the moved file;
it never reads the moved file, so it cannot see this. Found at `doc(move)`: a tracker moved from
`docs/trackers/` to `docs/research/` kept 11 dead links.

A link is reported when the move broke it: its target exists at HEAD from the old folder and is
absent from the staged tree from the new folder. A link that was dead before the move is not the
move's doing. A URL, an anchor (`#x`), an absolute path and a `mailto:` are no relative link, and
a fenced code block holds none. The link syntax is the one `relayout::link_targets` reads: an
inline `](target)` and a reference definition `[id]: target`.

WARNING, NEVER A REFUSAL, as in the sibling check: the commit may repoint the link in the same
commit (then the staged tree resolves it and the check is silent), or a link may be a deliberate
example. It prints what it found and exits 0. Read-only: it reads the staged blob of the moved
file (`git show :<path>`) and the index, so a partial commit's temporary index is respected.
"""

from __future__ import annotations

import posixpath
import re
import subprocess
import sys

LIMIT = 20

INLINE = re.compile(r"\]\(\s*<?([^)\s>]+)")
DEFINITION = re.compile(r"^ {0,3}\[[^\]\n]+\]:[ \t]*<?([^\s>]+)", re.MULTILINE)


def git(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["git", *args], capture_output=True, text=True, check=False)


def renames() -> list[tuple[str, str]]:
    """The staged renames `(source, destination)` of markdown files that change folder."""
    out = git("diff", "--cached", "--name-status", "-M", "-z").stdout
    fields = out.split("\0")
    found: list[tuple[str, str]] = []
    i = 0
    while i < len(fields) and fields[i]:
        status = fields[i]
        if status.startswith(("R", "C")):
            src, dst = fields[i + 1], fields[i + 2]
            i += 3
            if status.startswith("R") and dst.endswith(".md"):
                if posixpath.dirname(src) != posixpath.dirname(dst):
                    found.append((src, dst))
        else:
            i += 2
    return found


def link_targets(text: str) -> list[tuple[int, str]]:
    """The 1-based line and the target of each link of `text`, outside fenced code blocks."""
    found: list[tuple[int, str]] = []
    fence = False
    for number, line in enumerate(text.split("\n"), start=1):
        if line.lstrip().startswith(("```", "~~~")):
            fence = not fence
            continue
        if fence:
            continue
        found += [(number, m.group(1)) for m in INLINE.finditer(line)]
        found += [(number, m.group(1)) for m in DEFINITION.finditer(line)]
    return found


def relative_base(target: str) -> str | None:
    """The path part of a relative link, or None for a URL, an anchor or an absolute path."""
    if target.startswith(("#", "/", "mailto:")) or "://" in target:
        return None
    base = re.split(r"[#?]", target, maxsplit=1)[0]
    return base or None


def resolve(folder: str, base: str) -> str | None:
    """`base` read from `folder`, normalised; None when it climbs above the repository root."""
    path = posixpath.normpath(posixpath.join(folder, base))
    return None if path == ".." or path.startswith("../") else path


def at_head(path: str) -> bool:
    return git("cat-file", "-e", f"HEAD:{path.rstrip('/')}").returncode == 0


def in_index(path: str) -> bool:
    return bool(git("ls-files", "--cached", "--", path.rstrip("/")).stdout.strip())


def main() -> int:
    dead: list[tuple[str, int, str]] = []
    for src, dst in renames():
        blob = git("show", f":{dst}")
        if blob.returncode != 0:
            continue
        for line, target in link_targets(blob.stdout):
            base = relative_base(target)
            if base is None:
                continue
            old = resolve(posixpath.dirname(src), base)
            new = resolve(posixpath.dirname(dst), base)
            if old and new and at_head(old) and not in_index(new):
                dead.append((dst, line, target))
    if not dead:
        return 0
    lines = [
        "",
        "note: this commit MOVES a file to another folder, and some of its relative links no",
        "longer resolve from there.",
        "",
    ]
    for dst, line, target in dead[:LIMIT]:
        lines.append(f"  {dst}:{line}: ({target})")
    if len(dead) > LIMIT:
        lines.append(f"  ... and {len(dead) - LIMIT} more")
    lines += [
        "",
        "Not a refusal. A link is read from the folder of its file, so it names another file",
        "after the move. Each link above named a file that exists at HEAD from the old folder.",
        "Repoint them in THIS commit: `doc(action=\"move\")` does it for you.",
        "",
    ]
    print("\n".join(lines), file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
