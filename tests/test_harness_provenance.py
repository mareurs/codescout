"""CLI ownership tests use real dirty files, isolated histories and native namespaces."""
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import time

import pytest

from test_harness_history import claude_call, claude_result, codex_meta, codex_call, codex_result, codex_item, history

BUNDLED = Path(__file__).resolve().parents[1] / "bundled"


@pytest.fixture
def checkout(tmp_path):
    root = tmp_path / "checkout"
    root.mkdir()
    env = dict(os.environ)
    for key in ("CLAUDE_CODE_SESSION_ID", "CODEX_SESSION_ID", "CODEX_THREAD_ID", "CLAUDE_CONFIG_DIR",
                "CODESCOUT_CONTEXT_FILE", "REPO_ROOT"):
        env.pop(key, None)
    home = tmp_path / "home"
    home.mkdir()
    env.update(HOME=str(home), FILE_PROVENANCE_ROOTS=str(tmp_path / "claude"),
               FILE_PROVENANCE_CODEX_ROOTS_JSON=json.dumps([str(tmp_path / "codex")]),
               FILE_PROVENANCE_REGISTRY_ROOTS=str(tmp_path / "registry"))
    subprocess.run(["git", "init", "-q", str(root)], check=True)
    names = ["own.rs", "peer.rs", "shared.rs", "unknown.rs", "partial.rs", "unpaired.rs"]
    for name in names:
        (root / name).write_text("fn base() {}\n")
    subprocess.run(["git", "-C", str(root), "add", "."], check=True)
    subprocess.run(["git", "-C", str(root), "-c", "user.name=Fixture", "-c", "user.email=x@example.invalid",
                    "commit", "-q", "-m", "base"],
                   env=env | {"GIT_AUTHOR_DATE": "2026-10-01T12:00:00+00:00", "GIT_COMMITTER_DATE": "2026-10-01T12:00:00+00:00"},
                   check=True)
    for name in names:
        (root / name).write_text("fn modified(){}\n")
    return root, env


def add_writes(root, env, harness, sid, paths, **patch):
    if harness == "claude-code":
        rows = [claude_call(inp={"file_path": str(root / p)}, call=f"call-{i}", sid=sid, cwd=root, **patch)
                for i, p in enumerate(paths)]
        rows += [claude_result(call=f"call-{i}") for i, _ in enumerate(paths)]
        path = Path(env["FILE_PROVENANCE_ROOTS"]) / (sid + ".jsonl")
    else:
        rows = [codex_meta(root, sid=sid, thread=sid)]
        rows += [codex_call(inp={"path": str(root / p)}, call=f"call-{i}", ordinal=10+i) for i, p in enumerate(paths)]
        rows += [codex_result(call=f"call-{i}", ordinal=20+i) for i, _ in enumerate(paths)]
        path = Path(json.loads(env["FILE_PROVENANCE_CODEX_ROOTS_JSON"])[0]) / (sid + ".jsonl")
    return history(path, rows)


def invoke(root, env, *args):
    return subprocess.run([sys.executable, str(BUNDLED / "file-provenance.py"), *args],
                          cwd=root, env=env, text=True, capture_output=True)


def verdicts(result):
    assert result.returncode in (0, 1), result.stderr
    return {line.split(maxsplit=1)[1]: line.split()[0] for line in result.stdout.splitlines()
            if line.split() and line.split()[0] in ("MINE", "PEER", "SHARED", "UNKNOWN", "CLEAN")}


def test_native_claude_fork_only_prefix_cannot_claim_own_dirty_file(checkout):
    root, env = checkout
    env["CLAUDE_CODE_SESSION_ID"] = "fork-root"
    history(Path(env["FILE_PROVENANCE_ROOTS"]) / "fork-root.jsonl", [
        {"type": "queue-operation", "operation": "enqueue", "sessionId": "fork-root",
         "timestamp": "2026-10-11T07:45:37.860Z"},
        claude_call(inp={"file_path": str(root / "own.rs")}, call="copied-native-call",
                    sid="fork-root", cwd=root, timestamp="2026-10-11T07:36:15.141Z"),
        claude_result(call="copied-native-call"),
    ])
    result = invoke(root, env, "own.rs")
    assert verdicts(result) == {"own.rs": "UNKNOWN"}
    assert "written by THIS session" not in result.stdout


