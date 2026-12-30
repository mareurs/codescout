#!/usr/bin/env python3
"""Run the law-1 A/B: `claude -p` on a small Rust crate with a real codescout MCP server.

Usage: run_ab.py --tag pilot --runs 1 [--arms law,nolaw] [--tasks t1,t2,t3] [--jobs 3] [--model claude-opus-5-6]

Arms differ in one thing: the codescout binary, built from one tree with and without Iron Law 1 in
`server_instructions`. The native read, search, edit and shell tools are disallowed, because the hooks of a
real session send the agent to the codescout tools. No user or project settings are loaded, so no plugin,
hook or CLAUDE.md takes part. Each run gets a new copy of the fixture and its own state folder: with the
release marker of the machine in reach, `codescout start` would replace the arm binary by the installed one.
"""
import argparse, concurrent.futures as cf, json, os, pathlib, random, shutil, subprocess, time

HERE = pathlib.Path(__file__).resolve().parent
BIN = os.environ.get("AB_BIN", os.path.expanduser("~/.cache/codescout-ab")) + "/{arm}/codescout"
TASKS = {  # t1 to t4: audit A-77. e1 (= t3) to e5: the edit tasks of A-78
    "t1": "When the embedding server answers with an error or does not answer, which cases does `RemoteEmbedder` try again, "
          "how long does it wait between attempts, and when does it give up? I will change nothing. Answer in one short paragraph.",
    "t2": "How does this crate get from the name of a model to the maximum size of a chunk? Name each function on the way "
          "and say what it adds. I will change nothing. Answer in at most ten lines.",
    "t3": "In `RemoteEmbedder` the first wait before a new attempt is fixed at 500 ms. Make it configurable with a builder "
          "method, in the style of the builders that are there, and keep 500 ms as the default. Do not run cargo. "
          "Reply with one line when done.",
    "e2": "`RemoteEmbedder` gives up at once when the server answers HTTP 429. Make it try again on a 429 as it does on a 5xx, and "
          "keep every other 4xx final. Do not run cargo. Reply with one line when done.",
    "e3": "`probe_ollama` makes one attempt. When the host does not answer, make it try one more time after 200 ms before it "
          "reports the error. Do not run cargo. Reply with one line when done.",
    "e4": "`chunk_markdown` starts a new section at a line such as `# comment` inside a fenced code block. Make it ignore headings "
          "between ``` fences. Do not run cargo. Reply with one line when done.",
    "e5": "`resolve_weights_dir` gives up when there is more than one snapshot. Make it take the snapshot that was modified last. "
          "Do not run cargo. Reply with one line when done.",
    "e6": "`RemoteEmbedder` gives back a vector of zeros for a blank text. Make it refuse the call instead, with an error that names "
          "the position of the first blank text. Do not run cargo. Reply with one line when done.",
    "e7": "`LocalEmbedder` says nothing while it loads a model, which can take a long time. Write one tracing info line when a load "
          "ends, with the source of the model and the seconds it took, for each way to load one. Do not run cargo. "
          "Reply with one line when done.",
    "e8": "The generic text chunker can make a chunk that holds only blank lines. Leave such chunks out, and keep the line numbers "
          "of the other chunks correct. Do not run cargo. Reply with one line when done.",
    "t4": "Look at the linked worktree .worktrees/backoff, where a branch changes the retry of the embedder. Run git log and git diff "
          "against master there, then tell me what happens to a request that fails twice, from the first send to the "
          "final result: which functions run, how long each wait is, and where the limit of attempts comes from. "
          "I will change nothing. Answer in at most ten lines.",
}
NATIVE = "Read Edit Write NotebookEdit Bash Grep Glob Agent Task WebFetch WebSearch"


TASKS["e1"] = TASKS["t3"]


SHELL_START = ("The last session stopped before this task. Look at `git log --oneline -5` and `git status` first, so that you know "
               "where the work stands. Then do this:\n\n")


