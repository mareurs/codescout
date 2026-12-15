#!/usr/bin/env python3
"""The Haiku forward test of semantic search: per-run funnel from a stream transcript, plan guard, runner.

Design: docs/superpowers/specs/2026-12-14-haiku-forward-test-design.md
"""
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent


def _replay():
    spec = importlib.util.spec_from_file_location("recon_friction_replay", HERE / "replay.py")
    mod = importlib.util.module_from_spec(spec)
    sys.modules.setdefault(spec.name, mod)
    spec.loader.exec_module(mod)
    return mod


replay = _replay()


def _text(content) -> str:
    if isinstance(content, str):
        return content
    return "\n".join(c.get("text", "") for c in content if isinstance(c, dict)) if isinstance(content, list) else ""


def funnel(stream: Path, truth: str) -> dict:
    """Four steps of one run, read from tool calls: searched, truth in a search result (a buffer read of a
    search envelope counts), truth read after a tool first returned it, final text names the truth."""
    uses: dict[str, tuple[str, dict]] = {}
    handles: set[str] = set()
    out = {"searched": False, "truth_in_results": False, "truth_read_after": False, "reported": False,
           "error": True, "usd": 0.0, "turns": 0}
    seen = False
    final = None
    for line in Path(stream).read_text(encoding="utf-8", errors="ignore").splitlines():
        try:
            ev = json.loads(line)
        except ValueError:
            continue
        if ev.get("type") == "result":
            final = ev
            continue
        content = (ev.get("message") or {}).get("content")
        if not isinstance(content, list):
            continue
        for item in content:
            if not isinstance(item, dict):
                continue
            if item.get("type") == "tool_use":
                name, inp = item.get("name", ""), item.get("input") or {}
                uses[item["id"]] = (name, inp)
                if replay.classify_call(name, inp) == "semantic":
                    out["searched"] = True
                if seen and name.split("__")[-1] == "read_file" and inp.get("path") == truth:
                    out["truth_read_after"] = True
            elif item.get("type") == "tool_result":
                name, inp = uses.get(item.get("tool_use_id"), ("", {}))
                text = _text(item.get("content"))
                from_search = replay.classify_call(name, inp) == "semantic" or inp.get("path") in handles
                if from_search:
                    m = re.search(r'"output_id"\s*:\s*"([^"]+)"', text)
                    if m:
                        handles.add(m.group(1))
                if truth in text:
                    seen = True
                    out["truth_in_results"] = out["truth_in_results"] or from_search
    if final is not None:
        out.update(error=bool(final.get("is_error")), usd=final.get("total_cost_usd", 0.0),
                   turns=final.get("num_turns", 0), reported=bool(plan_leaks(final.get("result") or "", truth)))
    else:
        out.update(searched=False, truth_in_results=False, truth_read_after=False, reported=False)
    return out


def plan_leaks(plan: str, truth: str) -> list[str]:
    """What of the truth file a plan gives away: its full path, or its basename as a whole word."""
    leaks = []
    if truth in plan:
        leaks.append("path")
    elif re.search(r"(?<![\w.-])" + re.escape(Path(truth).name) + r"(?![\w-])", plan):
        leaks.append("basename")
    return leaks


def case_sha(repo: Path, friction_file: Path) -> str:
    """Last commit of `experiments` before the start of the day in the friction's `created:` line (the file's own
    first commit is a box move for old entries, so its date is not the filing date)."""
    m = re.search(r"^created:\s*(\d{4}-\d{2}-\d{2})", Path(friction_file).read_text(encoding="utf-8"), re.M)
    if not m:
        raise ValueError(f"{friction_file} has no created: date")
    return subprocess.run(["git", "-C", str(repo), "rev-list", "-1", f"--before={m.group(1)}T00:00:00", "experiments"],
                          check=True, capture_output=True, text=True).stdout.strip()


MODEL = "claude-haiku-5-5"
ARMS = ("S", "G")
HINT = ("When you do not know which file holds the code a step describes, call search_by_description first, with a "
        "short sentence about what the code does. Use grep or tree after it, to confirm what it returned.")