@pytest.mark.parametrize("pin_kind", ["absent", "current"])
def test_inherited_gap_does_not_trust_startup_cwd(checkout, tmp_path, pin_kind):
    root, env = checkout
    env["CLAUDE_CODE_SESSION_ID"] = "root-1"
    add_writes(root, env, "claude-code", "root-1", ["own.rs"])
    other = tmp_path / "other-checkout"
    other.mkdir()
    inp = {"path": str(root / "own.rs"), "content": "fn modified(){}"}
    if pin_kind == "current":
        inp["workspace"] = str(root)
    history(Path(env["FILE_PROVENANCE_ROOTS"]) / "fork-root.jsonl", [
        {"type": "queue-operation", "operation": "enqueue", "sessionId": "fork-root",
         "timestamp": "2026-10-11T07:45:37Z"},
        claude_call("mcp__codescout__create_file", inp=inp, call="copied-native-call",
                    sid="fork-root", cwd=other, timestamp="2026-10-11T07:36:15Z"),
    ])
    result = invoke(root, env, "own.rs")
    assert verdicts(result) == {"own.rs": "UNKNOWN"}, result.stdout


def test_malformed_enqueue_after_valid_boundary_cannot_clear_write(checkout):
    root, env = checkout
    env["CLAUDE_CODE_SESSION_ID"] = "root-1"
    history(Path(env["FILE_PROVENANCE_ROOTS"]) / "root-1.jsonl", [
        {"type": "queue-operation", "operation": "enqueue", "sessionId": "root-1",
         "timestamp": "2026-10-11T07:45:37Z"},
        {"type": "queue-operation", "operation": "enqueue", "sessionId": "root-1",
         "timestamp": "invalid"},
        claude_call(inp={"file_path": str(root / "own.rs")}, call="copied-native-call",
                    cwd=root, timestamp="2026-10-11T07:50:00Z"),
        claude_result(call="copied-native-call"),
    ])
    result = invoke(root, env, "own.rs")
    assert verdicts(result) == {"own.rs": "UNKNOWN"}, result.stdout



@pytest.mark.parametrize("harness,identity", [("claude-code", "CLAUDE_CODE_SESSION_ID"), ("codex", "CODEX_SESSION_ID")])
def test_mixed_native_ownership_and_same_id_cross_host(checkout, harness, identity):
    root, env = checkout
    other = "codex" if harness == "claude-code" else "claude-code"
    add_writes(root, env, harness, "same:root", ["own.rs", "shared.rs"])
    add_writes(root, env, other, "same:root", ["peer.rs", "shared.rs"])
    result = invoke(root, env | {identity: "same:root"}, "own.rs", "peer.rs", "shared.rs", "unknown.rs")
    assert verdicts(result) == {"own.rs": "MINE", "peer.rs": "PEER", "shared.rs": "SHARED", "unknown.rs": "UNKNOWN"}
    assert harness + ":same:roo" in result.stdout
    assert other + ":same:root" in result.stdout
    if other == "codex":
        assert "contact unknown" in result.stdout
        assert "not live" not in result.stdout


def _block(result, name):
    """The lines `file-provenance.py` printed for one path: from its verdict line to the next."""
    tokens = ("MINE", "PEER", "SHARED", "UNKNOWN", "CLEAN")
    taking, lines = False, []
    for line in result.stdout.splitlines():
        parts = line.split(maxsplit=1)
        if parts and parts[0] in tokens and len(parts) == 2:
            taking = parts[1] == name
        if taking:
            lines.append(line)
    return "\n".join(lines)


