"""agy (Antigravity CLI) histories: every record here is synthetic, only its shape is the real one."""
import importlib.util
import json
import os
from pathlib import Path
import sqlite3
import sys

import pytest

from test_harness_formatter import project, run_fmt  # noqa: F401  (project is a fixture)
from test_harness_history import history
from test_harness_provenance import add_writes, checkout, invoke, verdicts  # noqa: F401  (checkout is a fixture)

BUNDLED = Path(__file__).resolve().parents[1] / "bundled"
WHEN = "2026-10-10T12:00:00Z"
STAMP = "Created At: 2026-10-10T12:00:00Z\nCompleted At: 2026-10-10T12:00:01Z\n"
EDITED = "Made 1 replacement in the file."


@pytest.fixture(scope="module")
def fp():
    spec = importlib.util.spec_from_file_location("fp_agy", BUNDLED / "file-provenance.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def agy_step(*calls, when=WHEN, ran=None):
    """One planner step and its results. A call is (name, args), plus the fields of its result
    record, or None when the step has no result for it."""
    rows = [{"source": "MODEL", "type": "PLANNER_RESPONSE", "status": "DONE", "created_at": when,
             "tool_calls": [{"name": call[0], "args": call[1]} for call in calls]}]
    for call in calls:
        result = call[2] if len(call) > 2 else {}
        if result is not None:
            rows.append({"source": "MODEL", "type": "GENERIC", "status": "DONE",
                         "created_at": ran or when, "content": STAMP + EDITED} | result)
    return rows


def write(path, **result):
    return ("write_file", {"Path": str(path), "Content": "fn modified(){}\n", "Overwrite": True}, result)


def edit(path, **result):
    return ("edit_file", {"Path": str(path), "Target": "base", "Replacement": "modified"}, result)


def codescout(tool, arguments, **result):
    return ("call_mcp_tool", {"ServerName": "codescout", "ToolName": tool, "Arguments": arguments}, result)


def shell(command, **result):
    return ("run_command", {"CommandLine": command, "WaitMsBeforeAsync": 500}, result)


REFUSED = {"content": STAMP + json.dumps({"ok": False, "error": "old_string not found"})}


def agy_data(env):
    return Path(json.loads(env["FILE_PROVENANCE_AGY_ROOTS_JSON"])[0])


def agy_transcript(data, conversation):
    return data / "brain" / conversation / ".system_generated" / "logs" / "transcript_full.jsonl"


def add_agy(data, conversation, workspace, *steps, parent="", indexed=True):
    """Write one conversation: its transcript and its row in the conversation index."""
    rows = [{"step_index": i} | row for i, row in enumerate(row for step in steps for row in step)]
    path = history(agy_transcript(data, conversation), rows)
    db = sqlite3.connect(data / "conversation_summaries.db")
    db.execute("CREATE TABLE IF NOT EXISTS conversation_summaries (conversation_id TEXT PRIMARY KEY,"
               " workspace_uris TEXT NOT NULL, parent_conversation_id TEXT NOT NULL DEFAULT '')")
    if indexed:
        db.execute("INSERT INTO conversation_summaries VALUES (?, ?, ?)",
                   (conversation, json.dumps([Path(workspace).as_uri()]), parent))
    db.commit()
    db.close()
    return path


@pytest.fixture
def agy(checkout, tmp_path):  # noqa: F811
    root, env = checkout
    data = tmp_path / "antigravity-cli"
    env = env | {"FILE_PROVENANCE_AGY_ROOTS_JSON": json.dumps([str(data)])}
    env = {k: v for k, v in env.items() if not k.startswith("ANTIGRAVITY_")}
    env.update(ANTIGRAVITY_AGENT="1", ANTIGRAVITY_CONVERSATION_ID="me")
    return root, env, data


# Attribution through the command line.

@pytest.mark.parametrize("call", [
    lambda root: write(root / "own.rs"),
    lambda root: edit(root / "own.rs"),
    lambda root: ("edit_file", {"Path": str(root / "own.rs"),
                                "Edits": [{"Target": "base", "Replacement": "modified"}]}),
    lambda root: shell("printf x > own.rs"),
    lambda root: codescout("edit_file", {"path": "own.rs", "old_string": "a", "new_string": "b"}),
    lambda root: codescout("edit_code", {"path": "own.rs", "action": "remove", "symbol": "base"}),
    lambda root: codescout("create_file", {"path": "own.rs", "content": "x", "overwrite": True}),
    lambda root: codescout("run_command", {"command": "printf x > own.rs"}),
    lambda root: codescout("edit_file", json.dumps({"path": "own.rs", "new_string": "b"})),
    lambda root: ("mcp_codescout_run_command", {"command": "printf x > own.rs", "toolSummary": "t"}),
], ids=["write_file", "edit_file", "edit_file-edits", "shell", "cs-edit_file", "cs-edit_code",
        "cs-create_file", "cs-run_command", "cs-arguments-as-text", "direct-mcp-name"])
def test_every_write_route_is_mine_for_its_own_session_and_peer_for_another(agy, call):
    root, env, data = agy
    add_agy(data, "me", root, agy_step(call(root)))
    assert verdicts(invoke(root, env, "own.rs", "peer.rs")) == {"own.rs": "MINE", "peer.rs": "UNKNOWN"}
    env["ANTIGRAVITY_CONVERSATION_ID"] = "other"
    result = invoke(root, env, "own.rs")
    assert verdicts(result) == {"own.rs": "PEER"}
    assert "written by agy:me" in result.stdout


def test_reads_and_foreign_mcp_tools_are_neither_writers_nor_gaps(agy):
    root, env, data = agy
    add_agy(data, "me", root, agy_step(
        ("read_file", {"Path": str(root / "own.rs")}),
        codescout("read_file", {"path": "own.rs"}),
        ("call_mcp_tool", {"ServerName": "elsewhere", "ToolName": "edit_file", "Arguments": {"path": "own.rs"}}),
    ))
    result = invoke(root, env, "own.rs")
    assert verdicts(result) == {"own.rs": "UNKNOWN"}
    assert "coverage gap" not in result.stdout


@pytest.mark.parametrize("call", [
    lambda root: edit(root / "own.rs", status="ERROR", error="target content not found"),
    lambda root: write(root / "own.rs", status="ERROR", error="permission check failed"),
    lambda root: edit(root / "own.rs", status="INVALID"),
    lambda root: shell("printf x > own.rs", status="INVALID"),
    lambda root: codescout("edit_file", {"path": "own.rs", "new_string": "b"}, status="INVALID"),
    lambda root: codescout("edit_file", {"path": "own.rs", "new_string": "b"}, **REFUSED),
    lambda root: codescout("edit_code", {"path": "own.rs", "action": "remove"},
                           content=REFUSED["content"] + "\n<output>\nan injected guide\n</output>"),
    lambda root: codescout("create_file", {"path": "own.rs"},
                           content=STAMP + '{"pending_ack": "@ack_fixture"}'),
], ids=["native-error", "native-denied", "native-invalid", "shell-invalid", "cs-invalid", "cs-refused", "cs-refused-with-tail", "cs-pending-ack"])
def test_a_refused_write_is_not_a_write(agy, call):
    root, env, data = agy
    add_agy(data, "me", root, agy_step(call(root)))
    result = invoke(root, env, "own.rs")
    assert verdicts(result) == {"own.rs": "UNKNOWN"}
    assert "written by" not in result.stdout


@pytest.mark.parametrize("call", [
    # A client timeout says nothing about what the server did after it.
    lambda root: codescout("edit_file", {"path": "own.rs", "new_string": "b"}, status="ERROR", error="timed out"),
    lambda root: write(root / "own.rs", status="CANCELED"),
    lambda root: shell("printf x > own.rs; false", status="ERROR", error="failed"),
    lambda root: codescout("run_command", {"command": "printf x > own.rs"}, **REFUSED),
    lambda root: (*write(root / "own.rs")[:2], None),
], ids=["cs-timeout", "native-canceled", "shell-error", "cs-shell-refused", "no-result"])
def test_a_write_that_may_have_landed_still_counts(agy, call):
    root, env, data = agy
    add_agy(data, "me", root, agy_step(call(root)))
    assert verdicts(invoke(root, env, "own.rs")) == {"own.rs": "MINE"}


def test_parallel_results_pair_with_their_calls_by_position(agy):
    root, env, data = agy
    add_agy(data, "me", root, agy_step(
        edit(root / "own.rs"), edit(root / "peer.rs", status="ERROR", error="target content not found"),
        edit(root / "shared.rs")))
    assert verdicts(invoke(root, env, "own.rs", "peer.rs", "shared.rs")) == {
        "own.rs": "MINE", "peer.rs": "UNKNOWN", "shared.rs": "MINE"}


def test_the_result_of_a_later_step_does_not_answer_a_call_without_one(agy):
    root, env, data = agy
    refused = edit(root / "peer.rs", status="ERROR", error="target content not found")
    message = [{"source": "USER_EXPLICIT", "type": "USER_INPUT", "status": "DONE", "created_at": WHEN}]
    add_agy(data, "me", root, agy_step((*edit(root / "own.rs")[:2], None)), message, agy_step(refused))
    assert verdicts(invoke(root, env, "own.rs", "peer.rs")) == {"own.rs": "MINE", "peer.rs": "UNKNOWN"}


def test_a_failed_planner_step_is_not_the_result_of_an_interrupted_call(agy):
    root, env, data = agy
    message = [{"source": "USER_EXPLICIT", "type": "USER_INPUT", "status": "DONE", "created_at": WHEN}]
    failed = [{"source": "MODEL", "type": "PLANNER_RESPONSE", "status": "ERROR", "created_at": WHEN}]
    add_agy(data, "me", root,
            agy_step((*edit(root / "peer.rs")[:2], None), (*edit(root / "own.rs")[:2], None)), message, failed)
    assert verdicts(invoke(root, env, "own.rs")) == {"own.rs": "MINE"}


def test_a_lost_result_does_not_shift_the_next_one_onto_its_call(agy):
    root, env, data = agy
    add_agy(data, "me", root, agy_step(
        (*edit(root / "own.rs")[:2], None),
        edit(root / "peer.rs", status="ERROR", error="target content not found", step_index=2)))
    assert verdicts(invoke(root, env, "own.rs")) == {"own.rs": "MINE"}


def test_a_write_is_dated_by_the_tool_and_not_by_the_planner_step(agy):
    """The fixture commits at 2026-10-01T12:00:00Z: the step began before it, the tool ran after it."""
    root, env, data = agy
    add_agy(data, "me", root, agy_step(edit(root / "own.rs"),
                                       when="2026-10-01T11:59:30Z", ran="2026-10-01T12:00:20Z"))
    assert verdicts(invoke(root, env, "own.rs")) == {"own.rs": "MINE"}


def test_a_write_without_a_dated_result_keeps_the_date_of_its_step(agy):
    root, env, data = agy
    add_agy(data, "me", root, agy_step((*edit(root / "own.rs")[:2], None), when="2026-09-01T00:00:00Z"))
    result = invoke(root, env, "own.rs")
    assert verdicts(result) == {"own.rs": "UNKNOWN"}
    assert "predate the window" in result.stdout


def test_agy_and_other_harnesses_share_one_policy(agy):
    root, env, data = agy
    add_agy(data, "me", root, agy_step(write(root / "own.rs"), write(root / "shared.rs")))
    add_writes(root, env, "claude-code", "peer", ["shared.rs", "peer.rs"])
    assert verdicts(invoke(root, env, "own.rs", "shared.rs", "peer.rs")) == {
        "own.rs": "MINE", "shared.rs": "SHARED", "peer.rs": "PEER"}


# Whose conversation, and in which directory.

def test_a_subagent_writes_as_its_root_conversation_at_any_depth(agy):
    root, env, data = agy
    add_agy(data, "me", root, agy_step(shell("true")))
    add_agy(data, "child", root, agy_step(shell("true")), parent="me")
    add_agy(data, "grandchild", root, agy_step(write(root / "own.rs")), parent="child")
    result = invoke(root, env, "own.rs")
    assert verdicts(result) == {"own.rs": "MINE"}
    assert "agent grandchild" in result.stdout
    # The shell of the subagent has its own id and names its root in the metadata.
    env.update(ANTIGRAVITY_CONVERSATION_ID="grandchild",
               ANTIGRAVITY_SOURCE_METADATA=json.dumps({"rootConversationId": "me"}))
    assert verdicts(invoke(root, env, "own.rs")) == {"own.rs": "MINE"}


def test_a_parent_cycle_in_the_index_has_no_root(agy):
    root, env, data = agy
    add_agy(data, "me", root, agy_step(write(root / "own.rs")), parent="loop")
    add_agy(data, "loop", root, agy_step(shell("true")), parent="me")
    assert verdicts(invoke(root, env, "own.rs")) == {"own.rs": "UNKNOWN"}


def test_an_unindexed_conversation_is_a_gap_on_its_own_paths_only(agy):
    root, env, data = agy
    add_agy(data, "me", root, agy_step(write(root / "own.rs")))
    add_agy(data, "stranger", root, agy_step(write(root / "peer.rs")), indexed=False)
    result = invoke(root, env, "own.rs", "peer.rs")
    assert verdicts(result) == {"own.rs": "MINE", "peer.rs": "UNKNOWN"}
    assert "native writer identity is unresolved" in result.stdout


@pytest.mark.parametrize("damage", [Path.unlink, lambda index: index.write_text("not a database")],
                         ids=["absent", "corrupt"])
def test_without_the_conversation_index_no_writer_is_named(agy, damage):
    root, env, data = agy
    add_agy(data, "me", root, agy_step(write(root / "own.rs")))
    damage(data / "conversation_summaries.db")
    result = invoke(root, env, "own.rs")
    assert verdicts(result) == {"own.rs": "UNKNOWN"}
    assert "native writer identity is unresolved" in result.stdout


def test_a_relative_write_belongs_to_the_workspace_of_its_conversation(agy, tmp_path):
    root, env, data = agy
    other = tmp_path / "other checkout"
    other.mkdir()
    add_agy(data, "me", other, agy_step(shell("printf x > own.rs"), codescout("edit_file", {"path": "peer.rs"}),
                                        write(root / "shared.rs")))
    assert verdicts(invoke(root, env, "own.rs", "peer.rs", "shared.rs")) == {
        "own.rs": "UNKNOWN", "peer.rs": "UNKNOWN", "shared.rs": "MINE"}


# Discovery, and what a reader that cannot read says.

def test_discovery_reads_the_home_profile(fp, tmp_path):
    data = tmp_path / ".gemini" / "antigravity-cli"
    path = add_agy(data, "me", tmp_path, agy_step(shell("true")))
    found, gaps = fp.discover_agy_histories(tmp_path, {"HOME": str(tmp_path)})
    assert found == {path.resolve(): ("me", "me", tmp_path)}
    assert gaps == []


def test_no_agy_profile_is_no_history_and_no_gap(fp, tmp_path):
    assert fp.discover_agy_histories(tmp_path, {"HOME": str(tmp_path)}) == ({}, [])


@pytest.mark.parametrize("sibling", ["FILE_PROVENANCE_ROOTS", "FILE_PROVENANCE_CODEX_ROOTS_JSON"])
def test_an_isolated_run_never_reads_the_home_profile(fp, tmp_path, sibling):
    """A caller that names the roots of one harness does not get the real agy history beside them."""
    add_agy(tmp_path / ".gemini" / "antigravity-cli", "me", tmp_path, agy_step(shell("true")))
    assert fp.discover_agy_histories(tmp_path, {"HOME": str(tmp_path), sibling: "[]"}) == ({}, [])


def test_an_empty_claude_override_is_no_isolation(fp, tmp_path):
    """The Claude reader takes an empty value as unset and reads the real profile: so does this one."""
    add_agy(tmp_path / ".gemini" / "antigravity-cli", "me", tmp_path, agy_step(shell("true")))
    found, _ = fp.discover_agy_histories(tmp_path, {"HOME": str(tmp_path), "FILE_PROVENANCE_ROOTS": ""})
    assert len(found) == 1


@pytest.mark.parametrize(("uris", "workspace"), [
    ('["file:///first%20one", "file:///second"]', Path("/first one")),
    ('["vscode-remote://host/first"]', None), ("[]", None), ("", None), ("[7]", None),
])
def test_the_workspace_is_the_first_folder_of_the_index_row(fp, tmp_path, uris, workspace):
    add_agy(tmp_path, "me", tmp_path, agy_step(shell("true")))
    db = sqlite3.connect(tmp_path / "conversation_summaries.db")
    db.execute("UPDATE conversation_summaries SET workspace_uris = ?", (uris,))
    db.commit()
    db.close()
    assert fp._agy_index(tmp_path) == {"me": ("", workspace)}


@pytest.mark.skipif(sys.platform == "win32" or not hasattr(os, "geteuid") or os.geteuid() == 0,
                    reason="needs file modes that bind this user")
def test_an_unreadable_directory_is_a_gap_and_not_an_absence(agy):
    root, env, data = agy
    add_agy(data, "me", root, agy_step(write(root / "own.rs")))
    add_agy(data, "peer", root, agy_step(write(root / "own.rs")))
    for closed in (data / "brain" / "peer" / ".system_generated", data / "brain"):
        closed.chmod(0)
        try:
            result = invoke(root, env, "own.rs")
        finally:
            closed.chmod(0o700)
        assert verdicts(result) == {"own.rs": "UNKNOWN"}
        assert "unreadable agy history directory" in result.stdout


@pytest.mark.parametrize("override", ["", "{", "{}", '["relative"]', "[1]"])
def test_a_bad_override_is_a_gap_and_does_not_fall_back(fp, tmp_path, override):
    add_agy(tmp_path / ".gemini" / "antigravity-cli", "me", tmp_path, agy_step(shell("true")))
    found, gaps = fp.discover_agy_histories(
        tmp_path, {"HOME": str(tmp_path), "FILE_PROVENANCE_AGY_ROOTS_JSON": override})
    assert found == {}
    assert [gap.reason for gap in gaps] == ["malformed agy history-root override"]


def test_a_conversation_with_only_the_shortened_transcript_is_a_gap(fp, tmp_path):
    data = tmp_path / ".gemini" / "antigravity-cli"
    full = add_agy(data, "me", tmp_path, agy_step(shell("true")))
    full.rename(full.with_name("transcript.jsonl"))
    found, gaps = fp.discover_agy_histories(tmp_path, {"HOME": str(tmp_path)})
    assert found == {}
    assert [(gap.reason, gap.workspace) for gap in gaps] == [("agy conversation has no full transcript", tmp_path)]


def test_a_discovery_gap_reaches_the_verdict(agy):
    root, env, data = agy
    add_agy(data, "me", root, agy_step(write(root / "own.rs")))
    env["FILE_PROVENANCE_AGY_ROOTS_JSON"] = "{"
    result = invoke(root, env, "own.rs")
    assert verdicts(result) == {"own.rs": "UNKNOWN"}
    assert "malformed agy history-root override" in result.stdout


def test_a_windowed_scan_skips_a_transcript_that_was_not_touched_since(fp, agy):
    root, env, data = agy
    path = add_agy(data, "me", root, agy_step(write(root / "own.rs")))
    os.utime(path, (1000, 1000))
    assert "own.rs" in fp.scan_provenance(root, env).owners
    assert "own.rs" not in fp.scan_provenance(root, env, modified_since=2000).owners


def test_malformed_records_and_arguments_are_gaps(fp, tmp_path):
    path = add_agy(tmp_path / "data", "me", tmp_path, agy_step(
        ("edit_file", {"Path": 7}), ("run_command", {}), codescout("edit_file", "{"), codescout("edit_file", None),
        ("write_file", None), ("mcp_codescout_edit_file", "text"), ("replace_file_content", {"TargetFile": "/x"}),
        ("finish", None)))
    with path.open("a") as stream:
        stream.write('{"step_index": 9, "type": "PLANNER')
    batch = fp.read_agy_history(path, "me", "me", tmp_path)
    assert [op.name for op in batch.operations] == ["finish"]
    assert [gap.reason for gap in batch.gaps] == ["malformed agy history record"] + ["unsupported agy tool call"] * 7
    # Bound to the workspace: a gap without one reaches every path of every checkout.
    assert {gap.workspace for gap in batch.gaps[1:]} == {tmp_path}


def test_an_unreadable_transcript_is_a_gap(fp, tmp_path):
    batch = fp.read_agy_history(tmp_path / "absent.jsonl", "me", "me", tmp_path)
    assert batch.operations == []
    assert [gap.reason for gap in batch.gaps] == ["unreadable agy history source"]


def test_the_written_text_is_evidence_for_the_absorbed_write_rule(fp, tmp_path):
    long = "fn a_function_long_enough_to_be_evidence() {}"
    path = add_agy(tmp_path / "data", "me", tmp_path, agy_step(
        ("write_file", {"Path": "/x/a.rs", "Content": long}),
        ("edit_file", {"Path": "/x/a.rs", "Target": "t", "Replacement": long}),
        ("edit_file", {"Path": "/x/a.rs", "Edits": [{"Target": "t", "Replacement": long}]})))
    operations = fp.read_agy_history(path, "me", "me", tmp_path).operations
    assert [fp.write_texts(op.name, op.input) for op in operations] == [[long]] * 3
    assert len({op.source_id for op in operations}) == 3


# The formatter acts on the verdict.

def test_fmt_mine_formats_the_file_an_agy_session_wrote_and_refuses_a_peer_file(project, tmp_path):  # noqa: F811
    root, env = project
    data = tmp_path / "antigravity-cli"
    env = {k: v for k, v in env.items() if not k.startswith("ANTIGRAVITY_")}
    env.update(FILE_PROVENANCE_AGY_ROOTS_JSON=json.dumps([str(data)]),
               ANTIGRAVITY_AGENT="1", ANTIGRAVITY_CONVERSATION_ID="me")
    add_agy(data, "me", root, agy_step(codescout("edit_file", {"path": "src/own.rs", "new_string": "x"})))
    add_agy(data, "peer", root, agy_step(write(root / "src/peer.rs")))
    peer = (root / "src/peer.rs").read_bytes()
    result = run_fmt(root, env)
    assert (root / "src/own.rs").read_text() == 'pub fn own() {\n    let x = 1;\n    println!("{x}");\n}\n', result.stderr
    assert (root / "src/peer.rs").read_bytes() == peer
    assert result.returncode == 1
    assert "written by agy:peer" in result.stderr
