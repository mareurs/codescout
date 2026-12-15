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


def test_case_sha_is_the_last_commit_before_the_day_the_friction_was_created(tmp_path):
    def git(*a, day):
        env = {**os.environ, "GIT_AUTHOR_DATE": f"2026-01-0{day}T12:00:00", "GIT_COMMITTER_DATE": f"2026-01-0{day}T12:00:00",
               "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t", "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@t"}
        return subprocess.run(["git", "-C", str(tmp_path), *a], check=True, capture_output=True, text=True, env=env).stdout.strip()
    git("init", "-q", "-b", "experiments", day=1)
    shas = []
    for day, name in ((1, "one"), (2, "two"), (3, "friction.md")):
        (tmp_path / name).write_text(f"---\ncreated: 2026-01-03\n---\n{name}")
        git("add", "--", name, day=day)
        git("commit", "-q", "-m", name, day=day)
        shas.append(git("rev-parse", "HEAD", day=day))
    assert load().case_sha(tmp_path, tmp_path / "friction.md") == shas[1]


def case_dir(tmp_path, key="c1", truth=("src/a.rs",)):
    d = tmp_path / "data"
    (d / key / "tree").mkdir(parents=True, exist_ok=True)
    (d / key / "plan.md").write_text("1. step one\n2. step two\n")
    (d / "cases.json").write_text(json.dumps([{"key": key, "truth": list(truth), "sha": "abc"}]))
    return d


def stub(streams):
    """A launch() that writes the next prepared stream and records the command."""
    calls = []

    def launch(cmd, cwd, env, out):
        calls.append(cmd)
        Path(out).write_text("\n".join(json.dumps(e) for e in streams[len(calls) - 1]) + "\n")
    return launch, calls


FOUND = [use(1, SEARCH, {"query": "q"}), got(1, "src/a.rs"), use(2, READ, {"path": TRUTH}), got(2, "x"), final("src/a.rs", 0.3)]
MISSED = [use(1, GREP, {"pattern": "x"}), got(1, "nothing"), final("no idea", 0.2)]


def test_run_gives_each_arm_its_tools_and_a_prompt_that_names_none(tmp_path):
    d = case_dir(tmp_path)
    launch, calls = stub([FOUND, MISSED])
    got_run = load().run_all(d, reps=1, cap=30.0, launch=launch)
    assert got_run["ran"] == 2 and got_run["stopped"] is False
    s, g = calls
    assert "mcp__codescout__search_by_description" not in s[s.index("--disallowedTools") + 1]
    assert "mcp__codescout__search_by_description" in g[g.index("--disallowedTools") + 1]
    prompt = s[s.index("-p") + 1]
    assert "step one" in prompt and "search" not in prompt.lower().split("step one")[0] and "grep" not in prompt.lower()
    assert (d / "c1" / "S1" / "stream.jsonl").exists() and (d / "c1" / "G1" / "stream.jsonl").exists()


def test_arm_h_appends_the_hint_and_the_other_arms_do_not(tmp_path):
    d = case_dir(tmp_path)
    launch, calls = stub([FOUND, FOUND, MISSED])
    m = load()
    m.run_all(d, reps=1, cap=30.0, launch=launch, arms=("S", "H", "G"))
    s, h, g = calls
    assert "--append-system-prompt" not in s and "--append-system-prompt" not in g
    assert h[h.index("--append-system-prompt") + 1] == m.HINT
    assert "mcp__codescout__search_by_description" not in h[h.index("--disallowedTools") + 1]


def test_arm_v_appends_the_hint_with_the_verify_sentence(tmp_path):
    d = case_dir(tmp_path)
    launch, calls = stub([FOUND])
    m = load()
    m.run_all(d, reps=1, cap=30.0, launch=launch, arms=("V",))
    v = calls[0]
    assert v[v.index("--append-system-prompt") + 1] == m.HINT_V
    assert m.HINT_V.startswith(m.HINT) and "open the file" in m.HINT_V