def test_writes_by_several_agents_of_one_session_say_the_attribution_is_session_grain(checkout):
    """docs/issues/2026-09-19-file-provenance-answers-at-session-grain-so-sibling-subagents-are-one-writer.md

    Every subagent a session spawns runs under its parent's session id, so a path written by sibling
    subagents is "written by THIS session" for all of them: true, and coarser than the question. The
    verdict token must not change (`fmt-mine.sh` partitions on it, and a parent that dispatched the
    subagents rightly owns their output), but the answer must stop reading as though it were precise
    whenever a subagent lies behind it, alone or beside others: a sibling who asks about a path ANOTHER
    subagent wrote gets the same answer. A path only the root wrote says nothing.
    """
    root, env = checkout
    env["CLAUDE_CODE_SESSION_ID"] = "root-1"
    base = Path(env["FILE_PROVENANCE_ROOTS"])
    add_writes(root, env, "claude-code", "root-1", ["own.rs", "shared.rs"])
    for agent, name in (("aaa111", "peer.rs"), ("bbb222", "peer.rs"), ("ccc333", "shared.rs"),
                        ("ddd444", "unknown.rs")):
        history(base / "root-1" / "subagents" / f"agent-{agent}.jsonl", [
            claude_call(inp={"file_path": str(root / name)}, call=f"call-{agent}", sid="root-1", cwd=root),
            claude_result(call=f"call-{agent}")])

    result = invoke(root, env, "own.rs", "peer.rs", "shared.rs", "unknown.rs")

    assert verdicts(result) == {"own.rs": "MINE", "peer.rs": "MINE", "shared.rs": "MINE",
                                "unknown.rs": "MINE"}, result.stdout
    own, siblings, mixed, single = (_block(result, n)
                                    for n in ("own.rs", "peer.rs", "shared.rs", "unknown.rs"))
    assert "session-grain" not in own, f"a path only the root wrote needs no caveat:\n{own}"
    assert "session-grain" in siblings, f"two sibling subagents wrote this path:\n{siblings}"
    assert "aaa111" in siblings and "bbb222" in siblings, siblings
    assert "session-grain" in mixed, f"the root and a subagent both wrote this path:\n{mixed}"
    assert "root" in mixed and "ccc333" in mixed, mixed
    assert "session-grain" in single and "ddd444" in single, (
        f"one subagent alone reads as this session's to a sibling too:\n{single}")


def test_known_own_plus_gap_unknown_and_shared_plus_gap_retained(checkout):
    root, env = checkout
    add_writes(root, env, "claude-code", "me", ["own.rs", "shared.rs"])
    add_writes(root, env, "codex", "peer", ["shared.rs"])
    path = Path(json.loads(env["FILE_PROVENANCE_CODEX_ROOTS_JSON"])[0]) / "opaque.jsonl"
    history(path, [codex_meta(root, sid="opaque", thread="opaque"),
                  codex_item({"type": "custom_tool_call", "name": "exec", "call_id": "wrapper",
                              "input": 'await tools.apply_patch("peer.rs")'})])
    result = invoke(root, env | {"CLAUDE_CODE_SESSION_ID": "me"}, "own.rs", "shared.rs")
    assert verdicts(result) == {"own.rs": "UNKNOWN", "shared.rs": "SHARED"}
    assert "coverage" in result.stdout.lower()
    assert "claude-code:me" in result.stdout
    assert "codex:peer" in result.stdout


def test_foreign_workspace_gap_does_not_taint_known_own(checkout, tmp_path):
    root, env = checkout
    add_writes(root, env, "claude-code", "me", ["own.rs"])
    foreign = tmp_path / "foreign"
    foreign.mkdir()
    subprocess.run(["git", "init", "-q", str(foreign)], check=True)
    path = Path(json.loads(env["FILE_PROVENANCE_CODEX_ROOTS_JSON"])[0]) / "foreign.jsonl"
    history(path, [codex_meta(foreign), codex_item({"type": "custom_tool_call", "name": "exec", "call_id": "opaque", "input": "unknown"})])
    assert verdicts(invoke(root, env | {"CLAUDE_CODE_SESSION_ID": "me"}, "own.rs")) == {"own.rs": "MINE"}


