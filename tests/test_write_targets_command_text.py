"""The shell write patterns of `write_targets.static_targets` read command text, not text.

A document body passed in a heredoc, a commit message and any other quoted text can hold `echo x >
src/main.rs`. That is data. It must not name a target, because a false target makes the scan credit a
session with a file it never wrote, and `scripts/fmt-mine.sh` formats the files the scan calls MINE.
"""
from __future__ import annotations

import pytest

from test_write_targets_cache import wt  # noqa: F401  (fixture)

SHELLS = ("Bash", "mcp__codescout__run_command")


def shell_targets(wt, name, cmd):
    return list(wt.static_targets(name, {"command": cmd}))


# (why, the command) -- the text names a write, and the command writes none of it.
TEXT_IS_NOT_A_WRITE = [
    ("a redirect in a quoted heredoc body", "cat <<'EOF'\necho x > src/main.rs\nEOF"),
    ("a redirect in an unquoted heredoc body", "cat <<EOF\necho x >> src/main.rs\nEOF"),
    ("tee, sed -i, rm and touch in a heredoc body",
     "cat <<'EOF'\necho x | tee src/a.rs\nsed -i 's/a/b/' src/b.rs\nrm src/c.rs\ntouch src/d.rs\nEOF"),
    ("a relocation at the start of a line in a heredoc body", "cat <<'EOF'\nmv src/a.rs src/b.rs\nEOF"),
    ("a redirect in a double-quoted commit message", 'git commit -m "see: echo x > src/a.rs"'),
    ("a redirect in a single-quoted argument", "echo 'a > src/a.rs'"),
    ("a redirect in a comment", "ls # echo x > src/a.rs"),
]

# (the command, its targets) -- the same shapes with the write outside the text.
TEXT_AROUND_A_WRITE = [
    ("echo x > src/a.rs", ["src/a.rs"]),
    ("echo x >> src/a.rs", ["src/a.rs"]),
    ("cat > src/a.rs <<'EOF'\nbody > src/not-a-target.rs\nEOF", ["src/a.rs"]),
    ("cat <<'EOF' > src/a.rs\nbody > src/not-a-target.rs\nEOF", ["src/a.rs"]),
    ("cat <<'EOF'\nbody\nEOF\nrm src/b.rs", ["src/b.rs"]),
    ("cat <<'EOF' > a.txt\nx\nEOF\nmv src/a.rs src/b.rs", ["a.txt", "src/a.rs", "src/b.rs"]),
    ("echo 'a' && touch src/a.rs", ["src/a.rs"]),
    ("sed -i 's/a/b/' src/a.rs", ["src/a.rs"]),
    ("echo x | tee src/a.rs", ["src/a.rs"]),
    ("codescout doc create --kind plan --title t --rel-path docs/p.md --body - <<'EOF'\n"
     "run: echo x > src/main.rs\nand cp a.txt b.txt\nEOF", ["docs/p.md"]),
]


@pytest.mark.parametrize("name", SHELLS)
@pytest.mark.parametrize("why,cmd", TEXT_IS_NOT_A_WRITE, ids=[w for w, _ in TEXT_IS_NOT_A_WRITE])
def test_text_that_names_a_write_names_no_target(wt, name, why, cmd):
    assert shell_targets(wt, name, cmd) == [], why


@pytest.mark.parametrize("name", SHELLS)
@pytest.mark.parametrize("cmd,want", TEXT_AROUND_A_WRITE, ids=[c[:40] for c, _ in TEXT_AROUND_A_WRITE])
def test_a_write_outside_the_text_keeps_its_target(wt, name, cmd, want):
    assert sorted(shell_targets(wt, name, cmd)) == sorted(want)


# KNOWN LOSS, deliberate: a write inside a quoted `bash -c` string is text to `_in_shell_syntax`, so
# the scan reads no target for it. UNKNOWN is the safe direction; a confident wrong name is not.
def test_a_write_inside_a_quoted_shell_string_is_not_read(wt):
    assert shell_targets(wt, "Bash", "bash -c 'echo x > src/a.rs'") == []
