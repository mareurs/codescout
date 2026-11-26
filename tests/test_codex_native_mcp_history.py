"""Exercise actual paginated McpToolCall envelope shape with bounded synthetic writes."""
import importlib
import json
from pathlib import Path
import sys

import pytest

from test_harness_provenance import checkout, invoke, verdicts
from test_harness_formatter import project, run_fmt, snapshot

BUNDLED = Path(__file__).resolve().parents[1] / "bundled"
sys.path.insert(0, str(BUNDLED))
codex = importlib.import_module("codex_history")


def meta(root, **patch):
    return {"type":"session_meta", "ordinal":0, "timestamp":"2026-10-11T15:42:17.771Z",
            "payload":{"id":"root-1", "session_id":"root-1", "cwd":str(root),
                       "source":"vscode", "cli_version":"0.160.0", "history_mode":"paginated", **patch}}


def mcp_item(root, *, call="exec-write-1", tool="create_file", arguments=None,
             result=True, ordinal=10, thread="root-1", **patch):
    item = {"type":"McpToolCall", "id":call, "server":"codescout", "tool":tool,
            "arguments":arguments if arguments is not None else {"path":"own.rs", "content":"fn own() {}"},
            "status":"completed", "result":{"content":[{"type":"text", "text":'{"ok":true}'}], "isError":False}
                if result is True else result, "error":None, **patch}
    return {"type":"event_msg", "ordinal":ordinal, "timestamp":"2026-10-11T15:42:32.363Z",
            "payload":{"type":"item_completed", "thread_id":thread, "turn_id":"turn-1",
                       "started_at_ms":1791733352363, "completed_at_ms":1791733352363, "item":item}}


def read(tmp_path, rows):
    path = tmp_path / "native.jsonl"
    path.write_text("".join(json.dumps(row) + "\n" for row in rows))
    return codex.read_codex_history(path)


def test_native_mcp_write_retains_native_call_root_arguments_and_result(tmp_path):
    batch = read(tmp_path, [meta(tmp_path), mcp_item(tmp_path)])
    assert not batch.gaps
    assert len(batch.operations) == 1
    op = batch.operations[0]
    assert (op.call_id, op.principal, op.agent_id, op.name, op.cwd, op.outcome, op.atomic) == (
        "exec-write-1", "codex:root-1", None, "mcp__codescout__create_file", tmp_path, "possible-write", True)
    assert op.input == {"path":"own.rs", "content":"fn own() {}"}
    assert op.timestamp == "2026-10-11T15:42:32.363Z"


def test_native_child_parent_copy_uses_native_child_boundary_not_fork_boundary(tmp_path):
    source = {"subagent":{"thread_spawn":{"parent_thread_id":"root-1", "depth":1}}}
    batch = read(tmp_path, [
        meta(tmp_path, id="child-1", source=source, parent_thread_id="root-1",
             forked_from_id="root-1", subagent_history_start_ordinal=10),
        mcp_item(tmp_path, call="parent-write", ordinal=1),
        mcp_item(tmp_path, call="child-write", ordinal=10, thread="child-1"),
    ])
    assert not batch.gaps
    assert [op.call_id for op in batch.operations] == ["child-write"]
    assert (batch.operations[0].principal, batch.operations[0].agent_id, batch.operations[0].is_child) == (
        "codex:root-1", "child-1", True)


@pytest.mark.parametrize("patch", [
    {"id":"child-1", "source":{"subagent":{"thread_spawn":{"parent_thread_id":"parent-1"}}},
     "parent_thread_id":"parent-1", "forked_from_id":"other-parent", "subagent_history_start_ordinal":10},
    {"id":"child-1", "source":{"subagent":{"thread_spawn":{"parent_thread_id":"root-1"}}},
     "parent_thread_id":"root-1", "forked_from_id":"root-1", "subagent_history_start_ordinal":None},
])
def test_native_child_conflict_or_missing_boundary_cannot_claim_authorship(tmp_path, patch):
    batch = read(tmp_path, [meta(tmp_path, **patch), mcp_item(tmp_path, thread="child-1")])
    assert not batch.operations
    assert batch.gaps