def test_only_limits_the_cases_and_arm_w_extends_the_verify_hint(tmp_path):
    d = case_dir(tmp_path)
    m = load()
    launch, calls = stub([FOUND])
    assert m.run_all(d, reps=1, cap=30.0, launch=launch, arms=("W",), only=("nomatch",))["ran"] == 0 and calls == []
    r = m.run_all(d, reps=1, cap=30.0, launch=launch, arms=("W",), only=("c1",))
    assert r["ran"] == 1 and calls[0][calls[0].index("--append-system-prompt") + 1] == m.HINT_W
    assert m.HINT_W.startswith(m.HINT_V) and "plans, specs" in m.HINT_W


def test_run_stops_at_the_cap_and_says_so(tmp_path):
    d = case_dir(tmp_path)
    launch, calls = stub([FOUND, MISSED])
    r = load().run_all(d, reps=1, cap=0.0, launch=launch)
    assert r["ran"] == 0 and r["stopped"] is True and calls == []
    launch, calls = stub([FOUND, MISSED])
    r = load().run_all(d, reps=1, cap=0.3, launch=launch)
    assert r["ran"] == 1 and r["stopped"] is True


def test_run_skips_a_run_that_already_has_a_stream(tmp_path):
    d = case_dir(tmp_path)
    launch, calls = stub([FOUND, MISSED])
    load().run_all(d, reps=1, cap=30.0, launch=launch)
    launch2, calls2 = stub([])
    assert load().run_all(d, reps=1, cap=30.0, launch=launch2)["ran"] == 0 and calls2 == []


def test_score_counts_steps_per_arm_and_reports_missing_runs(tmp_path):
    d = case_dir(tmp_path)
    launch, _ = stub([FOUND, MISSED])
    mod = load()
    mod.run_all(d, reps=1, cap=30.0, launch=launch)
    sc = mod.score_dir(d, reps=2)
    assert sc["arms"]["S"]["steps"]["searched"][:2] == (1, 1) and sc["arms"]["S"]["steps"]["reported"][:2] == (1, 1)
    assert sc["arms"]["G"]["steps"]["reported"][:2] == (0, 1) and sc["arms"]["G"]["steps"]["searched"][:2] == (0, 1)
    assert sorted(sc["missing"]) == ["c1/G2", "c1/S2"]
    assert round(sc["usd"], 2) == 0.5


def test_score_of_a_case_with_two_truth_files_counts_either(tmp_path):
    d = case_dir(tmp_path, truth=("src/z.rs", "src/a.rs"))
    launch, _ = stub([FOUND, MISSED])
    mod = load()
    mod.run_all(d, reps=1, cap=30.0, launch=launch)
    assert mod.score_dir(d, reps=1)["arms"]["S"]["steps"]["truth_in_results"][:2] == (1, 1)


def test_request_redacts_the_truth_file_from_the_friction_body(tmp_path):
    req = load().plan_request("The plan said `src/a.rs` holds X; in a.rs the code has Y.", ["src/a.rs"])
    assert "src/a.rs" not in req and "a.rs" not in req and "6 steps" in req


def test_check_plans_lists_the_cases_whose_plan_leaks(tmp_path):
    d = case_dir(tmp_path)
    (d / "c1" / "plan.md").write_text("1. open src/a.rs\n")
    assert load().check_plans(d) == {"c1": ["path"]}
    (d / "c1" / "plan.md").write_text("1. open the file\n")
    assert load().check_plans(d) == {}


def test_run_removes_the_repository_instructions_from_the_working_copy(tmp_path):
    d = case_dir(tmp_path)
    tree = d / "c1" / "tree"
    (tree / ".claude").mkdir()
    (tree / ".codescout" / "memories").mkdir(parents=True)
    (tree / ".codescout" / "project.toml").write_text("[project]\nname='x'\n")
    for f in ("CLAUDE.md", "AGENTS.md", ".codescout/system-prompt.md"):
        (tree / f).write_text("rules")
    seen = {}

    def launch(cmd, cwd, env, out):
        seen.update({p: (Path(cwd) / p).exists() for p in ("CLAUDE.md", "AGENTS.md", ".claude", ".codescout/memories",
                                                             ".codescout/system-prompt.md", ".codescout/project.toml")})
        Path(out).write_text(json.dumps(final("x")) + "\n")
    load().run_all(d, reps=1, cap=30.0, launch=launch)
    assert seen == {"CLAUDE.md": False, "AGENTS.md": False, ".claude": False, ".codescout/memories": False,
                    ".codescout/system-prompt.md": False, ".codescout/project.toml": True}


