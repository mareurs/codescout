#!/usr/bin/env python3
"""Wall time of `codescout doc ...` and `codescout call doc ...` processes on the derived index
and on the old catalog.

Usage:
  probe-cli-derived-timing.py --binary PATH --key KEY [--source REPO] [--workdir DIR]
                              [-n N] [--cold-n N] [--edit-file REL] [--keep] [--json]

It clones `--source` (default: the repository this script is in) twice into `--workdir`
(default `/dev/shm/cli-derived-timing`; a tmpfs, so the disk is out of the figures):
`tip`, which has opted in to the derived index (it keeps the `.gitignore` line
`/.codescout/derived.db*`), and `plain`, which has not (the line is removed and committed), so
the CLI reads the old catalog there. Then it runs each command as a fresh process and times it
from spawn to exit with `time.perf_counter()`.

WHAT EACH ROW LITERALLY COUNTS (seconds from `subprocess.run` start to its return):
  current index  the derived index was built and no file changed since: the cost of the read.
  after one edit one line appended to `--edit-file` (working tree, uncommitted) right before
                 the process: the cost of the read plus the refresh that sees that edit.
  cold           `.codescout/derived.db*` deleted right before the process: the cost of the read
                 plus the build of the whole index (history walk and working tree).
  old catalog    `plain`, with five documents made by `codescout doc create`.
  box sequence   three `codescout call doc` processes in a row: create, then find, then update
                 by key (by id on the old catalog). The find refreshes after the create's file;
                 the update runs on a refreshed index. The total is the sum of the three.
  concurrent cold  2 and then 5 `doc find` processes started together on `tip` with no
                 `derived.db`: the wall time until the last one ended, and how many of the
                 processes exited non-zero (every cold process builds the whole index itself,
                 then waits for the write lock; one that waits longer than the 5 s busy timeout
                 exits 1 with `database is locked`).

BLIND SPOTS. Each is a reason a figure here is a floor, not a forecast:
  * Warm cache: the clones were just written and the index files just read. A cold page cache
    is not measured (it needs root to drop caches).
  * No other load: the timed rows run one process at a time, and the concurrent rows run only
    their own 2 or 5 processes together. A hook run under the load of a gate or a build is
    slower, and the first build in particular reads every commit.
  * This repository's shape: ~10,500 commits and ~6,800 tracked files at 2026-11-19. A larger
    history makes the cold row larger; the other rows scale with the files that changed.
  * The old catalog holds five rows, not the thousands a long-lived machine catalog has. Its
    read cost depends little on that, but this probe does not show it.
  * One edit of one small file. A refresh after a `git checkout` or a rebase walks more.
  * The binary decides: pass a release build. This script was run on a release build only,
    and none of its rows has a dev-build (opt-level 0) figure. The dev-build failure counts of
    the concurrent cold rows in the bug file (N=3: 0 of 3 runs failed; N=5: 2 of 5 processes
    failed in each of 3 runs) were measured before this script held those rows, with scratch
    scripts that are not committed; they are not output of this script.
  * Qdrant is pointed at a closed port and no embedder is configured, so a call that waits for
    either is not shown.

The script EDITS the clones, never the source, and removes both clones when it ends unless
`--keep` is given. It exits 1 when a timed process fails (the concurrent rows count failures
instead).
"""
import argparse
import json
import os
import shutil
import statistics
import subprocess
import sys
import time

OPT_IN_LINE = "/.codescout/derived.db*"
# The longest a concurrent process may run before the probe kills them all and gives up. A cold
# build takes 5 to 11 s here; this is a bound on a hang, not a figure.
PROCESS_TIMEOUT_S = 300


def env_for(workdir, name):
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith(("CODESCOUT_EMBED", "LIBRARIAN_EMBED", "CODESCOUT_MODEL", "CODESCOUT_QUERY", "EMBED_API"))
    }
    env.update(
        TMPDIR=os.path.dirname(workdir.rstrip("/")) or "/tmp",
        LIBRARIAN_DB=f"{workdir}/{name}-cat.db",
        LIBRARIAN_WORKSPACE=f"{workdir}/ws.toml",
        CODESCOUT_ENV_FILE=f"{workdir}/none.env",
        CODESCOUT_QDRANT_URL="http://127.0.0.1:1",
    )
    return env