@pytest.mark.parametrize("tool,body,outcome,atomic", [
    ("create_file", {"ok":False, "error":"refused"}, "no-write-refused", True),
    ("run_command", {"exit_code":1, "stdout":"partial write"}, "partial-error", False),
    ("run_command", {"ok":False, "error":"refused"}, "partial-error", False),
])
def test_native_mcp_refusal_and_failed_shell_keep_different_write_outcomes(tmp_path, tool, body, outcome, atomic):
    result = {"content":[{"type":"text", "text":json.dumps(body)}], "isError":False}
    batch = read(tmp_path, [meta(tmp_path), mcp_item(tmp_path, tool=tool,
        arguments={"command":"touch partial.rs"} if tool=="run_command" else None, result=result)])
    assert len(batch.operations) == 1
    assert (batch.operations[0].outcome, batch.operations[0].atomic) == (outcome, atomic)


def test_native_mcp_missing_result_retains_possible_writer(tmp_path):
    batch = read(tmp_path, [meta(tmp_path), mcp_item(tmp_path, result=None)])
    assert len(batch.operations) == 1
    assert batch.operations[0].outcome == "missing-result"


def test_native_mcp_duplicate_keeps_one_call_but_distinct_ids_keep_equal_inputs(tmp_path):
    same = mcp_item(tmp_path)
    batch = read(tmp_path, [meta(tmp_path), same, same, mcp_item(tmp_path, call="exec-write-2", ordinal=11)])
    assert not batch.gaps
    assert [op.call_id for op in batch.operations] == ["exec-write-1", "exec-write-2"]


def test_native_mcp_conflicting_call_result_retains_gap(tmp_path):
    batch = read(tmp_path, [meta(tmp_path), mcp_item(tmp_path), mcp_item(tmp_path, ordinal=11, result=None)])
    assert batch.gaps
    assert len(batch.operations) == 1


@pytest.mark.parametrize("patch", [{"server":"foreign"}, {"tool":"future_write"}, {"arguments":"wrong"}, {"id":None}])
def test_unknown_or_malformed_native_mcp_has_coverage_gap(tmp_path, patch):
    batch = read(tmp_path, [meta(tmp_path), mcp_item(tmp_path, **patch)])
    assert not batch.operations
    assert batch.gaps


def test_native_mcp_thread_mismatch_does_not_borrow_root_identity(tmp_path):
    batch = read(tmp_path, [meta(tmp_path), mcp_item(tmp_path, thread="other-thread")])
    assert not batch.operations
    assert batch.gaps


def test_recovered_inner_call_does_not_clear_opaque_wrapper_coverage(tmp_path):
    wrapper = {"type":"response_item", "ordinal":9, "timestamp":"2026-10-11T15:42:31Z",
               "payload":{"type":"custom_tool_call", "name":"exec", "namespace":"functions",
                          "call_id":"outer-call", "input":"await tools.mcp__codescout__create_file(...);"}}
    batch = read(tmp_path, [meta(tmp_path), wrapper, mcp_item(tmp_path)])
    assert len(batch.operations) == 1
    assert batch.operations[0].principal == "codex:root-1"
    assert any("wrapper" in gap.reason for gap in batch.gaps)
def namespaced_response(ordinal, call, tool, arguments, *, namespace="mcp__codescout", turn="turn-1"):
    return {
        "type": "response_item",
        "ordinal": ordinal,
        "timestamp": "2026-10-11T15:42:31Z",
        "payload": {
            "type": "function_call",
            "call_id": call,
            "namespace": namespace,
            "name": tool,
            "arguments": json.dumps(arguments),
            "internal_chat_message_metadata_passthrough": {"turn_id": turn},
        },
    }


def namespaced_output(ordinal, call, text='{"status":"ok"}'):
    return {
        "type": "response_item",
        "ordinal": ordinal,
        "payload": {
            "type": "function_call_output",
            "call_id": call,
            "output": [{"type": "input_text", "text": text}],
        },
    }