def test_atomic_refusal_cannot_add_peer_but_shell_failure_and_unpaired_can(checkout):
    root, env = checkout
    add_writes(root, env, "claude-code", "me", ["own.rs"])
    path = Path(json.loads(env["FILE_PROVENANCE_CODEX_ROOTS_JSON"])[0]) / "peer.jsonl"
    history(path, [codex_meta(root, sid="peer", thread="peer"),
        codex_call(inp={"path": str(root / "own.rs")}, call="refused", ordinal=10),
        codex_result(call="refused", output='{"ok":false}', ordinal=11),
        codex_call("exec_command", {"cmd": "printf x > partial.rs; false"}, call="partial", ordinal=12),
        codex_result(call="partial", output='{"exit_code":1}', ordinal=13),
        codex_call("exec_command", {"cmd": "printf x > unpaired.rs"}, call="unpaired", ordinal=14),
    ])
    result = invoke(root, env | {"CLAUDE_CODE_SESSION_ID": "me"}, "own.rs", "partial.rs", "unpaired.rs")
    assert verdicts(result) == {"own.rs": "MINE", "partial.rs": "PEER", "unpaired.rs": "PEER"}


def test_clean_peer_history_preserves_git_clearance(checkout):
    root, env = checkout
    add_writes(root, env, "codex", "peer", ["peer.rs"])
    subprocess.run(["git", "-C", str(root), "restore", "--", "peer.rs"], check=True)
    result = invoke(root, env | {"CLAUDE_CODE_SESSION_ID": "me"}, "peer.rs")
    assert verdicts(result) == {"peer.rs": "CLEAN"}


def test_explicit_context_and_native_conflict_are_actionable(checkout, tmp_path):
    root, env = checkout
    add_writes(root, env, "codex", "manual-root", ["own.rs"])
    value = dict(schema_version=1, harness="codex", session_id="manual-root", agent_id=None,
                 workspace=str(root), source="explicit", harness_version=None)
    path = tmp_path / "context with spaces.json"
    path.write_text(json.dumps(value))
    assert verdicts(invoke(root, env, "--context", str(path), "own.rs")) == {"own.rs": "MINE"}
    result = invoke(root, env | {"CLAUDE_CODE_SESSION_ID": "other"}, "--context", str(path), "own.rs")
    assert result.returncode == 2
    assert "conflicting" in result.stderr
    missing = invoke(root, env, "own.rs")
    assert missing.returncode == 2
    assert "--context" in missing.stderr or "--check" in missing.stderr


def _script(name, file):
    spec = importlib.util.spec_from_file_location(name, BUNDLED / file)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_the_scan_skips_a_history_file_last_written_before_the_floor(checkout, monkeypatch):
    """Bug 20927ccfe293c34e: the red-attribution scan read every Codex file on the machine (1.04 GB,
    14.5 of 17.3 s) although `attribute-red.py` drops every record older than the path's last commit."""
    root, env = checkout
    old = add_writes(root, env, "claude-code", "old", ["own.rs"])
    add_writes(root, env, "codex", "new", ["own.rs"])
    os.utime(old, (1_000_000_000, 1_000_000_000))
    fp = _script("fp_floor", "file-provenance.py")

    def who(scan):
        return sorted(w for w, _ in scan.owners.get("own.rs", []))

    assert who(fp.scan_provenance(root, env)) == ["claude-code:old", "codex:new"]
    assert who(fp.scan_provenance(root, env, modified_since=None)) == ["claude-code:old", "codex:new"]
    assert who(fp.scan_provenance(root, env, modified_since=time.time() - 3600)) == ["codex:new"]
    assert who(fp.scan_provenance(root, env, modified_since=time.time() + 3600)) == []
    # The two compatibility entry points pass the floor through.
    monkeypatch.setattr(fp.os, "environ", env)
    assert [w for w, _ in fp.scan(root, time.time() - 3600)["own.rs"]] == ["codex:new"]
    assert len(fp.scan_with_evidence(root, time.time() - 3600)[0]["own.rs"]) == 1


