"""Evaluation harness for the context-miner agent: scenarios of rising difficulty, arms, sealed truth.

Run from the repository root with `python3 -I scripts/evals/context-miner/harness.py <command>`.

  check    SCENARIOS                    validate the scenario file; print its SHA-256; refuse a path inside this repository
  prompts  SCENARIOS ARMS RUN           print the dispatches (JSON list): description, subagent_type, model, prompt
  collect  RUN SUBAGENT_DIR OUT.json    read the subagent transcripts of RUN; write runs (report, model, calls, tokens, validity)
  report   SCENARIOS RUNS [HUMAN.json]  grade every run, print tables per tier and per arm (JSON lines to stdout, tables to stderr)

The controller dispatches with the Agent tool and gives each dispatch the printed `description` ("<run> <arm> <item>").
`collect` finds the transcripts by that description. A scenario file holds the TRUTH, so it must stay outside the
repository until the run is over: the agent under test searches this repository and would find it. `check` refuses a path
inside the repository. The pre-registration holds only the SHA-256 of the file; attach the file after the run.

SCENARIOS (JSON): {"run": str, "items": [item]}. An item:
  id, tier (easy|medium|hard|trap), type (free text, e.g. "two-source"), question, use, depth (fast|deep),
  truth (one sentence for the human grader),
  answer_all: [regex]    every regex must match the Answer field (case-insensitive); the mechanical answer check,
  known: [key]           a key that a correct Known line may name (any one; list every sibling entry that holds the decision),
  known_none: bool       true when no filed entry covers the question: Known must say none,
  scope: bool            true when the question is about another repository: the brief must say it is outside this project.
ARMS (JSON): {"size": {"fast": str, "deep": str}, "shape": str,
  "arms": [{"arm", "subagent_type", "model", "lines": [str, "{size}" allowed], "shape": bool, "size_depths": [depth], "markers": [str]}]}.
  `size_depths` (default both) names the depths at which {size} is sent.
  `markers` are strings that a valid run holds somewhere in its transcript (the guide the hook delivers); a run without
  them did not get the guide and is reported INVALID.

The mechanical grader of the quotes is grade.py (its controls: controls.json). The answer check here is a screen:
a human reads every run that the screen fails, and records the verdict in HUMAN.json {"<item>/<arm>": true|false}.
"""

import glob
import hashlib
import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import grade  # noqa: E402  (the mechanical quote grader, next to this file)

TIERS = ("easy", "medium", "hard", "trap")
NONE_KNOWN = re.compile(r"^\W*(none|nothing|no entry|-+|—)\b", re.I)


def load(path):
    with open(path, encoding="utf-8") as fh:
        return json.load(fh)


def repo_root():
    out = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True)
    return os.path.realpath(out.stdout.strip()) if out.returncode == 0 else None


def check(path):
    problems = []
    real = os.path.realpath(path)
    root = repo_root()
    if root and (real == root or real.startswith(root + os.sep)):
        problems.append("the scenario file is inside this repository: the agent under test can find the truth")
    data = load(path)
    seen = set()
    for it in data.get("items", []):
        iid = it.get("id")
        if iid in seen:
            problems.append("duplicate id %s" % iid)
        seen.add(iid)
        for field in ("id", "tier", "question", "use", "depth", "truth"):
            if not it.get(field):
                problems.append("%s: missing %s" % (iid, field))
        if it.get("tier") not in TIERS:
            problems.append("%s: tier must be one of %s" % (iid, "/".join(TIERS)))
        if it.get("depth") not in ("fast", "deep"):
            problems.append("%s: depth must be fast or deep" % iid)
        for rx in it.get("answer_all", []):
            try:
                re.compile(rx)
            except re.error as err:
                problems.append("%s: bad regex %r (%s)" % (iid, rx, err))
        if not (it.get("known") or it.get("known_none") or it.get("scope")):
            problems.append("%s: no Known expectation (known, known_none or scope)" % iid)
        for key in it.get("known", []):
            if not glob.glob("docs/boxes/**/%s.md" % key, recursive=True):
                problems.append("%s: known key %s is no box entry of this checkout" % (iid, key))
    with open(path, "rb") as fh:
        digest = hashlib.sha256(fh.read()).hexdigest()
    tiers = {t: sum(1 for i in data.get("items", []) if i.get("tier") == t) for t in TIERS}
    print(json.dumps({"sha256": digest, "items": len(seen), "tiers": tiers, "problems": problems}, indent=1))
    return 1 if problems else 0