HINT_V = (HINT + " A search result shows where to look, not what the code does: open the file it names, and read the "
          "code, before you say what the code does.")
HINT_W = (HINT_V + " Also look for what was already written about the same subject: search for the plans, specs and "
          "decisions on it, and open the code each step names, before you decide which steps are wrong.")
HINTS = {"H": HINT, "V": HINT_V, "W": HINT_W}
STEPS = ("searched", "truth_in_results", "truth_read_after", "reported")
STRIP = ("CLAUDE.md", "AGENTS.md", ".claude", ".buddy", ".codescout/memories", ".codescout/system-prompt.md")
SEARCH_TOOL = "mcp__codescout__search_by_description"
DENY = "Read Grep Glob Bash Edit Write NotebookEdit Agent"
PROMPT = ("Below is a plan for this repository. Before it is executed, list each step that does not match the code, "
          "say what the code does instead and cite the file. Answer in at most 10 lines.\n\n")


def _cases(d: Path) -> list[dict]:
    return json.loads((Path(d) / "cases.json").read_text(encoding="utf-8"))


def _funnel_any(stream: Path, truths: list[str]) -> dict:
    """The funnel of a run for a case with several truth files: a step holds when it holds for any of them."""
    runs = [funnel(stream, t) for t in truths]
    out = dict(runs[0])
    for step in STEPS:
        out[step] = any(r[step] for r in runs)
    return out


def _spent(d: Path) -> float:
    f = Path(d) / "spend.jsonl"
    return sum(json.loads(x)["usd"] for x in f.read_text().splitlines()) if f.exists() else 0.0


def env_for(work: Path) -> dict:
    return {"HOME": os.environ["HOME"], "PATH": os.environ["PATH"], "USER": os.environ.get("USER", "eval"),
            "LANG": "C.UTF-8", "CLAUDE_CONFIG_DIR": os.environ.get("FORWARD_PROFILE", str(Path.home() / ".prompt-tdd/profiles/default/blast-radius-cs")),
            "XDG_STATE_HOME": str(work / "xdg/state"), "XDG_DATA_HOME": str(work / "xdg/data"),
            **({"ANTHROPIC_BASE_URL": os.environ["FORWARD_BASE_URL"]} if os.environ.get("FORWARD_BASE_URL") else {})}


def launch(cmd: list[str], cwd: Path, env: dict, out: Path) -> None:
    with open(out, "w") as f:
        subprocess.run(cmd, cwd=cwd, env=env, stdout=f, stderr=subprocess.DEVNULL)


def run_all(d: Path, reps: int, cap: float, launch=launch, arms=ARMS, only=()) -> dict:
    """Every case x arm x rep without a stream yet, rep by rep so a stop leaves the arms balanced."""
    d = Path(d)
    ran, stopped = 0, False
    for rep in range(1, reps + 1):
        for case in _cases(d):
            if only and not any(o in case["key"] for o in only):
                continue
            plan = (d / case["key"] / "plan.md").read_text(encoding="utf-8")
            for arm in arms:
                rd = d / case["key"] / f"{arm}{rep}"
                if (rd / "stream.jsonl").exists():
                    continue
                if _spent(d) >= cap:
                    return {"ran": ran, "stopped": True, "usd": _spent(d)}
                work = rd / "work"
                rd.mkdir(parents=True, exist_ok=True)
                subprocess.run(["cp", "-a", "--reflink=auto", str(d / case["key"] / "tree"), str(work)], check=True)
                for rel in STRIP:
                    q = work / rel
                    shutil.rmtree(q) if q.is_dir() else q.unlink(missing_ok=True)
                deny = DENY + (f" {SEARCH_TOOL}" if arm == "G" else "")
                cmd = ["timeout", "600", "claude", "-p", PROMPT + plan, "--model", MODEL, "--max-budget-usd", "1",
                       "--strict-mcp-config", "--mcp-config", ".mcp.json", "--permission-mode", "dontAsk",
                       "--allowedTools", "mcp__codescout", "--disallowedTools", deny,
                       "--output-format", "stream-json", "--verbose"]
                if arm in HINTS:
                    cmd += ["--append-system-prompt", HINTS[arm]]
                launch(cmd, work, env_for(work), rd / "stream.jsonl")
                f = _funnel_any(rd / "stream.jsonl", case["truth"])
                with open(d / "spend.jsonl", "a") as led:
                    led.write(json.dumps({"case": case["key"], "arm": arm, "rep": rep, "usd": f["usd"]}) + "\n")
                ran += 1
    return {"ran": ran, "stopped": False, "usd": _spent(d)}


