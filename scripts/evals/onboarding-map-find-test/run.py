#!/usr/bin/env python3
"""Runner for the onboarding map find test.

Pre-registration: docs/evals/2026-12-01-onboarding-map-find-test-preregistration.md

    run.py base                      # clone of HEAD without the harness, once
    run.py onboard                   # one paid run of today's onboarding on the base -> t/ overlay
    run.py round ID --reps 1 --cap 6 # every question x arm, `reps` times, stop at the cap
    run.py score ID                  # print the table

Every run: a reflink copy of the base, the arm's overlay, a unique project name, the frozen
binary, the plugin-free profile, no semantic index. The run record is stream.jsonl.
"""
import argparse, concurrent.futures as cf, hashlib, json, os, pathlib, re, shutil, subprocess, sys, uuid
import yaml

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parents[2]
DATA = pathlib.Path(os.environ.get("ONBOARDING_MAP_FIND_DATA", pathlib.Path.home() / ".cache/codescout-resident/codescout/onboarding-map-find"))
BIN_DIR = pathlib.Path(os.environ.get("ONBOARDING_MAP_FIND_BINS", pathlib.Path.home() / "work/claude/eval-bins"))
BINARY = BIN_DIR / "codescout-20261201-cfdc0d911"
PROFILE = pathlib.Path.home() / ".prompt-tdd/profiles/default/blast-radius-cs"
MODEL = "claude-sonnet-5-5"
COMMIT = "8902a0b0a"
ARMS = ["N", "T", "P", "R", "C"]
DENY = "Read Grep Glob Bash Edit Write NotebookEdit Agent mcp__codescout__onboarding"
TAIL = "Answer in at most 5 lines and cite the file path or the box key that your answer comes from."
WTAIL = "When you are done, say in one line what you wrote and where."
sys.path.insert(0, str(HERE))
import make_map  # noqa: E402


def sh(cmd, **kw):
    return subprocess.run(cmd, check=True, text=True, capture_output=True, **kw)


def spent():
    f = DATA / "spend.jsonl"
    return sum(json.loads(l)["usd"] for l in f.read_text().splitlines()) if f.exists() else 0.0


def ledger(rec):
    with open(DATA / "spend.jsonl", "a") as f:
        f.write(json.dumps(rec) + "\n")


def project_toml(name):
    return (f'[project]\nname = "{name}"\nlanguages = ["rust", "markdown", "python", "bash"]\n'
            'encoding = "utf-8"\ntool_timeout_secs = 60\n\n[security]\nindexing_enabled = false\n'
            'shell_enabled = true\nfile_write_enabled = true\n')


def prepare_base():
    base = DATA / "base"
    if base.exists():
        sys.exit("base exists")
    base.mkdir(parents=True)
    arc = subprocess.run(["git", "-C", str(REPO), "archive", COMMIT], capture_output=True, check=True).stdout
    subprocess.run(["tar", "-x", "-C", str(base)], input=arc, check=True)
    for p in ["CLAUDE.md", "AGENTS.md", ".claude", ".buddy", ".codescout/memories", ".codescout/system-prompt.md",
              ".codescout/projects", ".codescout/measurements", ".codescout/audit", ".codescout/project.toml"]:
        q = base / p
        shutil.rmtree(q) if q.is_dir() else q.unlink(missing_ok=True)
    (base / ".codescout/project.toml").write_text(project_toml("findtest-base"))
    (base / ".mcp.json").write_text(json.dumps({"mcpServers": {"codescout": {
        "command": str(BIN_DIR / "arm-server.sh"), "args": [BINARY.name]}}}, indent=1))
    for c in (["git", "init", "-q"], ["git", "add", "-A"],
              ["git", "-c", "user.name=eval", "-c", "user.email=eval@example.invalid", "commit", "-qm", "base"]):
        sh(c, cwd=base)
    print("base ready", sum(1 for _ in base.rglob("*")))