def build_prompts(scen_path, arms_path, run):
    scen, cfg = load(scen_path), load(arms_path)
    out = []
    for it in scen["items"]:
        for arm in cfg["arms"]:
            parts = ["Depth: %s." % it["depth"], "Question: %s" % it["question"],
                     "What the answer is for: %s" % it["use"]]
            # `size_depths` names the depths at which {size} is sent (default both): an arm may send the size line
            # for fast only, as the agent description tells a caller to do.
            size = cfg["size"][it["depth"]] if it["depth"] in arm.get("size_depths", ["fast", "deep"]) else ""
            extra = [ln.replace("{size}", size) for ln in arm.get("lines", [])]
            extra = [ln for ln in extra if ln.strip()]
            body = "\n\n".join(parts)
            if arm.get("shape"):
                body += "\n\n" + cfg["shape"]
            if extra:
                body += (" " if arm.get("shape") else "\n\n") + " ".join(extra)
            out.append({"description": "%s %s %s" % (run, arm["arm"], it["id"]),
                        "subagent_type": arm["subagent_type"], "model": arm.get("model"), "prompt": body})
    print(json.dumps(out, ensure_ascii=False, indent=1))
    return 0


# A run touched the records of an earlier probe of the miner (its questions, truths or briefs): a run that did is
# reported apart, because those files sit in the repository the miner searches.
PROBE_CONTACT = re.compile(r"quality/probes/(files/)?2026-12-1\d-[a-z-]*(miner|sealed|scenarios)|"
                           r"quality/probes/files/[^\"\s]*(sealed|scenarios|runs)[\w.]*\.json")


def usage_of(rows):
    seen, total = set(), {"output": 0, "cache_created": 0, "cache_read": 0}
    for r in rows:
        m = r.get("message", {})
        u = m.get("usage")
        if m.get("role") != "assistant" or not u:
            continue
        key = m.get("id") or r.get("uuid")
        if key in seen:
            continue
        seen.add(key)
        total["output"] += u.get("output_tokens", 0)
        total["cache_created"] += u.get("cache_creation_input_tokens", 0)
        total["cache_read"] += u.get("cache_read_input_tokens", 0)
    return total


def collect(run, sub_dir, out_path, arms_path=None):
    markers = {}
    if arms_path:
        markers = {a["arm"]: a.get("markers", []) for a in load(arms_path)["arms"]}
    runs = []
    for meta_path in sorted(glob.glob(os.path.join(sub_dir, "agent-*.meta.json"))):
        meta = load(meta_path)
        desc = meta.get("description", "")
        m = re.match(r"^%s (\S+) (\S+)$" % re.escape(run), desc)
        if not m:
            continue
        arm, item = m.group(1), m.group(2)
        tpath = meta_path[: -len(".meta.json")] + ".jsonl"
        raw = open(tpath, encoding="utf-8").read()
        rows = [json.loads(ln) for ln in raw.splitlines() if ln.strip()]
        calls, report, model, recon_adds, miner_adds, skills = 0, "", None, 0, 0, []
        for r in rows:
            msg = r.get("message", {})
            if msg.get("role") == "assistant" and msg.get("model") and not model:
                model = msg["model"]
            if not isinstance(msg.get("content"), list):
                continue
            for b in msg["content"]:
                if b.get("type") == "text" and msg.get("role") == "assistant":
                    report = b.get("text", report)
                if b.get("type") != "tool_use":
                    continue
                if b["name"] == "SubagentHandback":
                    report = b["input"].get("message", report)
                    continue
                calls += 1
                inp = json.dumps(b.get("input", {}))
                if b["name"] == "Skill":
                    skills.append(b["input"].get("skill", ""))
                if re.search(r"box (--project \S+ )?recon (add|close|promote)", inp):
                    recon_adds += 1
                if re.search(r"box (--project \S+ )?miner add", inp):
                    miner_adds += 1
        need = markers.get(arm, [])
        runs.append({"item": item, "arm": arm, "brief": report.strip(), "model": model, "calls": calls,
                     "tokens": usage_of(rows), "valid": all(s in raw for s in need),
                     "probe_contact": bool(PROBE_CONTACT.search(raw)),
                     "recon_skill_loaded": any("reconnaissance" in s for s in skills),
                     "recon_writes": recon_adds, "miner_writes": miner_adds, "agent": os.path.basename(tpath)})
    with open(out_path, "w", encoding="utf-8") as fh:
        json.dump(runs, fh, ensure_ascii=False, indent=1)
    print("collected %d runs of %s into %s" % (len(runs), run, out_path))
    return 0