class Probe:
    def __init__(self, a):
        self.a = a
        self.work = a.workdir
        self.rows = []

    def run(self, name, args):
        repo = f"{self.work}/{name}"
        t = time.perf_counter()
        p = subprocess.run([self.a.binary, *args], cwd=repo, env=env_for(self.work, name), capture_output=True, text=True)
        dt = time.perf_counter() - t
        if p.returncode != 0:
            sys.exit(f"FAILED rc={p.returncode}: codescout {' '.join(args)} in {repo}\n{p.stdout}\n{p.stderr}")
        return dt, p.stdout

    def drop_index(self, name):
        for suffix in ("", "-wal", "-shm", "-journal"):
            try:
                os.remove(f"{self.work}/{name}/.codescout/derived.db{suffix}")
            except FileNotFoundError:
                pass

    def edit(self, name, tag):
        with open(f"{self.work}/{name}/{self.a.edit_file}", "a") as f:
            f.write(f"\n<!-- timing edit {tag} -->\n")

    def restore(self, name):
        subprocess.run(["git", "checkout", "--", self.a.edit_file], cwd=f"{self.work}/{name}", check=True)

    def row(self, label, xs):
        xs = sorted(xs)
        print(f"{label:56s} n={len(xs):2d} min={xs[0]:7.3f}s median={statistics.median(xs):7.3f}s max={xs[-1]:7.3f}s")
        self.rows.append({"label": label, "n": len(xs), "min": xs[0], "median": statistics.median(xs), "max": xs[-1], "all": xs})

    def prepare(self):
        shutil.rmtree(self.work, ignore_errors=True)
        os.makedirs(self.work)
        open(f"{self.work}/ws.toml", "w").close()
        git = ["git", "-c", "user.name=T", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"]
        subprocess.run(["git", "clone", "--quiet", self.a.source, f"{self.work}/tip"], check=True)
        subprocess.run(["git", "clone", "--quiet", f"{self.work}/tip", f"{self.work}/plain"], check=True)
        gi = f"{self.work}/plain/.gitignore"
        text = open(gi).read()
        if OPT_IN_LINE not in text.splitlines():
            sys.exit(f"{self.a.source}: its .gitignore has no line {OPT_IN_LINE}, so it has not opted in")
        open(gi, "w").write("".join(l + "\n" for l in text.splitlines() if l != OPT_IN_LINE))
        subprocess.run([*git, "commit", "-q", "-am", "plain: not opted in"], cwd=f"{self.work}/plain", check=True)

    def derived(self):
        n, cold_n, key = self.a.n, self.a.cold_n, self.a.key
        get = ["doc", "get", key, "--json"]
        find = ["doc", "find", "--limit", "5", "--json"]
        self.drop_index("tip")
        self.run("tip", find)  # build once
        self.row("derived: doc get <key>        current index", [self.run("tip", get)[0] for _ in range(n)])
        self.row("derived: doc find --limit 5   current index", [self.run("tip", find)[0] for _ in range(n)])
        for label, args in (("doc get <key>      ", get), ("doc find --limit 5", find)):
            xs = []
            for i in range(n):
                self.edit("tip", f"{label.strip()}-{i}")
                xs.append(self.run("tip", args)[0])
            self.row(f"derived: {label}   after one edit", xs)
        for label, args in (("doc get <key>      ", get), ("doc find --limit 5", find)):
            xs = []
            for _ in range(cold_n):
                self.drop_index("tip")
                xs.append(self.run("tip", args)[0])
            self.row(f"derived: {label}   cold (no derived.db)", xs)
        self.restore("tip")

    def old(self):
        n = self.a.n
        ids = []
        for i in range(5):
            _, out = self.run("plain", ["doc", "create", "--kind", "note", "--title", f"t-{i}", "--rel-path", f"docs/timing/old-{i}.md", "--body", "b", "--json"])
            ids.append(json.loads(out)["id"])
        get = ["doc", "get", ids[0], "--json"]
        find = ["doc", "find", "--limit", "5", "--json"]
        self.row("old: doc get <id>             (5 rows)", [self.run("plain", get)[0] for _ in range(n)])
        self.row("old: doc find --limit 5       (5 rows)", [self.run("plain", find)[0] for _ in range(n)])
        for label, args in (("doc get <id>       ", get), ("doc find --limit 5", find)):
            xs = []
            for i in range(n):
                self.edit("plain", f"{label.strip()}-{i}")
                xs.append(self.run("plain", args)[0])
            self.row(f"old: {label}   after one edit", xs)
        self.restore("plain")

    def concurrent_cold(self, n):
        """`n` processes start together on `tip` with no `derived.db`. Each builds the index on its
        own and then asks for the write lock; a process that waits for it longer than the 5 s
        busy timeout exits 1 with `database is locked`. Reports the wall time until the last
        process ended and how many of the processes failed."""
        walls, failed, total = [], 0, 0
        for _ in range(self.a.cold_n):
            self.drop_index("tip")
            t0 = time.perf_counter()
            procs = [
                subprocess.Popen(
                    [self.a.binary, "doc", "find", "--limit", "5", "--json"],
                    cwd=f"{self.work}/tip",
                    env=env_for(self.work, f"conc{i}"),
                    stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE,
                    text=True,
                )
                for i in range(n)
            ]
            for p in procs:
                try:
                    p.communicate(timeout=PROCESS_TIMEOUT_S)
                except subprocess.TimeoutExpired:
                    for q in procs:
                        q.kill()
                    for q in procs:
                        q.communicate()
                    sys.exit(f"a concurrent `doc find` did not end within {PROCESS_TIMEOUT_S} s")
            walls.append(time.perf_counter() - t0)
            failed += sum(1 for p in procs if p.returncode != 0)
            total += n
        self.row(f"derived: {n} concurrent cold `doc find` (wall of the last)", walls)
        print(f"    processes that failed: {failed} of {total}")
        self.rows[-1]["failed"] = failed
        self.rows[-1]["processes"] = total

    def cleanup(self):
        if not self.a.keep:
            shutil.rmtree(self.work, ignore_errors=True)


    def box(self):
        n = self.a.n

        def call(name, action):
            return self.run(name, ["call", "doc", json.dumps(action)])

        for name, label in (("tip", "derived"), ("plain", "old")):
            rows = []
            for i in range(n):
                k = f"box-{label}-{i}"
                t1, out = call(name, {"action": "create", "kind": "note", "title": k, "rel_path": f"docs/timing/{k}.md", "body": "b"})
                target = k if name == "tip" else json.loads(out)["id"]
                t2, _ = call(name, {"action": "find", "filter": {"kind": {"eq": "note"}}, "limit": 5})
                t3, _ = call(name, {"action": "update", "id": target, "patch": {"status": "done"}})
                rows.append((t1, t2, t3))
            self.row(f"{label}: box create (call doc)", [r[0] for r in rows])
            self.row(f"{label}: box find   (after the create)", [r[1] for r in rows])
            self.row(f"{label}: box update (after the find)", [r[2] for r in rows])
            self.row(f"{label}: box sequence total (3 processes)", [sum(r) for r in rows])


def _repo_root() -> str:
    """The repository root: $CODESCOUT_PROJECT (`codescout py` sets it), else the git toplevel of
    the working directory, else the working directory. It does not depend on where this file is."""
    env = os.environ.get("CODESCOUT_PROJECT")
    if env:
        return env
    out = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True)
    return out.stdout.strip() if out.returncode == 0 and out.stdout.strip() else os.getcwd()