def test_reported_accepts_the_basename_as_a_whole_word_and_rejects_a_longer_word(tmp_path):
    mod = load()
    ok = mod.funnel(stream(tmp_path, [final("the gate lives in a.rs:709")], "ok.jsonl"), TRUTH)
    longer = mod.funnel(stream(tmp_path, [final("see data.rs and mya.rs")], "no.jsonl"), TRUTH)
    assert ok["reported"] is True and longer["reported"] is False


def test_a_search_started_from_a_shell_counts_as_a_search(tmp_path):
    cmd = {"command": "codescout call search_by_description '{\"query\": \"q\"}'"}
    f = load().funnel(stream(tmp_path, [use(1, "mcp__codescout__run_command", cmd), got(1, "src/a.rs"), final("x")]), TRUTH)
    assert f["searched"] is True and f["truth_in_results"] is True


def test_a_grep_for_the_tool_name_is_not_a_search(tmp_path):
    f = load().funnel(stream(tmp_path, [use(1, GREP, {"pattern": "search_by_description"}), got(1, "src/a.rs"), final("x")]), TRUTH)
    assert f["searched"] is False


def test_env_passes_the_proxy_url_only_when_asked(tmp_path, monkeypatch):
    mod = load()
    monkeypatch.delenv("FORWARD_BASE_URL", raising=False)
    assert "ANTHROPIC_BASE_URL" not in mod.env_for(tmp_path)
    monkeypatch.setenv("FORWARD_BASE_URL", "http://localhost:8082")
    assert mod.env_for(tmp_path)["ANTHROPIC_BASE_URL"] == "http://localhost:8082"


def test_run_can_be_limited_to_one_arm(tmp_path):
    d = case_dir(tmp_path)
    launch, calls = stub([FOUND])
    assert load().run_all(d, reps=1, cap=30.0, launch=launch, arms=("S",))["ran"] == 1
    assert len(calls) == 1 and (d / "c1" / "S1" / "stream.jsonl").exists() and not (d / "c1" / "G1").exists()


def test_plan_literals_finds_every_kind_of_code_literal():
    lit = load().plan_literals
    assert lit("Open `src/a.rs` first.")
    assert lit("Call resolve_target before the move.")
    assert lit("Pass --profile to start.")
    assert lit("Read WriteResolution for the arm.")
    assert lit("Use Anchor::parse here.")
    assert lit("Count rows in usage.db.")
    assert lit('Say "doc_over_mcp" in the notes.')
    assert lit("Run gate.sh at the end.")


def test_plan_literals_accepts_plain_prose():
    lit = load().plan_literals
    assert lit("The server filters its tools by a chosen profile. Check the pre-commit step, e.g. the gate.") == []
    assert lit("Start with the key gate, then the Worktree refusal. It is Step 3 of 6.") == []


def test_check_plans_in_prose_mode_reports_literals(tmp_path):
    d = case_dir(tmp_path)
    (d / "c1" / "plan.md").write_text("1. Use the server option for profiles.\n")
    assert load().check_plans(d, prose=True) == {}
    (d / "c1" / "plan.md").write_text("1. Use the --profile option.\n")
    assert load().check_plans(d, prose=True) == {"c1": ["literal"]}


def test_prose_request_forbids_code_literals_and_still_withholds_the_truth():
    req = load().plan_request("The plan said `src/a.rs` holds X.", ["src/a.rs"], prose=True)
    assert "src/a.rs" not in req and "plain prose" in req and "backtick" in req
    assert "plain prose" not in load().plan_request("x", ["src/a.rs"])


def test_a_plain_word_in_backticks_or_quotes_is_a_literal():
    lit = load().plan_literals
    assert lit("Check the `gate` first.") and lit('Check the "gate" first.')