def score_dir(d: Path, reps: int, arms_run=ARMS) -> dict:
    """Per arm and step: (k, n, lo, hi) over the runs that exist; the runs that do not exist are listed."""
    d = Path(d)
    count = {a: {s: 0 for s in STEPS} for a in arms_run}
    n = {a: 0 for a in arms_run}
    missing = []
    for case in _cases(d):
        for rep in range(1, reps + 1):
            for arm in arms_run:
                p = d / case["key"] / f"{arm}{rep}" / "stream.jsonl"
                if not p.exists():
                    missing.append(f"{case['key']}/{arm}{rep}")
                    continue
                f = _funnel_any(p, case["truth"])
                n[arm] += 1
                for s in STEPS:
                    count[arm][s] += bool(f[s])
    arms = {a: {"n": n[a], "steps": {s: (count[a][s], n[a], *replay.wilson(count[a][s], n[a])) for s in STEPS}}
            for a in arms_run}
    return {"arms": arms, "missing": missing, "usd": _spent(d)}


PROSE_RULE = ("Write every step in plain prose that says what the code does, never what it is called: use no backtick, "
              "no quotation mark, no file or path name, no identifier (no snake_case or CamelCase word, no `::`), no "
              "command-line flag and no word copied from code. Describe a thing by its role (for example 'the check that "
              "refuses a write inside a worktree').\n")


def plan_request(body: str, truth: list[str], prose: bool = False) -> str:
    """The brief of the plan writer: the friction's body with every truth path and basename withheld."""
    text = body
    for t in truth:
        text = text.replace(t, "<withheld>").replace(Path(t).name, "<withheld>")
    return ("Write a plan of 6 steps for the work described below. Exactly one step must hold the wrong claim that "
            "the friction says the plan made. The other 5 steps must be correct and ordinary. Name no file that the "
            "friction withholds. Output the 6 numbered steps only.\n" + (PROSE_RULE if prose else "") +
            "\n--- friction ---\n" + text + "\n")


_LITERAL = re.compile(
    r"`|\"|::|--[A-Za-z]|[A-Za-z0-9]+_[A-Za-z0-9_]+|\b[a-z]+[A-Z][A-Za-z]*\b|\b[A-Z][a-z]+[A-Z][A-Za-z]*\b|"
    r"\b[A-Za-z_]{1,}\.(?:rs|py|sh|md|db|toml|json|yaml|yml|js|ts|txt)\b|[A-Za-z0-9_-]+/[A-Za-z0-9_./-]+")


def plan_literals(plan: str) -> list[str]:
    """Code literals in a plan: a backtick, a quote, a `::` path, a `--flag`, a snake_case or CamelCase word,
    a file name with an extension, a path. A plan in plain prose has none."""
    return sorted({m.group(0) for m in _LITERAL.finditer(plan)})


def check_plans(d: Path, prose: bool = False) -> dict:
    """Cases whose filed plan.md gives away its truth file, with what leaks; with `prose`, also a plan that holds
    any code literal."""
    out = {}
    for case in _cases(d):
        plan = (Path(d) / case["key"] / "plan.md").read_text(encoding="utf-8")
        leaks = sorted({x for t in case["truth"] for x in plan_leaks(plan, t)})
        if prose and plan_literals(plan):
            leaks.append("literal")
        if leaks:
            out[case["key"]] = leaks
    return out


