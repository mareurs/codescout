"""The context-miner eval harness (scripts/evals/context-miner): the quote grader keeps its controls, the harness refuses
a scenario file inside the repository, the prompts carry the arm lines, and the answer screen reads Answer and Known."""
import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DIR = ROOT / "scripts" / "evals" / "context-miner"


def run(*args, cwd=ROOT):
    return subprocess.run([sys.executable, "-I", *map(str, args)], cwd=cwd, capture_output=True, text=True)


def test_grader_passes_its_controls():
    out = run(DIR / "grade.py", "--controls", DIR / "controls.json")
    assert out.returncode == 0, out.stdout + out.stderr
    assert "MISMATCH" not in out.stdout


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
