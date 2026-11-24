"""A `doc` write issued through the door, `codescout call doc '<json>'`, is attributed like the
MCP tool's write (`write_targets.door_calls`).

The transcript holds the door call as a shell command. These cases pin which command shapes are
read and, as important, which are NOT: every shape the scan cannot read for certain is UNKNOWN,
never a guess.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest

from test_harness_history import claude_call, claude_result, history
from test_harness_provenance import checkout  # noqa: F401  (checkout is a fixture)
from test_write_targets_cache import CATALOG, fp, wt  # noqa: F401  (fixtures)

BUNDLED = Path(__file__).resolve().parent.parent / "bundled"
sys.path.insert(0, str(BUNDLED))

SHELLS = ("Bash", "mcp__codescout__run_command")
UPDATE = '{"action":"update","rel_path":"docs/a.md","new_rel_path":"docs/b.md","id":"fixture-artifact-id"}'


def targets(fp, wt, name, cmd):
    inp = {"command": cmd}
    return list(wt.static_targets(name, inp)) + list(fp.catalog_targets(name, inp))


# (the shell command, the targets of its door write)
READ = [
    ("codescout call doc '%s'" % UPDATE, ["docs/a.md", "docs/b.md", "docs/x.md"]),
    ("cd /repo && codescout call doc '%s'" % UPDATE, ["docs/a.md", "docs/b.md", "docs/x.md"]),
    ("true; codescout call doc '%s' | jq .id" % UPDATE, ["docs/a.md", "docs/b.md", "docs/x.md"]),
    ("codescout call doc '{\"action\":\"create\",\"rel_path\":\"docs/n.md\",\"title\":\"t\"}'",
     ["docs/n.md"]),
    # A heredoc with a quoted delimiter is the safe form for a body with quotes and backticks.
    ("codescout call doc - <<'EOF'\n"
     "{\"action\":\"create\",\"rel_path\":\"docs/n.md\",\"body\":\"`x` and $y \\\"q\\\"\"}\nEOF",
     ["docs/n.md"]),
    # `$` in a body does not move the target, so the call is still attributed.
    ("codescout call doc '{\"action\":\"update\",\"id\":\"fixture-artifact-id\","
     "\"patch\":{\"body\":\"costs $5\"}}'", ["docs/x.md"]),
    ("codescout call doc '{\"action\":\"move\",\"id\":\"fixture-artifact-id\","
     "\"new_rel_path\":\"docs/archive/x.md\"}'", ["docs/archive/x.md", "docs/x.md"]),
    ("codescout call doc '{\"action\":\"update\",\"id\":\"fixture-artifact-id\"}'; "
     "codescout call doc '{\"action\":\"create\",\"rel_path\":\"docs/n.md\"}'",
     ["docs/n.md", "docs/x.md"]),
    # A second door call after the heredoc of the first.
    ("codescout call doc - <<'EOF'\n{\"action\":\"create\",\"rel_path\":\"docs/n.md\"}\nEOF\ncodescout call doc '%s'" % UPDATE,
     ["docs/n.md", "docs/a.md", "docs/b.md", "docs/x.md"]),
    # Text that is closed before the call does not hide it: a closed heredoc, a closed quote, a
    # here-string (no body), a comment with an apostrophe, an escaped quote.
    ("cat <<'EOF'\nnote\nEOF\ncodescout call doc '%s'" % UPDATE, ["docs/a.md", "docs/b.md", "docs/x.md"]),
    ("echo 'a'; codescout call doc '%s'" % UPDATE, ["docs/a.md", "docs/b.md", "docs/x.md"]),
    ("cat <<< hi\ncodescout call doc '%s'" % UPDATE, ["docs/a.md", "docs/b.md", "docs/x.md"]),
    ("# it's done\ncodescout call doc '%s'" % UPDATE, ["docs/a.md", "docs/b.md", "docs/x.md"]),
    ("echo \\' ; codescout call doc '%s'" % UPDATE, ["docs/a.md", "docs/b.md", "docs/x.md"]),
    # A heredoc is cleared when it closes, and `<<-` ignores the indent of its delimiter: only the
    # call after the example is read.
    ("cat <<'EOF'\nnote\nEOF\necho x\ncodescout call doc '%s'" % UPDATE,
     ["docs/a.md", "docs/b.md", "docs/x.md"]),
    ("cat <<-EOF\n\tcodescout call doc '{\"action\":\"create\",\"rel_path\":\"docs/n.md\"}'\n\tEOF\n"
     "codescout call doc '%s'" % UPDATE, ["docs/a.md", "docs/b.md", "docs/x.md"]),
]
NOT_READ = [
    ("find, a read", "codescout call doc '{\"action\":\"find\",\"rel_path\":\"docs/a.md\"}'"),
    ("a read with an id", "codescout call doc '{\"action\":\"get\",\"id\":\"fixture-artifact-id\"}'"),
    ("`--schema`", "codescout call doc --schema"),
    ("input from a file", "codescout call doc @/tmp/in.json"),
    ("input piped to stdin", "cat in.json | codescout call doc -"),
    ("stdin with an unquoted heredoc, which the shell expands",
     "codescout call doc - <<EOF\n{\"action\":\"create\",\"rel_path\":\"docs/n.md\"}\nEOF"),
    ("a heredoc that belongs to a later line",
     "codescout call doc -\ncat <<'EOF'\n{\"action\":\"create\",\"rel_path\":\"docs/n.md\"}\nEOF"),
    ("`--project`, which moves the base of a relative path",
     "codescout call doc --project /other '{\"action\":\"create\",\"rel_path\":\"docs/n.md\"}'"),
    ("`--project=`", "codescout call doc --project=/other '{\"action\":\"create\",\"rel_path\":\"docs/n.md\"}'"),
    ("a target the shell expands, in a double-quoted argument",
     'codescout call doc "{\\"action\\":\\"create\\",\\"rel_path\\":\\"docs/$NAME.md\\"}"'),
    ("a backtick in an id", "codescout call doc '{\"action\":\"update\",\"id\":\"a`b\"}'"),
    ("an unclosed quote", "codescout call doc '{\"action\":\"create\",\"rel_path\":\"docs/n.md\"}"),
    ("input that is not JSON", "codescout call doc '{not json}'"),
    ("a JSON value that is not an object", "codescout call doc '[1,2]'"),
    ("a heredoc body that is not an object", "codescout call doc - <<'EOF'\n[1,2]\nEOF"),
    ("the door named as an argument", "echo codescout call doc '%s'" % UPDATE),
    ("the door named in a search", "grep -rn 'codescout call doc' scripts"),
    ("another verb", "codescout box residuals add < entry.json"),
    ("another tool name", "codescout call docs '%s'" % UPDATE),
    ("an unknown id", "codescout call doc '{\"action\":\"update\",\"id\":\"unknown-id\"}'"),
    # An example inside text is not a call: it must not name an author.
    ("an example in a quoted heredoc body",
     "cat <<'EOF'\ncodescout call doc '%s'\nEOF" % UPDATE),
    ("an example in an unquoted heredoc body",
     "cat <<EOF\ncodescout call doc '%s'\nEOF" % UPDATE),
    ("an example in a `<<-` heredoc body, indented with a tab",
     "cat <<-EOF\n\tcodescout call doc '%s'\n\tEOF" % UPDATE),
    ("an example in the body of the second heredoc of one line",
     "cat <<A <<B\na\nA\ncodescout call doc '%s'\nB" % UPDATE),
    ("an example in the first of two heredocs of one line",
     "cat <<A <<B\ncodescout call doc '%s'\nA\nb\nB" % UPDATE),
    ("an example in a single-quoted message",
     "git commit -m 'text\ncodescout call doc \"{\\\"action\\\":\\\"create\\\",\\\"rel_path\\\":\\\"docs/x.md\\\"}\"\nmore'"),
    ("an example in a heredoc body, with more commands after it",
     "cat <<'EOF'\ncodescout call doc '%s'\nEOF\necho done" % UPDATE),
    ("an escaped quote does not close a double-quoted message",
     "echo \"say \\\"hi\ncodescout call doc '%s'\nmore\"" % UPDATE),
    ("an example after an apostrophe that never closes",
     "echo it's\ncodescout call doc '%s'" % UPDATE),
]


@pytest.mark.parametrize("name", SHELLS)
@pytest.mark.parametrize("cmd,want", READ, ids=[c[:40] for c, _ in READ])
def test_a_door_write_is_attributed_from_the_command_text(fp, wt, name, cmd, want):
    assert targets(fp, wt, name, cmd) == want


@pytest.mark.parametrize("name", SHELLS)
@pytest.mark.parametrize("why,cmd", NOT_READ, ids=[w for w, _ in NOT_READ])
def test_a_door_call_that_is_not_readable_for_certain_attributes_nothing(fp, wt, name, why, cmd):
    assert targets(fp, wt, name, cmd) == [], why


def test_only_the_shell_tools_carry_a_door_call(wt):
    cmd = "codescout call doc '%s'" % UPDATE
    for name in ("Edit", "Write", "mcp__codescout__doc", "mcp__codescout__read_file", "unknown_tool"):
        assert wt.door_calls(name, {"command": cmd}) == [], name
    for inp in (None, "text", {"command": 5}, {}):
        assert wt.door_calls("Bash", inp) == [], inp


def test_a_door_write_counts_as_a_write_and_a_door_read_does_not(wt):
    write = {"command": "codescout call doc '%s'" % UPDATE}
    read = {"command": "codescout call doc '{\"action\":\"find\"}'"}
    assert wt.writes_through_the_door("Bash", write)
    assert not wt.writes_through_the_door("Bash", read)
    assert not wt.writes_through_the_door("Bash", {"command": "ls"})


# The short form of the door, `codescout doc create|update|move|link <flags>`, is the same write as
# its JSON spelling, so the scan must read the same targets from it. Each pair is the short command
# and the door input it stands for; the test compares the two spellings, so a change to how the JSON
# form is read moves both.
# Issue: docs/issues/archive/2026-11-22-file-provenance-does-not-read-the-doc-short-form.md
CREATE = {"action": "create", "rel_path": "docs/n.md"}
UPDATE_BY_ID = {"action": "update", "id": "fixture-artifact-id"}
SHORT_PAIRS = [
    ("codescout doc create --kind spec --title t --rel-path docs/n.md --body - <<'EOF'\nb `x` $y\nEOF", CREATE),
    ("codescout doc create --kind spec --title t --rel-path=docs/n.md", CREATE),
    ("codescout doc create --rel-path docs/n.md --kind spec --title 'a b' --tags x,y", CREATE),
    ("codescout doc update fixture-artifact-id --body - <<'EOF'\nb\nEOF", UPDATE_BY_ID),
    ("codescout doc update --title 'a b' fixture-artifact-id", UPDATE_BY_ID),
    ("codescout doc update fixture-artifact-id --patch-params '{\"a\":\"$V\"}' --force", UPDATE_BY_ID),
    ("codescout doc update --json fixture-artifact-id --body -", UPDATE_BY_ID),
    ("cd /repo && codescout doc update fixture-artifact-id --body -", UPDATE_BY_ID),
    ("true; codescout doc update fixture-artifact-id --status done | jq .id", UPDATE_BY_ID),
    # An unquoted heredoc rewrites the body, and the body does not move the target.
    ("codescout doc update fixture-artifact-id --body - <<EOF\nb $x\nEOF", UPDATE_BY_ID),
    ("codescout doc move fixture-artifact-id --new-rel-path docs/archive/x.md",
     {"action": "move", "id": "fixture-artifact-id", "new_rel_path": "docs/archive/x.md"}),
    ("codescout doc link --src fixture-artifact-id --dst other-id --rel supersedes",
     {"action": "link", "src_id": "fixture-artifact-id", "dst_id": "other-id", "rel": "supersedes"}),
]
SHORT_NOT_READ = [
    ("a read, get", "codescout doc get fixture-artifact-id"),
    ("a read, find", "codescout doc find --kind bug"),
    ("`--project`, which moves the base of a relative path",
     "codescout doc create --kind spec --title t --rel-path docs/n.md --project /other --body -"),
    ("`--project=`", "codescout doc create --kind spec --title t --rel-path docs/n.md --project=/other"),
    ("`--repo`, a root the call's cwd does not name",
     "codescout doc create --kind spec --title t --rel-path docs/n.md --repo other"),
    ("a flag the scan does not know",
     "codescout doc create --kind spec --title t --rel-path docs/n.md --bogus"),
    ("a target the shell expands, in a double-quoted argument",
     'codescout doc create --kind spec --title t --rel-path "docs/$NAME.md"'),
    ("a backtick in an id", "codescout doc update 'a`b' --body -"),
    ("a create with no path", "codescout doc create --kind spec --title t"),
    ("an update with no id", "codescout doc update --body -"),
    ("an unclosed quote", "codescout doc create --kind spec --title 't --rel-path docs/n.md"),
    ("the verb named as an argument", "echo codescout doc update fixture-artifact-id --body -"),
    ("the verb named in a search", "grep -rn 'codescout doc create' scripts"),
    ("another subcommand", "codescout docs update fixture-artifact-id --body -"),
    ("an unknown id", "codescout doc update unknown-id --body -"),
    ("an example in a quoted heredoc body",
     "cat <<'EOF'\ncodescout doc update fixture-artifact-id --body -\nEOF"),
    ("an example in a single-quoted message",
     "git commit -m 'codescout doc update fixture-artifact-id --body -'"),
]


@pytest.mark.parametrize("name", SHELLS)
@pytest.mark.parametrize("cmd,door_input", SHORT_PAIRS, ids=[c[:40] for c, _ in SHORT_PAIRS])
def test_a_short_form_write_has_the_targets_of_its_json_form(fp, wt, name, cmd, door_input):
    json_form = "codescout call doc '%s'" % json.dumps(door_input)
    want = targets(fp, wt, name, json_form)
    assert want, "the JSON form must be attributed, or this pair pins nothing"
    assert targets(fp, wt, name, cmd) == want


@pytest.mark.parametrize("name", SHELLS)
@pytest.mark.parametrize("why,cmd", SHORT_NOT_READ, ids=[w for w, _ in SHORT_NOT_READ])
def test_a_short_form_call_that_is_not_readable_for_certain_attributes_nothing(fp, wt, name, why, cmd):
    assert targets(fp, wt, name, cmd) == [], why


def test_a_short_form_write_counts_as_a_write_and_a_short_read_does_not(wt):
    assert wt.writes_through_the_door("Bash", {"command": "codescout doc update fixture-artifact-id --body -"})
    assert wt.writes_through_the_door("Bash", {"command": "codescout doc move fixture-artifact-id --new-rel-path docs/y.md"})
    assert not wt.writes_through_the_door("Bash", {"command": "codescout doc get fixture-artifact-id"})
    assert not wt.writes_through_the_door("Bash", {"command": "codescout doc find --kind bug"})


def test_only_the_shell_tools_carry_a_short_form_call(wt):
    cmd = "codescout doc update fixture-artifact-id --body -"
    for name in ("Edit", "Write", "mcp__codescout__doc", "mcp__codescout__read_file", "unknown_tool"):
        assert wt.door_calls(name, {"command": cmd}) == [], name


def _shell_history(root, env, cmd):
    rows = [claude_call(name="Bash", inp={"command": cmd}, call="d1", sid="me", cwd=root),
            claude_result(call="d1")]
    history(Path(env["FILE_PROVENANCE_ROOTS"]) / "me.jsonl", rows)


def test_a_door_write_by_key_is_attributed_by_the_scan(fp, checkout, monkeypatch):  # noqa: F811
    root, env = checkout
    env = env | {"FILE_PROVENANCE_CACHE_DIR": ""}
    _shell_history(root, env, "codescout call doc '{\"action\":\"update\",\"id\":\"[[x]]\","
                              "\"patch\":{\"status\":\"done\"}}'")
    top = Path(fp.checkout_root(str(root)))
    monkeypatch.setattr(fp, "catalog_paths", lambda: {})
    monkeypatch.setattr(fp, "catalog_live_paths", lambda: [str(top / "docs" / "trackers" / "x.md")])
    scan = fp.scan_provenance(root, env)
    assert "docs/trackers/x.md" in scan.owners, scan.owners
    assert not [g for g in scan.gaps if g.reason == "write target is not recoverable"], scan.gaps


def test_a_door_write_whose_target_is_not_recoverable_is_a_gap(fp, checkout, monkeypatch):  # noqa: F811
    root, env = checkout
    env = env | {"FILE_PROVENANCE_CACHE_DIR": ""}
    _shell_history(root, env, "codescout call doc '{\"action\":\"update\",\"id\":\"unknown-id\"}'")
    monkeypatch.setattr(fp, "catalog_paths", lambda: {})
    monkeypatch.setattr(fp, "catalog_live_paths", lambda: [])
    scan = fp.scan_provenance(root, env)
    assert [g for g in scan.gaps if g.reason == "write target is not recoverable"], scan.gaps


def test_a_door_read_and_an_unreadable_door_call_are_not_gaps(fp, checkout, monkeypatch):  # noqa: F811
    root, env = checkout
    env = env | {"FILE_PROVENANCE_CACHE_DIR": ""}
    _shell_history(root, env, "codescout call doc '{\"action\":\"find\",\"kind\":\"spec\"}'; "
                              "codescout call doc @in.json")
    monkeypatch.setattr(fp, "catalog_paths", lambda: {})
    monkeypatch.setattr(fp, "catalog_live_paths", lambda: [])
    scan = fp.scan_provenance(root, env)
    assert not [g for g in scan.gaps if g.reason == "write target is not recoverable"], scan.gaps
