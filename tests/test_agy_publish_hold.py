"""agy (Antigravity CLI) identity through the real commit hooks, holds and push guard, on
disposable Git refs. agy puts ANTIGRAVITY_CONVERSATION_ID in every shell it starts; a
subagent's shell carries its own id there and the root in ANTIGRAVITY_SOURCE_METADATA."""
import json
import os
from pathlib import Path
import subprocess

import pytest

ROOT = Path(__file__).resolve().parents[1]
SID = "aaaaaaaa-1111-2222-3333-444444444444"
SUB = "cccccccc-9999-aaaa-bbbb-cccccccccccc"
OTHER = "bbbbbbbb-5555-6666-7777-888888888888"
ISOLATE = ("GIT_", "CLAUDE_", "CODEX_", "CODESCOUT_", "ANTIGRAVITY_")


def agy_env(sid, sub=None):
    conversation = sub or sid
    return {"ANTIGRAVITY_CONVERSATION_ID": conversation,
            "ANTIGRAVITY_SOURCE_METADATA": json.dumps(
                {"conversationId": conversation, "rootConversationId": sid})}


@pytest.fixture
def repo(tmp_path):
    checkout = tmp_path / "repo"
    checkout.mkdir()
    home = tmp_path / "home"
    home.mkdir()
    env = {k: v for k, v in os.environ.items() if not k.startswith(ISOLATE)}
    env.update(HOME=str(home), GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)

    def run(*args, harness="agy", sid=SID, sub=None, extra=None, input=None,
            check=True, cwd=None):
        current = dict(env)
        if harness == "agy" and sid:
            current.update(agy_env(sid, sub))
        elif harness and sid:
            key = "CODEX_SESSION_ID" if harness == "codex" else "CLAUDE_CODE_SESSION_ID"
            current[key] = sid
        current.update(extra or {})
        result = subprocess.run(args, cwd=cwd or checkout, env=current,
                                input=input, capture_output=True, text=True, timeout=30)
        if check:
            assert result.returncode == 0, result.stdout + result.stderr
        return result

    run("git", "init", "-q", "-b", "main")
    run("git", "config", "user.name", "Hold test")
    run("git", "config", "user.email", "hold@example.invalid")
    run("git", "-c", "core.hooksPath=/dev/null", "commit", "--allow-empty", "-qm", "base")
    (checkout / "scripts").symlink_to(ROOT / "scripts", target_is_directory=True)
    hooks = checkout / ".git/hooks"
    for name, script in (("pre-commit", "pre-commit-run.sh"),
                         ("prepare-commit-msg", "prepare-commit-msg-session-id.sh")):
        path = hooks / name
        path.write_text(f'#!/usr/bin/env bash\nexec scripts/{script} "$@"\n')
        path.chmod(0o755)
    run("git", "config", "core.hooksPath", str(hooks))
    return checkout, run


def hold(run, *args, **kwargs):
    return run("bash", str(ROOT / "scripts/hold-publish.sh"), *args, **kwargs)


def push(run, base, tip, ref="refs/heads/main", **kwargs):
    return run("bash", str(ROOT / "scripts/pre-push-foreign-session-guard.sh"),
               "origin", "example.invalid:unused",
               input=f"{tip} {tip} {ref} {base}\n", **kwargs)


def trailer(run):
    return run("git", "log", "-1",
               "--format=%(trailers:key=Session-Id,valueonly)").stdout.strip()


def test_agy_commit_is_stamped_with_the_root_principal(repo):
    _, run = repo
    run("git", "commit", "--allow-empty", "-qm", "top level")
    assert trailer(run) == f"agy:{SID}"
    run("git", "commit", "--allow-empty", "-qm", "subagent", sub=SUB)
    assert trailer(run) == f"agy:{SID}"