def test_a_history_file_whose_mtime_cannot_be_read_is_kept(checkout, monkeypatch):
    """The cut may only drop a file it has measured: an unreadable mtime keeps the file."""
    root, env = checkout
    old = add_writes(root, env, "claude-code", "old", ["own.rs"])
    os.utime(old, (1_000_000_000, 1_000_000_000))
    fp = _script("fp_unreadable_mtime", "file-provenance.py")

    def refuse(path):
        raise OSError("fixture: no stat")

    monkeypatch.setattr(fp.os.path, "getmtime", refuse)
    scan = fp.scan_provenance(root, env, modified_since=time.time() - 3600)
    assert [w for w, _ in scan.owners["own.rs"]] == ["claude-code:old"]


def test_the_scan_floor_is_the_oldest_last_commit_minus_a_margin_and_none_when_unbounded():
    fp = _script("fp_for_floor", "file-provenance.py")
    ar = _script("attribute_red_floor", "attribute-red.py")
    day = ar.SCAN_MARGIN_SECONDS
    assert day == 86400
    assert ar.scan_floor(fp, {"a.rs": "2026-09-01T00:00:00+00:00"}) == 1788220800.0 - day
    assert ar.scan_floor(fp, {"a.rs": "2026-09-01T02:00:00+02:00"}) == 1788220800.0 - day
    assert ar.scan_floor(fp, {"a.rs": "2026-10-01T00:00:00Z", "b.rs": "2026-09-01T00:00:00Z"}) == 1788220800.0 - day
    # No commit for one path (a new file): its window is unbounded, so read everything.
    assert ar.scan_floor(fp, {"a.rs": "2026-09-01T00:00:00Z", "b.rs": None}) is None
    assert ar.scan_floor(fp, {}) is None
    # A time that does not parse is not guessed at.
    assert ar.scan_floor(fp, {"a.rs": "not a time"}) is None



def test_the_claude_reader_resolves_a_history_path_once_not_once_per_line(tmp_path, monkeypatch):
    """Bug 20927ccfe293c34e: `read_claude_history` called `path.resolve()` for every line, 1.9 million
    times and 13 million `lstat` calls over this checkout's real history, about a quarter of the scan."""
    root = tmp_path / "checkout"
    root.mkdir()
    path = tmp_path / "claude" / "me.jsonl"
    rows = [claude_call(inp={"file_path": str(root / "a.rs")}, call=f"call-{i}", sid="me", cwd=root)
            for i in range(40)]
    rows += [claude_result(call=f"call-{i}") for i in range(40)]
    history(path, rows)
    with path.open("a") as stream:
        stream.write("this line is not JSON\n")
    fp = _script("fp_resolve_once", "file-provenance.py")

    calls = []
    original = Path.resolve

    def counting(self, *args, **kwargs):
        calls.append(self)
        return original(self, *args, **kwargs)

    monkeypatch.setattr(Path, "resolve", counting)
    batch = fp.read_claude_history(path)
    assert len(batch.operations) == 40
    assert len([c for c in calls if c == path]) == 1, (
        f"{len(calls)} resolve calls for an 81-line file; the path must be resolved once")
    # The locator of a gap still names the resolved path and the line.
    assert any(g.source_id == f"{original(path)}:81" for g in batch.gaps), batch.gaps



def test_duplicate_discovery_copied_original_event_and_gaps(checkout):
    root, env = checkout
    source = add_writes(root, env, "codex", "me", ["own.rs"])
    history(source.parent / "copy.jsonl", [json.loads(line) for line in source.read_text().splitlines()])
    spec = importlib.util.spec_from_file_location("fp_scan", BUNDLED / "file-provenance.py")
    fp = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(fp)
    assert hasattr(fp, "scan_provenance"), "mixed-host scan is not implemented"
    scan = fp.scan_provenance(root, env)
    assert scan.owners["own.rs"] == [("codex:me", "2026-10-10T12:01:00Z")]
    assert not scan.gaps
    # `scan_with_evidence` reads `os.environ`: point it at the fixture's histories and HOME, or the
    # call decodes this machine's real history and writes the real history cache.
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(fp.os, "environ", env)
        assert len(fp.scan_with_evidence(root)) == 2