def test_direct_namespaced_mcp_writer_is_mine_before_and_after_resume(checkout):
    root, env = checkout
    history = Path(json.loads(env["FILE_PROVENANCE_CODEX_ROOTS_JSON"])[0]) / "root-1.jsonl"
    history.parent.mkdir(parents=True, exist_ok=True)
    write_args = {"path": "own.rs", "old_string": "before", "new_string": "after"}
    rows = [
        meta(root, cli_version="0.172.0"),
        namespaced_response(9, "write", "edit_file", write_args),
        mcp_item(root, call="write", tool="edit_file", arguments=write_args),
        namespaced_output(11, "write"),
    ]

    def assert_ownership():
        history.write_text("".join(json.dumps(row) + "\n" for row in rows))
        batch = codex.read_codex_history(history)
        assert not batch.gaps
        writes = [op for op in batch.operations if op.call_id == "write"]
        assert len(writes) == 1
        assert writes[0].native_thread_id == "root-1"
        assert writes[0].raw_input is None
        result = invoke(root, env | {"CODEX_SESSION_ID": "root-1"}, "own.rs")
        assert result.returncode == 0, result.stdout + result.stderr
        assert verdicts(result) == {"own.rs": "MINE"}

    assert_ownership()
    read_args = {"command": "pwd", "effect": "read"}
    completion = mcp_item(root, call="resume-read", ordinal=15, tool="run_command", arguments=read_args)
    completion["payload"]["turn_id"] = "turn-2"
    rows.extend([
        {"type": "turn_context", "ordinal": 13, "payload": {"cwd": str(root)}},
        namespaced_response(14, "resume-read", "run_command", read_args, turn="turn-2"),
        completion,
        namespaced_output(16, "resume-read"),
    ])
    assert_ownership()


@pytest.mark.parametrize("case,reason", [
    ("missing-completion", "missing native Codex MCP completion"),
    ("missing-result", "missing native Codex MCP result"),
    ("different-arguments", "conflicting namespaced Codex MCP call"),
    ("different-argument-kind", "conflicting namespaced Codex MCP call"),
    ("malformed-arguments", "malformed Codex function arguments"),
    ("different-tool", "conflicting namespaced Codex MCP call"),
    ("different-cwd", "conflicting namespaced Codex MCP call"),
    ("different-turn", "conflicting namespaced Codex MCP call"),
    ("different-id", "missing native Codex MCP completion"),
    ("conflicting-output", "conflicting Codex result replay"),
    ("conflicting-native-arguments", "conflicting native Codex MCP replay"),
    ("foreign-namespace", "unsupported Codex tool namespace"),
    ("unknown-tool", "unsupported Codex MCP tool"),
])
def test_direct_namespaced_mcp_keeps_gaps_for_unsupported_or_unmatched_evidence(tmp_path, case, reason):
    args = {"path": "own.rs", "content": "fn own() {}"}
    response = namespaced_response(9, "exec-write-1", "create_file", args)
    completion = mcp_item(tmp_path)
    output = namespaced_output(11, "exec-write-1")
    rows = [meta(tmp_path), response, completion, output]
    if case == "missing-completion":
        rows.remove(completion)
    elif case == "missing-result":
        completion["payload"]["item"]["result"] = None
    elif case == "different-arguments":
        completion["payload"]["item"]["arguments"]["path"] = "peer.rs"
    elif case == "different-argument-kind":
        response["payload"]["arguments"] = json.dumps({**args, "overwrite": True})
        completion["payload"]["item"]["arguments"]["overwrite"] = 1
    elif case == "malformed-arguments":
        response["payload"]["arguments"] = "{"
    elif case == "different-tool":
        completion["payload"]["item"]["tool"] = "edit_file"
    elif case == "different-cwd":
        rows.insert(2, {"type": "turn_context", "ordinal": 9, "payload": {"cwd": str(tmp_path / "elsewhere")}})
    elif case == "different-turn":
        completion["payload"]["turn_id"] = "turn-elsewhere"
    elif case == "different-id":
        completion["payload"]["item"]["id"] = "other"
    elif case == "conflicting-output":
        rows.append(namespaced_output(12, "exec-write-1", '{"status":"different"}'))
    elif case == "conflicting-native-arguments":
        response["payload"]["arguments"] = json.dumps({**args, "overwrite": 1})
        completion["payload"]["item"]["arguments"]["overwrite"] = True
        rows.append(mcp_item(tmp_path, ordinal=12, arguments={**args, "overwrite": 1}))
    elif case == "foreign-namespace":
        response["payload"]["namespace"] = "mcp__other"
    elif case == "unknown-tool":
        response["payload"]["name"] = "future_writer"

    batch = read(tmp_path, rows)
    assert any(reason in gap.reason for gap in batch.gaps)
    assert len(batch.operations) == (0 if case == "missing-completion" else 1)



