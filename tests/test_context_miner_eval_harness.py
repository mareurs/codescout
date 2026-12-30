"""The context-miner eval harness (scripts/evals/context-miner): the quote graders keep their controls, the harness refuses
a scenario file inside the repository, the prompts carry the arm lines, and the answer screen reads Answer and Known."""
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
DIR = ROOT / "scripts" / "evals" / "context-miner"


def run(*args, cwd=ROOT):
    return subprocess.run([sys.executable, "-I", *map(str, args)], cwd=cwd, capture_output=True, text=True)


# v6 claims that it changes only two rules of v5, so it must pass the controls of v5 as well as its own.
PAIRS = [("grade.py", "controls.json"), ("grade_v6.py", "controls.json"), ("grade_v6.py", "controls_v6.json")]
each_pair = pytest.mark.parametrize("grader, controls", PAIRS)
each_grader = pytest.mark.parametrize("grader", ["grade.py", "grade_v6.py"])


@each_pair
def test_grader_passes_its_controls(grader, controls):
    out = run(DIR / grader, "--controls", DIR / controls)
    assert out.returncode == 0, out.stdout + out.stderr
    assert "MISMATCH" not in out.stdout
    assert len(out.stdout.splitlines()) == len(json.loads((DIR / controls).read_text()))


def grader_copy(tmp_path):
    """The graders, their controls and the fixture tree in a directory that holds no other file of this repository."""
    tmp_path.mkdir(exist_ok=True)
    for name in sorted({name for pair in PAIRS for name in pair}):
        shutil.copy(DIR / name, tmp_path / name)
    shutil.copytree(DIR / "fixtures", tmp_path / "fixtures")
    return tmp_path


def verdicts(out):
    """(line is ok, verdict) per control, in the order of the controls file."""
    rows = [re.match(r"(ok|MISMATCH)\s+(\w+)\s+want ", ln) for ln in out.stdout.splitlines()]
    assert rows and all(rows), out.stdout + out.stderr
    return [(m.group(1) == "ok", m.group(2)) for m in rows]


@each_grader
def test_controls_pass_where_no_live_file_exists(tmp_path, grader):
    copy = grader_copy(tmp_path)
    seen = set()
    for controls in [c for g, c in PAIRS if g == grader]:
        out = run(copy / grader, "--controls", copy / controls, cwd=copy)
        assert out.returncode == 0, out.stdout + out.stderr
        seen |= {v for _, v in verdicts(out)}
    assert seen == {"OK", "BAD_LINE", "BAD", "NO_QUOTE", "UNRESOLVED"}


@pytest.mark.parametrize("controls", ["controls.json", "controls_v6.json"])
def test_controls_cite_only_the_fixture_tree(controls):
    """A cite of a live file breaks at the next edit of that file, so no cite may resolve in ROOT."""
    spec = importlib.util.spec_from_file_location("miner_grade", DIR / "grade.py")
    grade = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(grade)

    def found(root, text):
        hits = [root / m.group(1) for m in grade.PATH.finditer(text) if (root / m.group(1)).exists()]
        for m in grade.KEY.finditer(text):
            hits += root.glob("docs/boxes/**/%s.md" % m.group(1))
        for m in grade.MEMORY.finditer(text):
            hits += [f for r in grade.MEMORY_ROOTS for f in root.glob("%s/**/%s.md" % (r, m.group(1)))]
        return hits

    for case in json.loads((DIR / controls).read_text()):
        text = (case.get("previous", "") + "\n" + case["bullet"]).replace("@CWD@/", "")
        assert not found(ROOT, text), "%s: cites a live file" % case["name"]
        if case["expect"] == "OK":  # the same search finds the file where it is
            assert found(DIR / "fixtures", text), case["name"]


@each_pair
def test_a_wrong_expected_verdict_of_any_control_is_a_mismatch(tmp_path, grader, controls):
    copy = grader_copy(tmp_path)
    path = copy / controls
    cases = json.loads(path.read_text())
    for i, case in enumerate(cases):
        wrong = dict(case, expect="BAD" if case["expect"] != "BAD" else "OK")
        path.write_text(json.dumps(cases[:i] + [wrong] + cases[i + 1:]))
        out = run(copy / grader, "--controls", path, cwd=copy)
        assert out.returncode == 1, case["name"]
        assert [j for j, (ok, _) in enumerate(verdicts(out)) if not ok] == [i], out.stdout