def test_unreadable_codex_source_cannot_hide_behind_claude_scan(checkout, monkeypatch):
    root, env = checkout
    add_writes(root, env, "claude-code", "me", ["own.rs"])
    source = add_writes(root, env, "codex", "peer", ["own.rs"])
    spec = importlib.util.spec_from_file_location("fp_unreadable", BUNDLED / "file-provenance.py")
    fp = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(fp)
    assert hasattr(fp, "scan_provenance"), "coverage-aware scan is not implemented"
    original = Path.open
    def deny(self, *args, **kwargs):
        if self == source:
            raise PermissionError("fixture unreadable")
        return original(self, *args, **kwargs)
    monkeypatch.setattr(Path, "open", deny)
    scan = fp.scan_provenance(root, env)
    assert scan.owners["own.rs"][0][0] == "claude-code:me"
    assert scan.gaps and any("unreadable" in gap.reason for gap in scan.gaps)

def test_hidden_codex_peer_downgrades_claude_own_dirty_file(checkout):
    root, env = checkout
    add_writes(root, env, "claude-code", "me", ["own.rs"])
    source = add_writes(root, env, "codex", "peer", ["own.rs"])
    rows = [json.loads(line) for line in source.read_text().splitlines()]
    rows[1]["timestamp"] = "2026-09-30T12:00:00Z"
    history(source, rows)
    result = invoke(root, env | {"CLAUDE_CODE_SESSION_ID": "me"}, "own.rs")
    assert verdicts(result) == {"own.rs": "SHARED"}
    assert "predate the window" in result.stdout


def test_absorbed_codex_peer_text_preserves_claude_own_clearance(checkout):
    root, env = checkout
    committed = "pub fn committed_unique_statement_for_absorption() -> &'static str {\n    \"this is a meaningful committed block whose precise bytes distinguish its author\"\n}\n"
    (root / "own.rs").write_text(committed)
    subprocess.run(["git", "-C", str(root), "add", "own.rs"], check=True)
    subprocess.run(["git", "-C", str(root), "-c", "user.name=Fixture", "-c", "user.email=x@example.invalid",
                    "commit", "-q", "-m", "meaningful base"],
                   env=env | {"GIT_AUTHOR_DATE": "2026-10-01T12:00:00+00:00", "GIT_COMMITTER_DATE": "2026-10-01T12:00:00+00:00"},
                   check=True)
    (root / "own.rs").write_text("fn modified(){}\n")
    add_writes(root, env, "claude-code", "me", ["own.rs"])
    source = Path(json.loads(env["FILE_PROVENANCE_CODEX_ROOTS_JSON"])[0]) / "peer.jsonl"
    call = codex_call(inp={"path": str(root / "own.rs"), "new_string": committed})
    call["timestamp"] = "2026-10-01T12:00:00Z"
    history(source, [codex_meta(root, sid="peer", thread="peer"), call, codex_result()])
    result = invoke(root, env | {"CLAUDE_CODE_SESSION_ID": "me"}, "own.rs")
    assert verdicts(result) == {"own.rs": "MINE"}
    assert "already in HEAD" in result.stdout


def test_child_activation_uncertainty_can_be_resolved_by_absolute_workspace_pin(checkout):
    root, env = checkout
    parent = history(Path(env["FILE_PROVENANCE_ROOTS"]) / "me.jsonl", [
        claude_call("mcp__codescout__create_file", {"path": "own.rs", "workspace": str(root)}, sid="me", cwd=root,
                    timestamp="2026-10-10T12:10:00Z"),
    ])
    history(parent.parent / "me/subagents/agent-child.jsonl", [
        claude_call("mcp__codescout__workspace", {"action": "activate", "path": "foreign-id"}, sid="me", cwd=root,
                    timestamp="2026-10-10T12:00:00Z"),
    ])
    assert verdicts(invoke(root, env | {"CLAUDE_CODE_SESSION_ID": "me"}, "own.rs")) == {"own.rs": "MINE"}
    rows = [json.loads(line) for line in parent.read_text().splitlines()]
    del rows[0]["message"]["content"][0]["input"]["workspace"]
    history(parent, rows)
    result = invoke(root, env | {"CLAUDE_CODE_SESSION_ID": "me"}, "own.rs")
    assert verdicts(result) == {"own.rs": "UNKNOWN"}
    assert "ambiguous" in result.stdout