def native_writes(root, env, owner, names, *, opaque=False):
    path = Path(json.loads(env["FILE_PROVENANCE_CODEX_ROOTS_JSON"])[0]) / (owner + ".jsonl")
    path.parent.mkdir(parents=True, exist_ok=True)
    rows = [meta(root, id=owner, session_id=owner)]
    for index, name in enumerate(names, 1):
        rows.append(mcp_item(root, call=f"exec-{owner}-{index}", ordinal=index, thread=owner,
                             arguments={"path":name, "content":(root / name).read_text()}))
    if opaque:
        rows.append({"type":"response_item", "ordinal":len(rows), "timestamp":"2026-10-11T15:42:32Z",
                     "payload":{"type":"custom_tool_call", "name":"exec", "call_id":"wrapper",
                                "namespace":"functions", "input":"unrecoverable orchestration"}})
    path.write_text("".join(json.dumps(row) + "\n" for row in rows))
    return path


def test_native_mcp_provenance_cli_distinguishes_own_and_peer(checkout):
    root, env = checkout
    native_writes(root, env, "root-1", ["own.rs"])
    native_writes(root, env, "peer-root", ["peer.rs"])
    result = invoke(root, env | {"CODEX_SESSION_ID":"root-1"}, "own.rs", "peer.rs")
    assert verdicts(result) == {"own.rs":"MINE", "peer.rs":"PEER"}
    assert "codex:peer-root" in result.stdout


def test_native_mcp_provenance_cli_retains_known_owner_with_wrapper_gap(checkout):
    root, env = checkout
    native_writes(root, env, "root-1", ["own.rs"], opaque=True)
    result = invoke(root, env | {"CODEX_SESSION_ID":"root-1"}, "own.rs")
    assert verdicts(result) == {"own.rs":"UNKNOWN"}
    assert "codex:root-1" in result.stdout
    assert "coverage" in result.stdout.lower()


def test_native_mcp_formatter_formats_own_and_preserves_peer_bytes(project):
    root, env = project
    native_writes(root, env, "root-1", ["src/own.rs"])
    native_writes(root, env, "peer-root", ["src/peer.rs"])
    peer_before = (root / "src/peer.rs").read_bytes()
    result = run_fmt(root, env | {"CODEX_SESSION_ID":"root-1"})
    assert result.returncode == 1, result.stderr
    assert (root / "src/own.rs").read_text() == 'pub fn own() {\n    let x = 1;\n    println!("{x}");\n}\n'
    assert (root / "src/peer.rs").read_bytes() == peer_before
    assert "PEER" in result.stderr


def test_native_mcp_formatter_keeps_known_own_bytes_when_wrapper_coverage_is_unknown(project):
    root, env = project
    native_writes(root, env, "root-1", ["src/own.rs", "src/peer.rs"], opaque=True)
    before = snapshot(root)
    result = run_fmt(root, env | {"CODEX_SESSION_ID":"root-1"})
    assert result.returncode == 1, result.stderr
    assert "UNKNOWN" in result.stderr
    assert snapshot(root) == before