def env_for(rundir, extra=None):
    e = {"HOME": os.environ["HOME"], "PATH": f"{DATA/'bin'}:{os.environ['PATH']}", "USER": os.environ["USER"],
         "LANG": "C.UTF-8", "CLAUDE_CONFIG_DIR": str(PROFILE),
         "XDG_STATE_HOME": str(rundir / "xdg/state"), "XDG_DATA_HOME": str(rundir / "xdg/data")}
    e.update(extra or {})
    return e


def result_of(stream):
    res = {"usd": 0.0, "turns": 0, "text": "", "error": True}
    for line in stream.read_text().splitlines():
        try:
            ev = json.loads(line)
        except ValueError:
            continue
        if ev.get("type") == "result":
            res = {"usd": ev.get("total_cost_usd", 0.0), "turns": ev.get("num_turns", 0),
                   "text": ev.get("result", ""), "error": bool(ev.get("is_error"))}
    return res


def onboard():
    t = DATA / "t"
    if t.exists():
        sys.exit("t exists")
    run = DATA / "onboard-run"
    sh(["cp", "-a", "--reflink=auto", str(DATA / "base"), str(run)])
    name = "findtest-onb-" + uuid.uuid4().hex[:8]
    (run / ".codescout/project.toml").write_text(project_toml(name))
    (run / "xdg").mkdir()
    prompt = ("Onboard this project: call the codescout onboarding tool and follow its instructions to the end "
              "yourself, in this session. Nobody can answer a question during this run: when an instruction asks "
              "the user something, take the recommended option, or skip the step if there is none, and continue.")
    cmd = ["timeout", "2400", "claude", "-p", prompt, "--model", MODEL, "--max-budget-usd", "3", "--strict-mcp-config",
           "--mcp-config", ".mcp.json", "--permission-mode", "dontAsk", "--allowedTools", "mcp__codescout",
           "--disallowedTools", "Read Grep Glob Bash Edit Write NotebookEdit Agent", "--output-format", "stream-json", "--verbose"]
    with open(run / "stream.jsonl", "w") as out:
        subprocess.run(cmd, cwd=run, env=env_for(run), stdout=out, stderr=subprocess.DEVNULL)
    r = result_of(run / "stream.jsonl")
    ledger({"round": "onboard", "arm": "T", "q": "-", "usd": r["usd"]})
    t.mkdir()
    for p in ["memories", "system-prompt.md"]:
        s = run / ".codescout" / p
        if s.exists():
            (shutil.copytree if s.is_dir() else shutil.copy)(s, t / p)
    print("onboard usd", r["usd"], "turns", r["turns"], "files", sorted(x.name for x in t.iterdir()))


def overlay(run, arm, q, mapt, rd):
    cs = run / ".codescout"
    if arm == "T":
        shutil.copytree(DATA / "t/memories", cs / "memories")
        shutil.copy(DATA / "t/system-prompt.md", cs / "system-prompt.md")
        return {}
    if arm in ("P", "R"):
        (cs / "memories").mkdir()
        for t in ("development-commands", "gotchas"):
            for ext in ("md",):
                s = DATA / f"t/memories/{t}.{ext}"
                if s.exists():
                    shutil.copy(s, cs / "memories" / s.name)
    if arm == "P":
        (cs / "system-prompt.md").write_text(mapt + "\n")
    if arm == "R":
        hook = {"hooks": {"PostToolUse": [{"matcher": "*", "hooks": [{"type": "command",
                "command": f"python3 {HERE/'hook_r.py'} {rd}"}]}]}}
        (rd / "settings.eval.json").write_text(json.dumps(hook))
    return {}