def test_unverified_fork_peer_cannot_leave_sole_own_clearance(checkout):
    root, env = checkout
    add_writes(root, env, "claude-code", "me", ["own.rs"])
    meta = codex_meta(root, sid="fork", thread="fork", forked_from_id="parent",
                      forked_from_ordinal_exclusive=10)
    meta["payload"]["history_mode"] = "legacy"
    call = codex_call(inp={"path": str(root / "own.rs")}, call="new-write")
    meta.pop("ordinal")
    call.pop("ordinal")
    path = Path(json.loads(env["FILE_PROVENANCE_CODEX_ROOTS_JSON"])[0]) / "fork.jsonl"
    history(path, [meta, call])
    result = invoke(root, env | {"CLAUDE_CODE_SESSION_ID": "me"}, "own.rs")
    assert verdicts(result) == {"own.rs": "UNKNOWN"}, result.stdout


@pytest.mark.parametrize("name", ["mcp__filesystem__write_file", "mcp__codescout__future_write"])
def test_unsupported_mcp_writer_preserves_coverage_gap(checkout, name):
    root, env = checkout
    add_writes(root, env, "claude-code", "me", ["own.rs"])
    path = Path(json.loads(env["FILE_PROVENANCE_CODEX_ROOTS_JSON"])[0]) / "peer-mcp.jsonl"
    history(path, [codex_meta(root, sid="peer", thread="peer"),
                   codex_call(name, {"path": str(root / "own.rs"), "content": "peer bytes"})])
    result = invoke(root, env | {"CLAUDE_CODE_SESSION_ID": "me"}, "own.rs")
    assert verdicts(result) == {"own.rs": "UNKNOWN"}, result.stdout


@pytest.mark.parametrize("flag", ["--help", "-h"])
def test_a_help_flag_prints_the_usage_and_scans_nothing(checkout, flag):
    """docs/trackers/codescout-usage-frictions.md U-60: `--help` was read as a path, so the tool
    answered `UNKNOWN   --help` and then printed every coverage gap of the machine's history."""
    root, env = checkout
    result = invoke(root, env, flag)
    assert result.returncode == 0, result.stderr
    assert "file-provenance.py <path>" in result.stdout, result.stdout
    assert verdicts(result) == {}, result.stdout
    assert len(result.stdout.splitlines()) < 40, result.stdout


def test_a_coverage_gap_that_repeats_is_printed_once_with_its_count(checkout):
    """docs/trackers/codescout-usage-frictions.md U-60: one history gave 139,046 gap lines made of
    14 distinct reasons. A reader who must act on the verdict cannot find it under that flood."""
    root, env = checkout
    add_writes(root, env, "claude-code", "me", ["own.rs"])
    path = Path(json.loads(env["FILE_PROVENANCE_CODEX_ROOTS_JSON"])[0]) / "peer-mcp.jsonl"
    calls = [codex_call("mcp__codescout__future_write", {"path": str(root / "own.rs"), "content": f"bytes {n}"},
                        call=f"call-{n}", ordinal=10 + n) for n in range(30)]
    history(path, [codex_meta(root, sid="peer", thread="peer"), *calls])
    result = invoke(root, env | {"CLAUDE_CODE_SESSION_ID": "me"}, "own.rs")
    assert verdicts(result) == {"own.rs": "UNKNOWN"}, result.stdout
    gaps = [line.strip() for line in result.stdout.splitlines() if "coverage gap:" in line]
    assert len(gaps) == 1, gaps
    assert gaps[0].endswith("(30 occurrences)"), gaps


def test_a_coverage_gap_that_occurs_once_keeps_its_plain_line(checkout):
    root, env = checkout
    add_writes(root, env, "claude-code", "me", ["own.rs"])
    path = Path(json.loads(env["FILE_PROVENANCE_CODEX_ROOTS_JSON"])[0]) / "peer-mcp.jsonl"
    history(path, [codex_meta(root, sid="peer", thread="peer"),
                   codex_call("mcp__codescout__future_write", {"path": str(root / "own.rs"), "content": "peer bytes"})])
    result = invoke(root, env | {"CLAUDE_CODE_SESSION_ID": "me"}, "own.rs")
    gaps = [line.strip() for line in result.stdout.splitlines() if "coverage gap:" in line]
    assert len(gaps) == 1 and "occurrences" not in gaps[0], gaps