def test_native_source_id_separates_equal_call_ids_across_root_and_child(tmp_path):
    root_batch = read(tmp_path, [meta(tmp_path), mcp_item(tmp_path, call="same-call")])
    child_batch = read(tmp_path, [
        meta(tmp_path, id="child-1",
             source={"subagent":{"thread_spawn":{"parent_thread_id":"root-1"}}},
             parent_thread_id="root-1", forked_from_id="root-1", subagent_history_start_ordinal=10),
        mcp_item(tmp_path, call="same-call", thread="child-1"),
    ])
    assert not root_batch.gaps and not child_batch.gaps
    assert [op.source_id for op in root_batch.operations + child_batch.operations] == [
        "codex:root-1/root-1/same-call", "codex:root-1/child-1/same-call"]
    assert root_batch.operations[0].principal == child_batch.operations[0].principal == "codex:root-1"


@pytest.mark.parametrize("patch", [
    {"result":{"content":[], "isError":True}},
    {"status":"failed"},
    {"error":{"message":"native failure"}},
    {"result":None, "error":{"message":"native failure"}},
    {"result":None, "status":"failed"},
])
def test_native_failure_fields_independently_retain_partial_writer(tmp_path, patch):
    batch = read(tmp_path, [meta(tmp_path), mcp_item(tmp_path, **patch)])
    assert not batch.gaps
    assert len(batch.operations) == 1
    assert batch.operations[0].outcome == "partial-error"
    assert batch.operations[0].atomic is True
    assert batch.operations[0].principal == "codex:root-1"


@pytest.mark.parametrize("kind", ["token_usage_record", "inter_agent_communication_metadata"])
def test_observed_native_metadata_envelopes_do_not_add_coverage_gaps(tmp_path, kind):
    batch = read(tmp_path, [meta(tmp_path),
        {"type":kind, "ordinal":1, "payload":{}}, mcp_item(tmp_path)])
    assert not batch.gaps
    assert [op.call_id for op in batch.operations] == ["exec-write-1"]


def test_native_object_arguments_preserve_raw_decimal_precision(tmp_path):
    path = tmp_path / "native.jsonl"
    item = json.dumps(mcp_item(tmp_path, arguments={"path":"own.rs", "ratio":"DECIMAL_LITERAL"}))
    item = item.replace('"DECIMAL_LITERAL"', "0.123456789012345678901234567890123456789")
    path.write_text(json.dumps(meta(tmp_path)) + "\n" + item + "\n")
    batch = codex.read_codex_history(path)
    assert not batch.gaps
    assert str(batch.operations[0].input["ratio"]) == "0.123456789012345678901234567890123456789"


def test_native_turn_context_changes_relative_write_cwd(tmp_path):
    later = tmp_path / "later"
    batch = read(tmp_path, [meta(tmp_path),
        {"type":"turn_context", "ordinal":1, "payload":{"cwd":str(later)}}, mcp_item(tmp_path)])
    assert not batch.gaps
    op = batch.operations[0]
    assert op.cwd == later
    assert op.input["path"] == "own.rs"
    assert (op.principal, op.agent_id) == ("codex:root-1", None)


def test_native_turn_context_relative_writer_is_attributed_in_current_checkout(checkout):
    root, env = checkout
    path = native_writes(root, env, "root-1", ["own.rs"])
    rows = [json.loads(line) for line in path.read_text().splitlines()]
    rows[0]["payload"]["cwd"] = str(root.parent / "startup-elsewhere")
    rows.insert(1, {"type":"turn_context", "ordinal":0, "payload":{"cwd":str(root)}})
    path.write_text("".join(json.dumps(row) + "\n" for row in rows))
    result = invoke(root, env | {"CODEX_SESSION_ID":"root-1"}, "own.rs")
    assert result.returncode == 0, result.stderr
    assert verdicts(result) == {"own.rs":"MINE"}