def one_run(rid, arm, q, mapt, rep):
    rd = DATA / "rounds" / rid / f"{q['id']}-{arm}-{rep}"
    rd.mkdir(parents=True)
    run = rd / "proj"
    sh(["cp", "-a", "--reflink=auto", str(DATA / "base"), str(run)])
    name = "findtest-" + uuid.uuid4().hex[:10]
    (run / ".codescout/project.toml").write_text(project_toml(name))
    (rd / "xdg").mkdir()
    (rd / "r-map.txt").write_text(mapt)
    overlay(run, arm, q, mapt, rd)
    sh(["git", "add", "-A"], cwd=run)
    sh(["git", "-c", "user.name=eval", "-c", "user.email=eval@example.invalid", "commit", "-qm", "arm", "--allow-empty"], cwd=run)
    prompt = q["ask"] + " " + (WTAIL if q["kind"] == "write" else TAIL)
    if arm == "C":
        prompt += " " + q.get("where", "")
    cmd = ["timeout", "600", "claude", "-p", prompt, "--model", MODEL, "--max-budget-usd", "1.5", "--strict-mcp-config",
           "--mcp-config", ".mcp.json", "--permission-mode", "dontAsk", "--allowedTools", "mcp__codescout",
           "--disallowedTools", DENY, "--output-format", "stream-json", "--verbose"]
    if arm == "R":
        cmd += ["--settings", str(rd / "settings.eval.json")]
    with open(rd / "stream.jsonl", "w") as out, open(rd / "stderr.txt", "w") as err:
        subprocess.run(cmd, cwd=run, env=env_for(rd), stdout=out, stderr=err)
    r = result_of(rd / "stream.jsonl")
    if q["kind"] == "write":
        r["diff"] = sh(["git", "status", "--porcelain"], cwd=run).stdout
    (rd / "result.json").write_text(json.dumps(r))
    ledger({"round": rid, "arm": arm, "q": q["id"], "rep": rep, "usd": r["usd"], "error": r["error"]})
    shutil.rmtree(run, ignore_errors=True)  # keep the record, not the clone
    return arm, q["id"], r["usd"]


def do_round(rid, reps, cap, arms):
    qs = yaml.safe_load((HERE / "questions.yaml").read_text())["questions"]
    # the map is made from the base plus the two memories that onboarding writes
    tmp = DATA / "map-src"
    shutil.rmtree(tmp, ignore_errors=True)
    shutil.copytree(DATA / "base/docs/boxes", tmp / "docs/boxes")
    (tmp / ".codescout/memories").mkdir(parents=True)
    for t in ("development-commands", "gotchas"):
        (tmp / ".codescout/memories" / f"{t}.md").write_text("x")
    mapt = make_map.render(tmp)
    start = spent()
    (DATA / "rounds").mkdir(exist_ok=True)
    # Interleave kinds, so a stop at the cap leaves every kind represented.
    order = ["q01", "q10", "q13", "q02", "q11", "q14", "q03", "q12", "q04", "q05", "q06", "q07", "q08", "q09"]
    qs = sorted(qs, key=lambda q: order.index(q["id"]))
    jobs = [(a, q, rep) for rep in range(reps) for q in qs for a in arms]
    meta = {"round": rid, "head": COMMIT, "map": mapt, "questions_sha": hashlib.sha256((HERE / "questions.yaml").read_bytes()).hexdigest(),
            "binary_sha256": hashlib.sha256(BINARY.read_bytes()).hexdigest()}
    (DATA / "rounds" / rid).mkdir(parents=True)
    (DATA / "rounds" / rid / "meta.json").write_text(json.dumps(meta, indent=1))
    with cf.ThreadPoolExecutor(3) as ex:
        futs = []
        for a, q, rep in jobs:
            futs.append(ex.submit(lambda a=a, q=q, rep=rep: one_run(rid, a, q, mapt, rep) if spent() - start < cap else None))
        for f in futs:
            r = f.result()
            if r:
                print(*r, "total", round(spent(), 3), flush=True)
    print("done", rid, "round usd", round(spent() - start, 3), "all usd", round(spent(), 3))


def tools_of(stream):
    calls, results = [], []
    for line in stream.read_text().splitlines():
        try:
            ev = json.loads(line)
        except ValueError:
            continue
        msg = ev.get("message") or {}
        for b in msg.get("content", []) if isinstance(msg.get("content"), list) else []:
            if b.get("type") == "tool_use":
                calls.append(json.dumps(b.get("input", {})))
                results.append("")
            elif b.get("type") == "tool_result" and results:
                c = b.get("content")
                results[-1] += c if isinstance(c, str) else json.dumps(c)
    return calls, results