def test_stock_foreign_fact_restricts_known_own_without_content_authority(checkout):
    from test_operation_observations import record, store, target
    root, env = checkout
    env.update(CODEX_SESSION_ID="mine",CODEX_THREAD_ID="mine")
    add_writes(root,env,"codex","mine",["own.rs"])
    baseline=invoke(root,env,"--all","own.rs")
    assert verdicts(baseline)["own.rs"]=="MINE",baseline.stdout+baseline.stderr
    t=target(root);t["path"]=str(root/"own.rs")
    caller=dict(harness="codex",principal="codex:observed-peer",thread_id="other",agent_id=None)
    store(root,[record(root,caller=caller,targets=[t])])
    result=invoke(root,env,"--all","own.rs")
    assert verdicts(result)["own.rs"]=="SHARED",result.stdout+result.stderr
    assert "observed-peer" in result.stdout
    assert (root/"own.rs").read_text()=="fn modified(){}\n"

def test_deleting_a_producer_shard_cannot_restore_formatter_clearance(checkout):
    from test_operation_observations import record,store,target
    root,env=checkout;env.update(CODEX_SESSION_ID="mine",CODEX_THREAD_ID="mine")
    add_writes(root,env,"codex","mine",["own.rs"])
    t=target(root);t["path"]=str(root/"own.rs")
    foreign=record(root,caller=dict(harness="codex",principal="codex:foreign",thread_id="foreign",agent_id=None),targets=[t])
    _,shard,_=store(root,[foreign])
    before=invoke(root,env,"--all","own.rs")
    assert verdicts(before)["own.rs"]=="SHARED"
    shard.unlink()
    after=invoke(root,env,"--all","own.rs")
    assert verdicts(after)["own.rs"]=="UNKNOWN",after.stdout+after.stderr


@pytest.mark.parametrize("kind",["own","unknown","opaque","reset"])
def test_stock_capture_cannot_upgrade_formatter_refusal(checkout,kind):
    from test_operation_observations import record, store, target
    root,env=checkout
    env.update(CODEX_SESSION_ID="mine",CODEX_THREAD_ID="mine")
    # No rich history: the baseline has no authority, even when the observation names me.
    baseline=invoke(root,env,"own.rs")
    assert verdicts(baseline)["own.rs"]=="UNKNOWN"
    t=target(root);t["path"]=str(root/"own.rs")
    r=record(root,targets=[t],caller=dict(harness="codex",principal=None if kind=="unknown" else "codex:mine",thread_id="mine",agent_id=None))
    if kind=="opaque":r.update(tool="run_command",targets=[],outcome="returned-success")
    directory,_,_=store(root,[r])
    if kind=="reset":
        import shutil
        shutil.rmtree(directory.parent)
    result=invoke(root,env,"own.rs")
    assert verdicts(result)["own.rs"]=="UNKNOWN",result.stdout+result.stderr
    (root/"Cargo.toml").write_text('[package]\nname="stock-observation-fixture"\nversion="0.1.0"\nedition="2021"\n[lib]\npath="own.rs"\n')
    before=(root/"own.rs").read_bytes()
    fmt=subprocess.run(["bash",str(BUNDLED/"fmt-mine.sh")],cwd=root,env=env | {"FMT_MINE_PROVENANCE":str(BUNDLED/"file-provenance.py"),"RUSTUP_HOME":os.environ.get("RUSTUP_HOME",str(Path.home()/".rustup")),"CARGO_HOME":os.environ.get("CARGO_HOME",str(Path.home()/".cargo"))},capture_output=True,text=True)
    assert fmt.returncode!=0,fmt.stdout+fmt.stderr
    assert (root/"own.rs").read_bytes()==before
    assert "UNKNOWN" in fmt.stdout+fmt.stderr,fmt.stdout+fmt.stderr
