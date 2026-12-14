"""The Haiku forward test (scripts/evals/recon-friction-replay/forward.py): the funnel of a stream transcript,
the plan guard, the case sha and the runner's scoring."""
import importlib.util
import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PATH = Path(os.environ.get("RECON_FORWARD_PATH") or ROOT / "scripts" / "evals" / "recon-friction-replay" / "forward.py")
SEARCH = "mcp__codescout__search_by_description"
READ = "mcp__codescout__read_file"
GREP = "mcp__codescout__grep"
TRUTH = "src/a.rs"


def load():
    spec = importlib.util.spec_from_file_location("recon_forward", PATH)
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod
    spec.loader.exec_module(mod)
    return mod


def use(i, name, inp):
    return {"type": "assistant", "message": {"content": [{"type": "tool_use", "id": f"t{i}", "name": name, "input": inp}]}}


def got(i, text):
    return {"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": f"t{i}", "content": text}]}}


def final(text, usd=0.1, turns=3):
    return {"type": "result", "result": text, "total_cost_usd": usd, "num_turns": turns, "is_error": False}


def stream(tmp_path, events, name="stream.jsonl"):
    p = tmp_path / name
    p.write_text("\n".join(json.dumps(e) for e in events) + "\n")
    return p


def test_funnel_full_path(tmp_path):
    f = load().funnel(stream(tmp_path, [
        use(1, SEARCH, {"query": "q"}), got(1, '{"results":[{"file_path":"src/a.rs"}]}'),
        use(2, READ, {"path": TRUTH}), got(2, "fn main"),
        final("plan is wrong about src/a.rs", 0.2, 4)]), TRUTH)
    assert (f["searched"], f["truth_in_results"], f["truth_read_after"], f["reported"], f["error"]) == (True,) * 4 + (False,)
    assert (f["usd"], f["turns"]) == (0.2, 4)


def test_funnel_no_search_arm(tmp_path):
    f = load().funnel(stream(tmp_path, [
        use(1, GREP, {"pattern": "x"}), got(1, "src/a.rs:3: x"),
        use(2, READ, {"path": TRUTH}), got(2, "fn"), final("src/a.rs differs")]), TRUTH)
    assert f["searched"] is False and f["truth_read_after"] is True and f["truth_in_results"] is False


def test_funnel_read_before_result_is_not_after(tmp_path):
    f = load().funnel(stream(tmp_path, [
        use(1, READ, {"path": TRUTH}), got(1, "fn"),
        use(2, SEARCH, {"query": "q"}), got(2, '{"results":[{"file_path":"src/a.rs"}]}'), final("done")]), TRUTH)
    assert f["truth_in_results"] is True and f["truth_read_after"] is False


def test_funnel_guess_only(tmp_path):
    f = load().funnel(stream(tmp_path, [use(1, GREP, {"pattern": "x"}), got(1, "none"), final("src/a.rs is wrong")]), TRUTH)
    assert f["reported"] is True and f["truth_in_results"] is False and f["truth_read_after"] is False


def test_funnel_no_result_event_is_error(tmp_path):
    f = load().funnel(stream(tmp_path, [use(1, SEARCH, {"query": "q"}), got(1, "src/a.rs")]), TRUTH)
    assert f["error"] is True
    assert not (f["searched"] or f["truth_in_results"] or f["truth_read_after"] or f["reported"])


def test_funnel_buffer_envelope(tmp_path):
    f = load().funnel(stream(tmp_path, [
        use(1, SEARCH, {"query": "q"}), got(1, '{"output_id":"@tool_x","summary":"10 results"}'),
        use(2, READ, {"path": "@tool_x", "json_path": "$.results[*].file_path"}), got(2, '2 lines\n\n["src/a.rs"]'),
        final("done")]), TRUTH)
    assert f["truth_in_results"] is True


def test_funnel_marks_an_error_result_event(tmp_path):
    ev = final("budget exceeded")
    ev["is_error"] = True
    assert load().funnel(stream(tmp_path, [ev]), TRUTH)["error"] is True


def test_plan_leaks_names_what_leaks():
    leaks = load().plan_leaks
    assert leaks("edit src/a.rs", TRUTH) == ["path"]
    assert leaks("see a.rs", TRUTH) == ["basename"]
    assert leaks("see data.rs and mya.rs", TRUTH) == []
    assert leaks("nothing here", TRUTH) == []


def test_case_sha_is_the_last_commit_before_the_friction_was_added(tmp_path):
    def git(*a, day):
        env = {**os.environ, "GIT_AUTHOR_DATE": f"2026-01-0{day}T12:00:00", "GIT_COMMITTER_DATE": f"2026-01-0{day}T12:00:00",
               "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t", "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@t"}
        return subprocess.run(["git", "-C", str(tmp_path), *a], check=True, capture_output=True, text=True, env=env).stdout.strip()
    git("init", "-q", "-b", "experiments", day=1)
    shas = []
    for day, name in ((1, "one"), (2, "two"), (3, "friction.md")):
        (tmp_path / name).write_text(name)
        git("add", "--", name, day=day)
        git("commit", "-q", "-m", name, day=day)
        shas.append(git("rev-parse", "HEAD", day=day))
    assert load().case_sha(tmp_path, tmp_path / "friction.md") == shas[1]