@each_pair
def test_a_line_number_far_from_the_quote_of_an_ok_control_is_a_mismatch(tmp_path, grader, controls):
    copy = grader_copy(tmp_path)
    path = copy / controls
    cases = json.loads(path.read_text())
    lined = [i for i, c in enumerate(cases) if c["expect"] == "OK" and re.search(r"\.\w+:\d+", c["bullet"])]
    assert lined
    for i in lined:
        moved = dict(cases[i], bullet=re.sub(r"(\.\w+):\d+(?:-\d+)?", r"\1:900", cases[i]["bullet"]))
        path.write_text(json.dumps(cases[:i] + [moved] + cases[i + 1:]))
        out = run(copy / grader, "--controls", path, cwd=copy)
        assert out.returncode == 1, cases[i]["name"]
        assert [(j, v) for j, (ok, v) in enumerate(verdicts(out)) if not ok] == [(i, "BAD_LINE")], out.stdout


def graded(tmp_path, grader, bullets):
    """The verdicts of one run, graded from a small checkout that has a file, a box entry and two memory roots."""
    copy = grader_copy(tmp_path / "grader")
    work = tmp_path / "checkout"
    files = {"live.md": "the live text of this checkout" + "\n" * 9 + "the tenth line of this file", "other.md": "the other text of this checkout",
             "docs/boxes/b/c/a-live-key.md": "the live text of this entry",
             "docs/boxes/memories/core/box-topic.md": "the live text of the box topic",
             ".codescout/memories/store-topic.md": "the live text of the store topic",
             ".codescout/memories/.history/old-topic.md": "the live text of the old topic"}
    for name, text in files.items():
        (work / name).parent.mkdir(parents=True, exist_ok=True)
        (work / name).write_text(text + "\n")
    runs = tmp_path / "runs.json"
    brief = "\n".join(["Evidence:", *bullets]).replace("@CWD@", str(work))
    runs.write_text(json.dumps([{"item": "E1", "arm": "M", "brief": brief}]))
    out = run(copy / grader, runs, cwd=work)
    assert out.returncode == 0, out.stderr
    return json.loads(out.stdout)["grades"]


@each_grader
def test_a_run_is_graded_against_the_working_directory_and_not_the_fixture(tmp_path, grader):
    fixture_key = re.search(r"\[\[([\w-]+)\]\]", (DIR / "controls.json").read_text()).group(1)
    assert graded(tmp_path, grader, [
        '- a - live.md:1 - "the live text of this checkout"',
        '- b - @CWD@/live.md:1 - "the live text of this checkout"',
        '- c - [[a-live-key]] - "the live text of this entry"',
        '- d - [[%s]] - "the live text of this entry"' % fixture_key,
        '- e - memory:box-topic - "the live text of the box topic"',
        '- f - memory:store-topic - "the live text of the store topic"',
        '- g - memory:old-topic - "the live text of the old topic"',
        'Known: none',
        '- h - live.md:1 - "a bullet after the evidence section"',
    ]) == ["OK", "OK", "OK", "UNRESOLVED", "OK", "OK", "UNRESOLVED"]


def test_v6_reads_every_earlier_cite_of_the_brief_after_same_file(tmp_path):
    assert graded(tmp_path, "grade_v6.py", [
        '- a - live.md:1 - "the live text of this checkout"',
        '- b - other.md:1 - "the other text of this checkout"',
        '- c - same file - "the live text of this checkout"',
        '- d - see above - "the live text of this checkout"',
        '- e - same document - "the other text of this checkout"',
        '- f - same source - "the tenth line of this file"',  # line 10, outside the window of live.md:1
    ]) == ["OK", "OK", "OK", "UNRESOLVED", "OK", "OK"]


SCEN = {"run": "T", "items": [
    {"id": "E1", "tier": "easy", "type": "one-source", "question": "q one?", "use": "u", "depth": "fast",
     "truth": "t", "answer_all": ["alpha"], "known_none": True},
    {"id": "H1", "tier": "hard", "type": "two-source", "question": "q two?", "use": "u", "depth": "deep",
     "truth": "t", "answer_all": ["beta", "gamma"], "known_none": True}]}