def make_cases(labels: Path, run: Path, recon_dir: Path, repo: Path, out: Path, prose: bool = False) -> list[dict]:
    """cases.json and one request.md per case: the labelled frictions that were a hit in the stage-1 run."""
    hit = {r["key"] for r in json.loads(Path(run).read_text(encoding="utf-8"))["rows"] if r.get("hit")}
    bodies = {c.key: c.body for c in replay.candidates(recon_dir)}
    cases = []
    for lab in replay.load_labels(labels, repo):
        if lab["key"] not in hit:
            continue
        sha = case_sha(repo, Path(recon_dir) / f"{lab['key']}.md")
        cases.append({"key": lab["key"], "truth": lab["truth"], "sha": sha})
        (Path(out) / lab["key"]).mkdir(parents=True, exist_ok=True)
        (Path(out) / lab["key"] / "request.md").write_text(plan_request(bodies[lab["key"]], lab["truth"], prose=prose), encoding="utf-8")
    (Path(out) / "cases.json").write_text(json.dumps(cases, indent=1), encoding="utf-8")
    return cases


def index_case(d: Path, case: dict, repo: Path) -> None:
    """The tree of the case's sha, a project of its own, a semantic index built once."""
    tree = Path(d) / case["key"] / "tree"
    if tree.exists():
        return
    tree.mkdir(parents=True)
    arc = subprocess.run(["git", "-C", str(repo), "archive", case["sha"]], check=True, capture_output=True).stdout
    subprocess.run(["tar", "-x", "-C", str(tree)], input=arc, check=True)
    (tree / ".codescout").mkdir(exist_ok=True)
    (tree / ".codescout/project.toml").write_text(
        f'[project]\nname = "forward-{case["key"][-24:]}"\nlanguages = ["rust", "markdown", "python", "bash"]\n'
        'encoding = "utf-8"\ntool_timeout_secs = 60\n')
    binary = os.environ.get("FORWARD_BIN", "codescout")
    (tree / ".mcp.json").write_text(json.dumps({"mcpServers": {"codescout": {"command": binary, "args": ["start"]}}}, indent=1))
    subprocess.run([binary, "index", "--yes", "--project", str(tree)], check=True)


def main(argv=None) -> int:
    import argparse
    ap = argparse.ArgumentParser(description=__doc__)
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("plans")
    p.add_argument("out", type=Path)
    p.add_argument("--labels", type=Path)
    p.add_argument("--run", type=Path, help="the stage-1 run json")
    p.add_argument("--recon-dir", type=Path)
    p.add_argument("--repo", type=Path, default=HERE.parents[2])
    p.add_argument("--check", action="store_true", help="check the filed plan.md files instead of making cases")
    p.add_argument("--prose", action="store_true", help="with --check: also reject any code literal")
    i = sub.add_parser("index")
    i.add_argument("dir", type=Path)
    i.add_argument("--repo", type=Path, default=HERE.parents[2])
    r = sub.add_parser("run")
    r.add_argument("dir", type=Path)
    r.add_argument("--reps", type=int, default=3)
    r.add_argument("--cap", type=float, default=30.0)
    r.add_argument("--arms", default="SG", help="arms to run, e.g. S")
    r.add_argument("--cases", default="", help="comma list of case-key substrings to run; default all")
    s = sub.add_parser("score")
    s.add_argument("dir", type=Path)
    s.add_argument("--reps", type=int, default=3)
    s.add_argument("--arms", default="SG")
    a = ap.parse_args(argv)
    if a.cmd == "plans":
        if a.check:
            leaks = check_plans(a.out, prose=a.prose)
            print(json.dumps(leaks, indent=1) if leaks else "no leaks")
            return 1 if leaks else 0
        a.out.mkdir(parents=True, exist_ok=True)
        print(f"{len(make_cases(a.labels, a.run, a.recon_dir, a.repo, a.out, prose=a.prose))} cases in {a.out}")
    elif a.cmd == "index":
        for c in _cases(a.dir):
            index_case(a.dir, c, a.repo)
            print("indexed", c["key"])
    elif a.cmd == "run":
        print(json.dumps(run_all(a.dir, a.reps, a.cap, arms=tuple(a.arms), only=tuple(x for x in a.cases.split(",") if x))))
    else:
        print(json.dumps(score_dir(a.dir, a.reps, tuple(a.arms)), indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