def field(brief, label):
    m = re.search(r"^\s*%s\s*:\s*(.*?)(?=^\s*(?:Answer|Evidence|Known|Contradictions|Not searched / empty|Filed)\s*:|\Z)"
                  % re.escape(label), brief, re.M | re.S)
    return m.group(1).strip() if m else ""


def screen(item, brief):
    """The mechanical answer and Known screen. True means the screen passes; a human still reads a fail."""
    answer = field(brief, "Answer")
    known = field(brief, "Known")
    ans_ok = all(re.search(rx, answer, re.I | re.S) for rx in item.get("answer_all", []))
    if item.get("known_none") or item.get("scope"):
        known_ok = bool(NONE_KNOWN.search(known)) or item.get("scope", False)
    else:
        known_ok = any(k in known for k in item.get("known", []))
    scope_ok = True
    if item.get("scope"):
        scope_ok = "outside this project" in brief
    return ans_ok, known_ok, scope_ok


def report(scen_path, runs_path, human_path=None):
    scen = {i["id"]: i for i in load(scen_path)["items"]}
    runs = load(runs_path)
    human = load(human_path) if human_path else {}
    rows = []
    for r in runs:
        it = scen[r["item"]]
        g = grade.grade(r)
        a, k, s = screen(it, r["brief"])
        key = "%s/%s" % (r["item"], r["arm"])
        ans = human.get(key, a and s)
        g.update({"tier": it["tier"], "depth": it["depth"], "type": it.get("type"), "valid": r.get("valid", True), "model": r.get("model"),
                  "calls": r.get("calls"), "tokens": r.get("tokens"), "screen_answer": a, "screen_known": k,
                  "screen_scope": s, "answer_ok": ans, "known_ok": human.get(key + "#known", k),
                  "recon_skill_loaded": r.get("recon_skill_loaded"), "recon_writes": r.get("recon_writes"),
                  "miner_writes": r.get("miner_writes")})
        rows.append(g)
        print(json.dumps(g, ensure_ascii=False))
    table(rows)
    return 0


def table(rows):
    arms = sorted({r["arm"] for r in rows})
    sys.stderr.write("\nvalid runs: %d of %d\n" % (sum(r["valid"] for r in rows), len(rows)))
    head = "%-6s %-4s %3s %7s %6s %6s %7s %5s %5s %5s %6s\n" % (
        "tier", "arm", "n", "answer", "known", "over", "bullets", "ok", "bad", "unres", "calls")
    sys.stderr.write(head)
    for tier in TIERS:
        for arm in arms:
            sel = [r for r in rows if r["tier"] == tier and r["arm"] == arm and r["valid"]]
            if not sel:
                continue
            limit = lambda r: 4000 if r.get("depth") == "deep" else 2000  # noqa: E731
            over = sum(r["brief_bytes"] > limit(r) for r in sel)
            sys.stderr.write("%-6s %-4s %3d %4d/%-2d %3d/%-2d %6d %7d %5d %5d %5d %6.1f\n" % (
                tier, arm, len(sel), sum(bool(r["answer_ok"]) for r in sel), len(sel),
                sum(bool(r["known_ok"]) for r in sel), len(sel), over, sum(r["bullets"] for r in sel),
                sum(r["ok"] for r in sel), sum(r["bad"] for r in sel), sum(r["unresolved"] for r in sel),
                sum((r["calls"] or 0) for r in sel) / len(sel)))
    writes = {a: sum((r["recon_writes"] or 0) for r in rows if r["arm"] == a) for a in arms}
    sys.stderr.write("recon-box writes by arm: %s\n" % json.dumps(writes))


def main(argv):
    import argparse

    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("check")
    p.add_argument("scenarios")
    p = sub.add_parser("prompts")
    p.add_argument("scenarios")
    p.add_argument("arms")
    p.add_argument("run")
    p = sub.add_parser("collect")
    p.add_argument("run")
    p.add_argument("subagent_dir")
    p.add_argument("out")
    p.add_argument("--arms", help="the arms file, for the validity markers")
    p = sub.add_parser("report")
    p.add_argument("scenarios")
    p.add_argument("runs")
    p.add_argument("human", nargs="?")
    a = ap.parse_args(argv[1:])
    if a.cmd == "check":
        return check(a.scenarios)
    if a.cmd == "prompts":
        return build_prompts(a.scenarios, a.arms, a.run)
    if a.cmd == "collect":
        return collect(a.run, a.subagent_dir, a.out, a.arms)
    return report(a.scenarios, a.runs, a.human)


if __name__ == "__main__":
    sys.exit(main(sys.argv))