def shell_completion(root, *, call="shell-write", command="printf text > own.rs", **patch):
    item = {
        "type": "CommandExecution",
        "id": call,
        "command": ["/usr/bin/bash", "-lc", command],
        "cwd": root.as_uri(),
        "source": "unified_exec_startup",
        "status": "completed",
        "exit_code": 0,
        **patch,
    }
    return {
        "type": "event_msg",
        "ordinal": 10,
        "timestamp": "2026-10-11T15:42:32.363Z",
        "payload": {
            "type": "item_completed",
            "thread_id": "root-1",
            "turn_id": "turn-1",
            "item": item,
        },
    }


def direct_shell_response(root, *, command="printf text > own.rs"):
    return {
        "type": "response_item",
        "ordinal": 9,
        "payload": {
            "type": "function_call",
            "call_id": "shell-write",
            "name": "exec_command",
            "arguments": json.dumps({"cmd": command, "workdir": str(root)}),
            "internal_chat_message_metadata_passthrough": {"turn_id": "turn-1"},
        },
    }


def test_direct_native_shell_reconciles_original_call_and_decodes_cwd(tmp_path):
    workdir = tmp_path / "nested folder"
    batch = read(tmp_path, [
        meta(tmp_path), direct_shell_response(workdir), shell_completion(workdir),
    ])
    assert not batch.gaps
    assert len(batch.operations) == 1
    op = batch.operations[0]
    assert (op.call_id, op.principal, op.native_turn_id, op.cwd) == (
        "shell-write", "codex:root-1", "turn-1", workdir)
    assert (op.name, op.input["command"], op.outcome, op.atomic) == (
        "Bash", "printf text > own.rs", "possible-write", False)


def test_native_shell_inside_code_mode_recovers_writer_but_keeps_unknown(checkout):
    root, env = checkout
    history = Path(json.loads(env["FILE_PROVENANCE_CODEX_ROOTS_JSON"])[0]) / "root-1.jsonl"
    history.parent.mkdir(parents=True, exist_ok=True)
    wrapper = {"type": "response_item", "ordinal": 9, "payload": {
        "type": "custom_tool_call", "call_id": "wrapper", "name": "exec",
        "input": "await tools.exec_command(...);",
    }}
    rows = [meta(root), wrapper, shell_completion(root)]
    history.write_text("".join(json.dumps(row) + "\n" for row in rows))
    batch = codex.read_codex_history(history)
    assert [op.call_id for op in batch.operations] == ["shell-write"]
    assert any("opaque Codex custom-tool wrapper" in gap.reason for gap in batch.gaps)
    result = invoke(root, env | {"CODEX_SESSION_ID": "root-1"}, "own.rs")
    assert verdicts(result) == {"own.rs": "UNKNOWN"}
    assert "written by THIS session (codex:root-1)" in result.stdout


def test_native_shell_failure_retains_possible_writes(tmp_path):
    batch = read(tmp_path, [
        meta(tmp_path), direct_shell_response(tmp_path),
        shell_completion(tmp_path, status="failed", exit_code=7),
    ])
    assert not batch.gaps
    assert [(op.name, op.outcome, op.atomic) for op in batch.operations] == [
        ("Bash", "partial-error", False),
    ]


def test_native_shell_without_direct_call_cannot_establish_coverage(tmp_path):
    batch = read(tmp_path, [meta(tmp_path), shell_completion(tmp_path)])
    assert [op.call_id for op in batch.operations] == ["shell-write"]
    assert any("unpaired native Codex shell completion" in gap.reason for gap in batch.gaps)


@pytest.mark.parametrize("case", ["command", "cwd", "turn", "duplicate"])
def test_conflicting_native_shell_keeps_gap_and_uses_actual_command(tmp_path, case):
    response = direct_shell_response(tmp_path)
    native = shell_completion(tmp_path)
    rows = [meta(tmp_path), response, native]
    if case == "command":
        response = direct_shell_response(tmp_path, command="printf text > other.rs")
        rows[1] = response
    elif case == "cwd":
        rows[1] = direct_shell_response(tmp_path / "elsewhere")
    elif case == "turn":
        response["payload"]["internal_chat_message_metadata_passthrough"]["turn_id"] = "turn-2"
    elif case == "duplicate":
        other = shell_completion(tmp_path, exit_code=1, status="failed")
        other["ordinal"] = 11
        rows.append(other)
    batch = read(tmp_path, rows)
    assert len(batch.operations) == 1
    assert batch.operations[0].input["command"] == "printf text > own.rs"
    assert any("conflicting native Codex shell" in gap.reason for gap in batch.gaps)


