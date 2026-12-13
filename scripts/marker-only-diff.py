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


def is_seg_marker(line):
    """A line whose trimmed text is exactly `<!-- @seg NAME -->` (no other comment inside)."""
    trimmed = line.strip()
    if not (trimmed.startswith(SEG_PREFIX) and trimmed.endswith(CLOSE_SUFFIX)):
        return False
    return "<!--" not in trimmed[len(SEG_PREFIX):-len(CLOSE_SUFFIX)]


def git(*args):
    return subprocess.run(
        ["git", "-c", "core.quotepath=off", *args], capture_output=True, text=True)


def offending_lines(diff):
    """`(path, sign, line)` for every removed line and every added line that is not a marker."""
    found = []
    path = ""
    in_header = False
    for raw in diff.splitlines():
        if raw.startswith("diff --git "):
            in_header = True
        elif in_header and raw.startswith("--- "):
            if raw != "--- /dev/null":
                path = raw[len("--- a/"):]
        elif in_header and raw.startswith("+++ "):
            if raw != "+++ /dev/null":
                path = raw[len("+++ b/"):]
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
    result = git("diff", "-U0", "--no-ext-diff", "HEAD", "--", *paths)
    if result.returncode != 0:
        print(result.stderr.strip(), file=sys.stderr)
        return 2
    found = offending_lines(result.stdout)
    for path, sign, line in found:
        print(f"{path}: {sign}{line}")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