def test_agy_without_metadata_stamps_its_own_conversation(repo):
    _, run = repo
    run("git", "commit", "--allow-empty", "-qm", "no metadata", harness=None,
        extra={"ANTIGRAVITY_CONVERSATION_ID": SUB})
    assert trailer(run) == f"agy:{SUB}"


def test_agy_hold_set_list_release_in_its_own_namespace(repo):
    _, run = repo
    hold(run, "set", "pending review", sub=SUB)
    ref = f"refs/holds/_agy/{SID}"
    run("git", "show-ref", "--exists", ref)
    hold(run, "set", "same uuid, Codex", harness="codex")
    rows = {row.split("\t")[0]: row.split("\t") for row in hold(run, "list").stdout.splitlines()}
    assert rows[f"agy:{SID}"][1:2] == ["?"]
    assert rows[f"agy:{SID}"][3] == "pending review"
    assert f"codex:{SID}" in rows
    hold(run, "release")
    assert run("git", "show-ref", "--exists", ref, check=False).returncode == 2
    run("git", "show-ref", "--exists", f"refs/holds/_codex/{SID}")
    hold(run, "release", f"codex:{SID}", harness=None)
    assert hold(run, "list", harness=None).stdout == ""


def test_agy_hold_refuses_its_commit_and_ignores_other_harnesses(repo):
    _, run = repo
    hold(run, "set", "withheld")
    before = run("git", "rev-parse", "HEAD").stdout
    result = run("git", "commit", "--allow-empty", "-qm", "blocked", sub=SUB, check=False)
    assert result.returncode != 0
    assert "PUBLISH HOLD" in result.stderr
    assert f"agy:{SID}" in result.stderr
    assert run("git", "rev-parse", "HEAD").stdout == before
    run("git", "commit", "--allow-empty", "-qm", "codex same uuid", harness="codex")
    run("git", "commit", "--allow-empty", "-qm", "claude same uuid", harness="claude-code")

def test_a_subagent_with_unreadable_metadata_cannot_commit_past_the_root_hold(repo):
    _, run = repo
    hold(run, "set", "withheld")
    before = run("git", "rev-parse", "HEAD").stdout
    broken = {"ANTIGRAVITY_CONVERSATION_ID": SUB,
              "ANTIGRAVITY_SOURCE_METADATA": json.dumps({"conversationId": SUB, "root": SID})}
    result = run("git", "commit", "--allow-empty", "-qm", "sub", harness=None,
                 extra=broken, check=False)
    assert result.returncode != 0
    assert "rootConversationId" in result.stderr
    assert run("git", "rev-parse", "HEAD").stdout == before


def test_agy_held_push_is_refused_even_with_ack_all(repo):
    _, run = repo
    base = run("git", "rev-parse", "HEAD").stdout.strip()
    run("git", "commit", "--allow-empty", "-qm", "agy authored")
    tip = run("git", "rev-parse", "HEAD").stdout.strip()
    hold(run, "set", "withheld")
    result = push(run, base, tip, harness="claude-code", sid=OTHER,
                  extra={"CODESCOUT_PUSH_ACK": "all"}, check=False)
    assert result.returncode != 0
    assert "PUBLISH HOLD" in result.stderr
    assert f"agy:{SID}" in result.stderr


def test_agy_pusher_owns_its_commits_but_not_a_same_uuid_claude_one(repo):
    _, run = repo
    base = run("git", "rev-parse", "HEAD").stdout.strip()
    run("git", "commit", "--allow-empty", "-qm", "own agy", sub=SUB)
    own = run("git", "rev-parse", "HEAD").stdout.strip()
    push(run, base, own)
    run("git", "commit", "--allow-empty", "-qm", "Claude same UUID", harness="claude-code")
    tip = run("git", "rev-parse", "HEAD").stdout.strip()
    refused = push(run, own, tip, check=False)
    assert refused.returncode != 0
    assert "REFUSING THE PUSH" in refused.stderr
    assert "PUBLISH HOLD" not in refused.stderr