ARMS = {"size": {"fast": "FAST LIMIT", "deep": "DEEP LIMIT"}, "shape": "SHAPE TEXT",
        "arms": [{"arm": "M", "subagent_type": "x:miner", "model": "haiku", "lines": ["RECON LINE", "{size}"]},
                 {"arm": "F", "subagent_type": "x:miner", "model": "haiku", "size_depths": ["fast"],
                  "lines": ["RECON LINE", "{size}"]},
                 {"arm": "B", "subagent_type": "Explore", "model": "haiku", "shape": True, "lines": ["{size}"]}]}


def test_check_refuses_a_scenario_file_inside_the_repository(tmp_path):
    inside = DIR / "_inside_probe.json"
    inside.write_text(json.dumps(SCEN))
    try:
        out = run(DIR / "harness.py", "check", inside)
    finally:
        inside.unlink()
    assert out.returncode == 1
    assert "inside this repository" in out.stdout
    outside = tmp_path / "s.json"
    outside.write_text(json.dumps(SCEN))
    ok = run(DIR / "harness.py", "check", outside)
    assert ok.returncode == 0, ok.stdout
    assert json.loads(ok.stdout)["tiers"] == {"easy": 1, "medium": 0, "hard": 1, "trap": 0}


def test_prompts_carry_the_arm_lines_and_the_depth_size_line(tmp_path):
    (tmp_path / "s.json").write_text(json.dumps(SCEN))
    (tmp_path / "a.json").write_text(json.dumps(ARMS))
    out = run(DIR / "harness.py", "prompts", tmp_path / "s.json", tmp_path / "a.json", "T")
    assert out.returncode == 0, out.stderr
    got = {d["description"]: d for d in json.loads(out.stdout)}
    assert sorted(got) == ["T B E1", "T B H1", "T F E1", "T F H1", "T M E1", "T M H1"]
    assert "RECON LINE DEEP LIMIT" not in got["T F H1"]["prompt"] and "DEEP LIMIT" not in got["T F H1"]["prompt"]
    assert got["T F H1"]["prompt"].endswith("RECON LINE")
    assert "RECON LINE FAST LIMIT" in got["T F E1"]["prompt"]
    assert "RECON LINE FAST LIMIT" in got["T M E1"]["prompt"]
    assert "RECON LINE DEEP LIMIT" in got["T M H1"]["prompt"]
    assert "SHAPE TEXT" not in got["T M E1"]["prompt"]
    assert "SHAPE TEXT FAST LIMIT" in got["T B E1"]["prompt"]


def test_report_screens_the_answer_and_the_known_line(tmp_path):
    (tmp_path / "s.json").write_text(json.dumps(SCEN))
    good = "Answer: Alpha holds.\nEvidence:\nKnown: none\nNot searched / empty: nothing"
    bad = "Answer: Nothing found.\nEvidence:\nKnown: [[some-key]]\nNot searched / empty: x"
    runs = [{"item": "E1", "arm": "M", "brief": good}, {"item": "E1", "arm": "B", "brief": bad}]
    (tmp_path / "r.json").write_text(json.dumps(runs))
    out = run(DIR / "harness.py", "report", tmp_path / "s.json", tmp_path / "r.json")
    assert out.returncode == 0, out.stderr
    rows = {r["arm"]: r for r in map(json.loads, out.stdout.splitlines())}
    assert rows["M"]["screen_answer"] and rows["M"]["screen_known"]
    assert not rows["B"]["screen_answer"] and not rows["B"]["screen_known"]
    assert rows["M"]["depth"] == "fast"


def test_probe_contact_flags_the_records_of_an_earlier_probe():
    sys.path.insert(0, str(DIR))
    import harness

    hit = '{"path":"docs/boxes/quality/probes/files/2026-12-14-how-does-the-context-miner-do-on-hard-questions/runs.json"}'
    miss = '{"path":"docs/boxes/quality/probes/2026-11-26-how-often-do-agents-err.md"}'
    assert harness.PROBE_CONTACT.search(hit)
    assert not harness.PROBE_CONTACT.search(miss)