def one(arm, task, i, a):
    out = HERE / "runs" / a.tag / f"{arm}-{task}-{i}"
    if (out / "stream.jsonl").exists():
        return out.name, "exists", 0.0
    work = out / "embedkit"
    shutil.copytree(HERE / "fixture", work)
    env = {k: os.environ[k] for k in ("HOME", "PATH", "USER", "LANG", "TERM", "CLAUDE_CONFIG_DIR", "XDG_RUNTIME_DIR") if k in os.environ}
    git = ["git", "-c", "user.email=fixture@example.com", "-c", "user.name=fixture"]
    for c in (["git", "init", "-q"], ["git", "add", "-A"], git + ["commit", "-qm", "init"]):
        subprocess.run(c, cwd=work, check=True, env=env)
    if task == "t4":
        subprocess.run(["git", "worktree", "add", "-q", "-b", "backoff", ".worktrees/backoff"], cwd=work, check=True, env=env)
        f = work / ".worktrees/backoff/src/remote.rs"
        old = f.read_text()
        assert old.count("INITIAL_BACKOFF_MS: u64 = 500") == 1
        f.write_text(old.replace("INITIAL_BACKOFF_MS: u64 = 500", "INITIAL_BACKOFF_MS: u64 = 250"))
        subprocess.run(git + ["commit", "-qam", "fix(remote): the first wait is 250 ms"], cwd=f.parent.parent, check=True, env=env)
    srv = {"command": BIN.format(arm=arm), "args": ["start"],
           "env": {"XDG_STATE_HOME": str(out / "state"), "LIBRARIAN_DB": str(out / "librarian.db"),
                   "CODESCOUT_QDRANT_COLLECTION_PREFIX": f"ablaw1_{os.getpid()}_{arm}_{task}_{i}_"}}
    (out / "mcp.json").write_text(json.dumps({"mcpServers": {"codescout": srv}}))
    if a.upfront:
        env["ENABLE_TOOL_SEARCH"] = "false"  # every tool is in the context from the start, as the core tools are in a real session
    cmd = ["claude", "-p", (SHELL_START if a.shell_start else "") + TASKS[task], "--model", a.model, "--output-format", "stream-json", "--verbose",
           "--setting-sources", "", "--strict-mcp-config", "--mcp-config", str(out / "mcp.json"),
           "--permission-mode", "bypassPermissions", "--max-budget-usd", "2", "--disallowedTools", NATIVE]
    if a.context == "field":
        cmd += ["--append-system-prompt", (HERE / "field_context.txt").read_text()]
    t = time.time()
    with open(out / "stream.jsonl.part", "w") as f, open(out / "stderr.txt", "w") as e:
        try:
            rc = subprocess.run(cmd, cwd=work, env=env, stdin=subprocess.DEVNULL, stdout=f, stderr=e, timeout=600).returncode
        except subprocess.TimeoutExpired:
            rc = "timeout"
    os.rename(out / "stream.jsonl.part", out / "stream.jsonl")
    (out / "diff.patch").write_text(subprocess.run(["git", "diff"], cwd=work, capture_output=True, text=True, env=env).stdout)
    cost = 0.0
    for line in open(out / "stream.jsonl"):
        if '"type":"result"' in line:
            cost = json.loads(line).get("total_cost_usd", 0.0)
    return out.name, rc, round(cost, 3), round(time.time() - t)


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--tag", required=True)
    p.add_argument("--runs", type=int, required=True)
    p.add_argument("--arms", default="law,nolaw")
    p.add_argument("--tasks", default="t1,t2,t3")
    p.add_argument("--upfront", action="store_true", help="load all tools at the start, with no ToolSearch step")
    p.add_argument("--shell-start", action="store_true", help="the prompt asks for the git state first, as most real sessions begin in the shell")
    p.add_argument("--context", choices=["clean", "field"], required=True, help="field: both arms also get field_context.txt (auto-mode text, session-start rules)")
    p.add_argument("--jobs", type=int, default=3)
    p.add_argument("--model", default="claude-opus-5-6")
    p.add_argument("--cap", type=float, default=25.0, help="stop starting runs when the sum of the costs passes this")
    a = p.parse_args()
    cells = [(m, t, i) for i in range(a.runs) for t in a.tasks.split(",") for m in a.arms.split(",")]
    random.Random(7).shuffle(cells)
    spent = 0.0
    with cf.ThreadPoolExecutor(a.jobs) as ex:
        it, live = iter(cells), set()
        while True:
            while len(live) < a.jobs and spent < a.cap:
                c = next(it, None)
                if c is None:
                    break
                live.add(ex.submit(one, *c, a))
            if not live:
                break
            done, live = cf.wait(live, return_when=cf.FIRST_COMPLETED)
            for d in done:
                r = d.result()
                spent += r[2]
                print(*r, f"sum={spent:.2f}", flush=True)