@pytest.mark.parametrize("operation", ["push", "release"])
def test_corrupt_agy_hold_refuses_push_and_release_without_deleting_it(repo, operation):
    checkout, run = repo
    base = run("git", "rev-parse", "HEAD").stdout.strip()
    run("git", "commit", "--allow-empty", "-qm", "agy authored")
    tip = run("git", "rev-parse", "HEAD").stdout.strip()
    hold(run, "set", "withheld")
    ref = checkout / f".git/refs/holds/_agy/{SID}"
    ref.write_text("broken\n")
    if operation == "push":
        result = push(run, base, tip, harness="claude-code", sid=OTHER,
                      extra={"CODESCOUT_PUSH_ACK": "all"}, check=False)
        assert result.returncode != 0
        assert "cannot check publish hold" in result.stderr.lower()
    else:
        result = hold(run, "release", check=False)
        assert result.returncode != 0
        assert "could not inspect" in result.stderr
    assert ref.read_text() == "broken\n"


def test_principal_helpers_strip_and_map_one_agy_qualifier(repo):
    _, run = repo
    lib = str(ROOT / "scripts/publish-identity.sh")

    def call(*args):
        return run("bash", "-c", f'. "{lib}"; "$@"', "helper", *args, harness=None, check=False)

    assert call("publish_principal_equal", f"agy:{SID}", SID).returncode == 0
    assert call("publish_principal_equal", SID, f"agy:{SID}").returncode == 0
    assert call("publish_principal_equal", f"agy:{SID}", f"agy:{OTHER}").returncode != 0
    assert call("publish_principal_equal", "agy:-", "-").returncode != 0
    assert call("publish_principal_root", f"agy:{SID}").stdout.strip() == SID
    assert call("publish_hold_ref", f"agy:{SID}").stdout.strip() == f"refs/holds/_agy/{SID}"
    assert call("publish_hold_ref", "agy:a/b").returncode != 0
    assert call("publish_hold_token", f"refs/holds/_agy/{SID}").stdout.strip() == f"agy:{SID}"


@pytest.mark.parametrize("operation", ["commit", "stamp", "set"])
def test_agy_beside_a_claude_id_fails_closed(repo, operation):
    checkout, run = repo
    extra = {"CLAUDE_CODE_SESSION_ID": OTHER}
    before = run("git", "rev-parse", "HEAD").stdout
    if operation == "commit":
        result = run("git", "commit", "--allow-empty", "-qm", "x", extra=extra, check=False)
    elif operation == "set":
        result = hold(run, "set", extra=extra, check=False)
    else:
        msg = checkout / "message"
        msg.write_text("conflict\n")
        result = run("bash", str(ROOT / "scripts/prepare-commit-msg-session-id.sh"),
                     str(msg), extra=extra, check=False)
        assert msg.read_text() == "conflict\n"
    assert result.returncode != 0
    assert "conflict" in result.stderr.lower()
    assert run("git", "rev-parse", "HEAD").stdout == before
    assert hold(run, "list", harness=None).stdout == ""


@pytest.mark.parametrize("sid", ["a/b", "a.b", "a b", "../x"])
def test_agy_invalid_root_fails_closed(repo, sid):
    _, run = repo
    assert hold(run, "set", sid=sid, check=False).returncode != 0
    assert run("git", "commit", "--allow-empty", "-qm", "invalid",
               sid=sid, check=False).returncode != 0
    assert hold(run, "list", harness=None).stdout == ""


def test_an_agy_co_author_token_is_silent(repo):
    checkout, run = repo
    msg = checkout / "message"
    msg.write_text(f"work\n\nCo-Authored-Session-Id: agy:{OTHER}\n")
    result = run("bash", str(ROOT / "scripts/prepare-commit-msg-session-id.sh"), str(msg))
    assert f"Co-Authored-Session-Id: agy:{OTHER}" in msg.read_text()
    assert "Co-Authored-Session-Id" not in result.stderr
