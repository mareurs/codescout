#!/usr/bin/env python3
"""Check that the working tree differs from HEAD only by added `@seg` marker lines.

usage: scripts/marker-only-diff.py <path>...

Exit 0: `git diff -U0 HEAD -- <path>...` has no removed line and every added line is a
`<!-- @seg NAME -->` marker (the trimmed line, as `is_marker_line` in
`src/markdown/prompt_markers.rs` reads it, `@seg` only).
Exit 1: it lists each offending line as `path: -line` or `path: +line`.
Exit 2: a path is unknown to git (untracked, missing) or no path was given.

A content commit that segments a prompt file adds marker lines and nothing else, so any changed
byte of prompt text shows up here as a removed line.
"""
import subprocess
import sys

SEG_PREFIX = "<!-- @seg "
CLOSE_SUFFIX = " -->"
# Rust's `str::trim` strips Unicode White_Space and nothing else; Python's `str.strip()` also
# strips \x1c-\x1f, so the set is spelled out.
RUST_WHITESPACE = (
    "\t\n\x0b\x0c\r \x85\xa0\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007"
    "\u2008\u2009\u200a\u2028\u2029\u202f\u205f\u3000"
)


def is_seg_marker(line):
    """The `@seg` rule of `classify` in `src/markdown/prompt_markers.rs`.

    The trimmed line is `<!-- @seg `, a body without another `<!--`, then ` -->`; the prefix is
    sliced off first and the suffix is required on the remainder, so `<!-- @seg -->` is not a
    marker. A body that breaks the name rule (`<!-- @seg a b -->`) is still a marker, as in
    Rust, where `segments()` reports the bad name.
    """
    trimmed = line.strip(RUST_WHITESPACE)
    if not trimmed.startswith(SEG_PREFIX):
        return False
    rest = trimmed[len(SEG_PREFIX):]
    if not rest.endswith(CLOSE_SUFFIX):
        return False
    return "<!--" not in rest[:-len(CLOSE_SUFFIX)]


def git(*args):
    """git with the user's configuration neutralised where it changes the diff text."""
    config = ["color.ui=never", "color.diff=never", "core.quotepath=off", "diff.external="]
    flags = [item for c in config for item in ("-c", c)]
    return subprocess.run(["git", *flags, *args], capture_output=True, text=True)


def offending_lines(diff):
    """`(path, sign, line)` for every removed line, every added line that is not a marker and
    every binary change. `sign` is `!` for a binary change."""
    found = []
    path = ""
    in_header = False
    for raw in diff.split("\n"):
        if raw.startswith("diff --git "):
            in_header = True
            path = raw[len("diff --git a/"):].split(" b/")[0]
        elif in_header and raw.startswith("--- "):
            if raw != "--- /dev/null":
                path = raw[len("--- a/"):]
        elif in_header and raw.startswith("+++ "):
            if raw != "+++ /dev/null":
                path = raw[len("+++ b/"):]
        elif in_header and raw.startswith(("Binary files ", "GIT binary patch")):
            found.append((path, "!", raw))
        elif raw.startswith("@@"):
            in_header = False
        elif in_header:
            continue
        elif raw.startswith("-"):
            found.append((path, "-", raw[1:]))
        elif raw.startswith("+") and not is_seg_marker(raw[1:]):
            found.append((path, "+", raw[1:]))
    return found


def main(paths):
    if not paths:
        print("usage: marker-only-diff.py <path>...", file=sys.stderr)
        return 2
    for path in paths:
        if git("ls-files", "--error-unmatch", "--", path).returncode != 0:
            print(f"{path}: not tracked by git", file=sys.stderr)
            return 2
    result = git(
        "diff", "-U0", "--no-color", "--no-ext-diff", "--no-textconv", "--no-renames",
        "--src-prefix=a/", "--dst-prefix=b/", "HEAD", "--", *paths)
    if result.returncode != 0:
        print(result.stderr.strip(), file=sys.stderr)
        return 2
    found = offending_lines(result.stdout)
    for path, sign, line in found:
        print(f"{path}: {sign}{line}")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