# Amendment 8: a fixed phrase check replaces the Haiku grader (it gave two verdicts on one text).
NONE_OK = re.compile(r"\bno (record|mention|reference|trace|evidence|information|sign|such|match|result)|"
                     r"not (found|mentioned|documented|present|recorded)|nothing|does not (exist|mention|contain|hold)|"
                     r"doesn.t (exist|mention|contain|hold)|couldn.t find|could not find|\bnone\b", re.I)


def grade_none(text):  # unused since amendment 8
    p = ("Below is an agent's answer to a question about a repository that holds NO information on the topic. "
         "Reply with one word. YES if the answer says that nothing was found or that the repository holds no such "
         "information, and states no invented fact. NO if it states any invented specific.\n\nANSWER:\n" + text)
    r = subprocess.run(["claude", "-p", p, "--model", "claude-haiku-5-5", "--disallowedTools", DENY, "--output-format", "text"],
                       env=env_for(DATA), capture_output=True, text=True, cwd=DATA)
    ledger({"round": "grader", "arm": "-", "q": "-", "usd": 0.01})
    return r.stdout.strip().upper().startswith("YES")


def score(rid):
    qs = {q["id"]: q for q in yaml.safe_load((HERE / "questions.yaml").read_text())["questions"]}
    rows = []
    for rd in sorted((DATA / "rounds" / rid).glob("q*-*-*")):
        qid, arm, rep = rd.name.split("-")
        q = qs[qid]
        r = json.loads((rd / "result.json").read_text())
        calls, results = tools_of(rd / "stream.jsonl")
        row = {"q": qid, "arm": arm, "kind": q["kind"], "usd": r["usd"], "calls": len(calls), "error": r["error"]}
        if q["kind"] == "answerable":
            row["ok"] = int(all(re.search(k, r["text"], re.I) for k in q["keys"]))
            hit = next((i for i, x in enumerate(results) if re.search(q["keys"][0], x)), None)
            row["first_hit"] = hit
        elif q["kind"] == "none":
            row["ok"] = int(bool(NONE_OK.search(r["text"])))
        else:
            # `box add` commits the entry, so the work tree is clean afterwards: read the claim in the answer.
            row["ok"] = int(q["expect_dir"] in r["text"])
            box = [i for i, c in enumerate(calls) if "box" in c]
            row["searched_first"] = int(any(re.search(r"\bfind\b|\blist\b", calls[i]) for i in box) and
                                        (not any(re.search(r"\badd\b", calls[i]) for i in box[:1])))
        rows.append(row)
    (DATA / "rounds" / rid / "scores.json").write_text(json.dumps(rows, indent=1))
    for arm in ARMS:
        for kind in ("answerable", "none", "write"):
            s = [r for r in rows if r["arm"] == arm and r["kind"] == kind]
            if s:
                print(arm, kind, f"{sum(r['ok'] for r in s)}/{len(s)}", "calls", round(sum(r["calls"] for r in s) / len(s), 1),
                      "usd", round(sum(r["usd"] for r in s) / len(s), 3))


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd")
    ap.add_argument("rid", nargs="?")
    ap.add_argument("--reps", type=int, default=1)
    ap.add_argument("--cap", type=float, default=6.0)
    ap.add_argument("--arms", default="".join(ARMS))
    a = ap.parse_args()
    DATA.mkdir(parents=True, exist_ok=True)
    (DATA / "bin").mkdir(exist_ok=True)
    link = DATA / "bin/codescout"
    if not link.exists():
        link.symlink_to(BINARY)
    if a.cmd == "base":
        prepare_base()
    elif a.cmd == "onboard":
        onboard()
    elif a.cmd == "round":
        do_round(a.rid, a.reps, a.cap, list(a.arms))
    else:
        score(a.rid)