@pytest.mark.parametrize("patch", [
    {"cwd": "file://foreign/tmp/repo"},
    {"cwd": "file:///tmp/cwd%XX"},
    {"cwd": "file:///tmp/cwd%00"},
    {"cwd": "file:///tmp/cwd?query=1"},
    {"command": ["/tmp/bash", "-lc", "touch own.rs"]},
    {"command": ["/usr/bin/bash", "-i", "-c", "touch own.rs"]},
    {"command": ["/usr/bin/bash", "-lc", 1]},
    {"source": "unified_exec_interaction"},
    {"status": "in_progress"},
    {"exit_code": None},
    {"exit_code": True},
    {"id": None},
])
def test_unsupported_native_shell_cannot_claim_authorship(tmp_path, patch):
    batch = read(tmp_path, [meta(tmp_path), shell_completion(tmp_path, **patch)])
    assert not batch.operations
    assert any("unsupported native Codex completed item" in gap.reason for gap in batch.gaps)



def unsupported_native_item(root, kind):
    if kind == "McpToolCall":
        return mcp_item(root, call="unsupported", ordinal=20, status="in_progress")
    return {"type":"event_msg", "ordinal":20,
            "payload":{"type":"item_completed", "thread_id":"root-1",
                       "item":{"type":kind, "id":"unsupported"}}}


@pytest.mark.parametrize("kind", ["FileChange", "CommandExecution", "DynamicToolCall", "FutureWrite"])
def test_unsupported_native_completed_effect_keeps_known_write_and_gap(tmp_path, kind):
    batch = read(tmp_path, [meta(tmp_path), mcp_item(tmp_path), unsupported_native_item(tmp_path, kind)])
    assert [op.call_id for op in batch.operations] == ["exec-write-1"]
    assert any("unsupported native Codex completed item" in gap.reason for gap in batch.gaps)


@pytest.mark.parametrize("status", ["in_progress", "cancelled", "future-status"])
def test_unsupported_native_mcp_status_cannot_claim_authorship(tmp_path, status):
    batch = read(tmp_path, [meta(tmp_path), mcp_item(tmp_path, status=status)])
    assert not batch.operations
    assert any("arguments or status" in gap.reason for gap in batch.gaps)


@pytest.mark.parametrize("kind", ["FileChange", "McpToolCall"])
def test_unsupported_native_effect_downgrades_known_own_cli_to_unknown(checkout, kind):
    root, env = checkout
    path = native_writes(root, env, "root-1", ["own.rs"])
    with path.open("a") as stream:
        stream.write(json.dumps(unsupported_native_item(root, kind)) + "\n")
    result = invoke(root, env | {"CODEX_SESSION_ID":"root-1"}, "own.rs")
    assert result.returncode == 1, result.stderr
    assert verdicts(result) == {"own.rs":"UNKNOWN"}
    assert "codex:root-1" in result.stdout


@pytest.mark.parametrize("kind", ["FileChange", "McpToolCall"])
def test_unsupported_native_effect_prevents_formatter_changes(project, kind):
    root, env = project
    path = native_writes(root, env, "root-1", ["src/own.rs", "src/peer.rs"])
    with path.open("a") as stream:
        stream.write(json.dumps(unsupported_native_item(root, kind)) + "\n")
    before = snapshot(root)
    result = run_fmt(root, env | {"CODEX_SESSION_ID":"root-1"})
    assert result.returncode == 1, result.stderr
    assert "UNKNOWN" in result.stderr
    assert snapshot(root) == before