def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0], formatter_class=argparse.RawDescriptionHelpFormatter, epilog=__doc__)
    ap.add_argument("--binary", required=True, help="the codescout binary to time (a release build)")
    ap.add_argument("--key", required=True, help="the key of a document of the source repository, for `doc get`")
    ap.add_argument("--source", default=_repo_root(), help="the repository to clone (default: this one)")
    ap.add_argument("--workdir", default="/dev/shm/cli-derived-timing", help="where the two clones go; emptied first")
    ap.add_argument("-n", type=int, default=7, help="runs per warm row (default 7)")
    ap.add_argument("--cold-n", type=int, default=5, help="runs per cold row (default 5)")
    ap.add_argument("--edit-file", default="docs/ROADMAP.md", help="a tracked file of the source to append a line to")
    ap.add_argument("--json", action="store_true", help="print the rows as JSON at the end")
    ap.add_argument("--keep", action="store_true", help="keep the two clones (each holds a 180 MB index in RAM on a tmpfs)")
    a = ap.parse_args()
    p = Probe(a)
    try:
        p.prepare()
        p.derived()
        p.old()
        p.box()
        for n in (2, 5):
            p.concurrent_cold(n)
        if a.json:
            print(json.dumps(p.rows, indent=1))
    finally:
        p.cleanup()


if __name__ == "__main__":
    main()
