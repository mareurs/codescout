#!/usr/bin/env python3
"""attribute-red.py — when a build red names a file, say WHOSE uncommitted file it is.

WHY THIS EXISTS
---------------
On a shared checkout, uncommitted WIP that does not compile reds both test lanes for
every session in the tree. The reader sees a compile error in a file they never touched
and has no channel to the author, so routing goes by proximity — which is anti-evidence
when three sessions touched the tree in an hour. Measured 2026-09-08: the identifier was
sitting in a bug file's `claimed_by` twenty minutes before the red and still went unread.
Full record: docs/issues/2026-09-08-a-claimed-bug-file-names-the-author-of-the-wip-that-reds-the-build.md
(option 3, `IC-10`'s `H`-target).

TWO-STAGE BY CONSTRUCTION, because the resolution is not cheap
--------------------------------------------------------------
Measured 2026-09-08 on this machine: the transcript scan costs **7.0 s** and does not
cache (two consecutive runs, 6.98 s / 7.02 s — the bug file recorded 5.0 s, so the cost
has grown with the corpus; re-derive it rather than citing either number). `git status
--porcelain` costs **0.01 s**. So the cheap question is asked first and the expensive one
only when it can pay:

    1. is anything dirty at all?                        0.01 s  — usually stops here
    2. does the red name one of those dirty paths?      free    — pure text
    3. only then: who wrote it, and can they be asked?  7.0 s

A red that names no dirty file is silent. That is the common case and it must stay free.

WHAT IT REFUSES TO DO
---------------------
`UNKNOWN` is never rendered as "not theirs" or "yours". A write this tool's heuristics
miss is indistinguishable from no write at all, so absence is a statement about coverage.
This is the same refusal `file-provenance.py` makes, and it matters more here: this output
is read at a moment when someone is looking for somebody to blame.

REACHABILITY CEILING — READ THIS BEFORE TRUSTING SILENCE
--------------------------------------------------------
Wired into `run_command`'s failure path. **Native `Bash` bypasses `run_command`
entirely**, so a session that runs its gate through `Bash` gets no hint and cannot tell
that from "nothing to report". An alarm nothing reaches is exactly as informative as no
alarm (CLAUDE.md § Testing Discipline). The ceiling is named here, at the site, and in
`docs/PROBES.md` — closing it means a PostToolUse hook in codescout-companion, which is
cross-repo and inert until its version bumps in all three profiles.

USAGE
    cargo test 2>&1 | ./bundled/attribute-red.py          # reads the red from stdin
    ./bundled/attribute-red.py --paths src/foo.rs         # or name the paths directly
    ./bundled/attribute-red.py --explain                  # why it stayed silent
"""
from __future__ import annotations

import importlib.util
import json
import os
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent


def _load_provenance():
    """Import file-provenance.py as a module.

    Imported rather than shelled out: a subprocess would re-run the 7 s transcript scan
    and re-read every registry, and the two tools must agree about liveness by sharing
    the code rather than by both being careful.

    A failure is returned, not swallowed: `(None, "<why>")`. The caller turns it into a
    notice on STDOUT, because stdout is the only stream `run_command` keeps.
    """
    path = HERE / "file-provenance.py"
    spec = importlib.util.spec_from_file_location("_fp", path)
    if spec is None or spec.loader is None:
        return None, f"no import spec for {path}"
    mod = importlib.util.module_from_spec(spec)
    try:
        spec.loader.exec_module(mod)
    except Exception as exc:
        return None, f"{type(exc).__name__}: {exc}"
    return mod, ""


# Where a toolchain names a file in a failure. Deliberately NOT a bare path-shaped-token
# matcher: this text also contains the command line, the crate graph and any prose the
# test printed, and a token that merely APPEARS is not a token the red is about.
DIAGNOSTIC_PATH = [
    re.compile(r"^\s*-->\s+([^\s:]+):\d+:\d+", re.M),          # rustc span
    re.compile(r"panicked at '?([^\s:']+\.rs):\d+", re.M),      # panic site
    re.compile(r"panicked at ([^\s:]+\.rs):\d+", re.M),
    re.compile(r"^error(?:\[[^\]]+\])?:.*?\b([\w./\\-]+\.rs)\b", re.M),
    re.compile(r"^\s*Error:\s+([\w./\\-]+\.(?:rs|py|sh|md))\b", re.M),
]


def named_paths(text: str) -> list[str]:
    """Paths a failure text points AT, in first-seen order."""
    seen, out = set(), []
    for pat in DIAGNOSTIC_PATH:
        for m in pat.finditer(text):
            p = m.group(1).replace("\\", "/")
            if p not in seen:
                seen.add(p)
                out.append(p)
    return out


def dirty_paths(root: Path) -> set[str]:
    """Repo-relative paths with uncommitted content — index OR worktree.

    Both columns, deliberately. A peer mid-`git add` shows ` M` in one and `M ` in the
    other within the same second, and the question "is this file uncommitted right now"
    does not care which side of the index it is on.
    """
    try:
        out = subprocess.run(["git", "-C", str(root), "status", "--porcelain"],
                             capture_output=True, encoding="utf-8", timeout=20)
    except (OSError, subprocess.SubprocessError):
        return set()
    paths = set()
    for line in out.stdout.splitlines():
        if len(line) < 4:
            continue
        p = line[3:]
        if " -> " in p:          # rename: the destination is the live path
            p = p.split(" -> ", 1)[1]
        paths.add(p.strip().strip('"'))
    return paths


def active_mutations(root: Path) -> list[dict]:
    """Deliberate mutations currently armed in THIS tree, per their own markers.

    Written by `scripts/mutation-probe.sh` at arm time, removed by it on revert.
    A marker whose pid is gone is ignored rather than reported: a session that
    died mid-probe leaves a file behind, and reporting it would tell a reader a
    mutation is live when the EXIT trap had already restored the bytes. Same
    liveness shape `doctor`'s `claim_liveness` uses on a taken bug.
    """
    out = []
    d = root / ".codescout" / "mutations"
    if not d.is_dir():
        return out
    for f in sorted(d.glob("*.json")):
        try:
            m = json.loads(f.read_text(encoding="utf-8"))
        except Exception:
            continue                      # a half-written marker is not evidence
        pid = m.get("pid")
        if isinstance(pid, int) and not Path(f"/proc/{pid}").exists():
            continue
        # An isolated probe mutates its own worktree, so nothing a reader of THIS
        # tree sees can come from it. Reporting it would be noise, and noise is
        # how an advisory earns being switched off.
        if m.get("mode") != "shared":
            continue
        out.append(m)
    return out


def mutation_notes(root: Path, hits: list[str]) -> list[str]:
    """Label a red the reader was going to see anyway. Ask for nothing.

    Deliberately NOT phrased as "stand down". The prescribed-response version of
    this notice removes the observer whose build log would have resolved the
    arming session's own anomaly — `observer-blindness:OB-23`, measured across two
    announced windows. The reader's build is wanted. All this buys them is that
    they can stop bisecting for a cause that is about to revert itself.
    """
    marked = [m for m in active_mutations(root) if m.get("file") in hits]
    if not marked:
        return []
    lines = ["", "  A DELIBERATE mutation is armed in one of these files right now:"]
    for m in marked:
        lines.append(f"      {m.get('file')}  armed {m.get('armed_at')} "
                     f"by {m.get('session_id', '?')}")
    lines.append("      So this red may be evidence someone is collecting, not a defect.")
    lines.append("      Nothing is asked of you: your build and its log are wanted, not stood")
    lines.append("      down. This only saves you bisecting for a cause about to revert.")
    return lines

# Slack under the per-path window floor when choosing which history files to read. A history
# file's mtime is the newest thing in it, so a file last written before the floor cannot hold
# an in-window record; the margin absorbs clock skew and a commit time taken from another
# machine's clock. Too small a margin drops a file that matters, too large only reads more.
SCAN_MARGIN_SECONDS = 24 * 60 * 60


def scan_floor(fp, commits: dict) -> float | None:
    """Epoch seconds before which no history file can matter, or None to read them all.

    `commits` maps each hit path to the time it was last committed (an ISO string, or None
    when git has no commit for it). `main` drops every record older than its path's last
    commit, so the oldest of those times bounds what the scan can use. One path with no
    commit (a new, untracked file) has an unbounded window: read everything, which is the
    answer this engine gave before the floor existed. A time that does not parse does the
    same, so the cut can only ever be skipped, never wrongly applied.
    """
    if not commits or any(c is None for c in commits.values()):
        return None
    from datetime import datetime
    try:
        oldest = min(datetime.fromisoformat(fp._key(c)).timestamp() for c in commits.values())
    except ValueError:
        return None
    return oldest - SCAN_MARGIN_SECONDS

def main(argv: list[str]) -> int:
    explain = "--explain" in argv
    explicit: list[str] = []
    if "--paths" in argv:
        explicit = [a for a in argv[argv.index("--paths") + 1:] if not a.startswith("-")]

    fp, why = _load_provenance()
    if fp is None:
        # STDOUT, and not only under --explain: this is a tooling failure, and a red that
        # carries no author line must not be readable as "nothing to attribute". Stdout is
        # the one stream the Rust caller keeps (it discards stderr).
        # docs/issues/archive/2026-10-14-a-failure-of-the-red-attribution-helper-is-discarded-twice-and-reads-as-nothing-to-say.md
        print("[codescout] red attribution is unavailable: file-provenance.py could not be "
              f"imported ({why}). This is a tooling failure, NOT evidence that the red is "
              "nobody's.")
        return 0

    root = fp.repo_root()

    # --- stage 1: 0.01 s. Usually stops here. -------------------------------------
    dirty = dirty_paths(root)
    if not dirty:
        if explain:
            print("attribute-red: working tree is clean, so no uncommitted state can be "
                  "behind this red.", file=sys.stderr)
        return 0

    # --- stage 2: free. Pure text against the dirty set. --------------------------
    if explicit:
        candidates = [fp.normalize(p, root) or p for p in explicit]
    else:
        text = "" if sys.stdin.isatty() else sys.stdin.read()
        candidates = [fp.normalize(p, root) or p for p in named_paths(text)]
    hits = [p for p in dict.fromkeys(candidates) if p in dirty]
    if not hits:
        if explain:
            print(f"attribute-red: the red names no dirty path "
                  f"({len(dirty)} dirty, {len(candidates)} named). Silent by design — "
                  f"this says nothing about whether the red is yours.", file=sys.stderr)
        return 0

    # --- stage 3: 7.0 s, and only now. --------------------------------------------
    # The last commit of each hit is read once here: it bounds the scan below (history files
    # older than the oldest one cannot matter) and is the window floor in the loop further down.
    commits = {rel: fp.last_commit_time(rel, root) for rel in hits}
    owners = fp.scan(root, scan_floor(fp, commits))
    native_live, unreadable = fp.live_sessions()
    # `scan()` returns owners as PRINCIPALS — `claude-code:<id>`, `codex:<id>` — since
    # eed25579, so the identity compared against them and the liveness map they are
    # looked up in must be in that same form. This used to hold the raw
    # `CLAUDE_CODE_SESSION_ID` and raw registry keys: `w != me` was then true for every
    # owner, a session's own uncommitted write was named as a peer's, and no peer was
    # ever marked live. `file-provenance.py`'s own `main()` does exactly these two
    # lines; resolving through `resolve_context` is also what gives a Codex session
    # an identity here at all.
    # docs/issues/archive/2026-10-13-attribute-red-compares-a-raw-session-id-with-qualified-owners-so-your-own-write-reads-as-a-peers.md
    live = {fp.principal_key("claude-code", sid): rows for sid, rows in native_live.items()}
    resolution = fp.resolve_context(root, os.environ)
    me = (fp.principal_key(resolution.context.harness, resolution.context.session_id)
          if resolution.state == "available" else "")

    lines, foreign_any = [], False
    for rel in hits:
        # THE WINDOW, and it is not optional here. `scan()` returns a path's LIFETIME
        # authors; the question at a red is who made the UNCOMMITTED delta. Skipping it
        # names everyone who ever touched the file — measured while building this: a bug
        # file this session had just edited attributed to two peers who wrote it days
        # ago, and neither to the actual editor. That is the worst possible failure for
        # a tool read at the moment someone is looking for a party to blame, so the
        # floor is derived per path exactly as file-provenance's own main() does.
        lc = commits[rel]
        floor = fp._key(lc) if lc else None
        records = owners.get(rel, [])
        in_window, undated = [], []
        for w, when in records:
            if when is None:
                undated.append(w)          # unplaceable: kept, and marked below
            elif floor is None or fp._key(when) >= floor:
                in_window.append(w)
        who = sorted(set(in_window) | set(undated))
        if not who:
            lines.append(f"  {rel}")
            lines.append("      no session on record wrote this since it was last "
                         "committed. That is a statement about")
            lines.append("      COVERAGE, not ownership — a Bash write the heuristic "
                         "misses looks identical.")
            continue
        peers = [w for w in who if w != me]
        if not peers:
            lines.append(f"  {rel}")
            lines.append(f"      written by THIS session ({fp.short_principal(me)}) — your own "
                         f"uncommitted work, so this red is likely yours.")
            continue
        foreign_any = True
        lines.append(f"  {rel}")
        for w in peers:
            mark = "  [undated — could not be placed in the window]" if (
                w in undated and w not in in_window) else ""
            suffix, extra = fp.owner_contact(w, live, " " * 8)
            lines.append(f"      written by {w}{mark}{suffix}")
            lines.extend(extra)

    mut_lines = mutation_notes(root, hits)
    if not lines and not mut_lines:
        return 0
    print("\n[codescout] this failure names files with UNCOMMITTED changes:\n")
    print("\n".join(lines))
    if foreign_any:
        print("\n  Another session is holding at least one of these. Ask before editing, "
              "reverting\n  or formatting it — and do not attribute the red to them until "
              "they confirm: this\n  names who WROTE the file, never who broke the build.")
    if mut_lines:
        print("\n".join(mut_lines))
    print("\n  Scope: uncommitted state only, from Claude transcripts across every "
          "discovered\n  profile. Native `Bash` bypasses run_command, so a peer working "
          "through Bash can be\n  invisible here — silence is not 'nobody'.")
    # The sentence above already tells the reader silence is not 'nobody'. This names a
    # case where that is not a caveat but a KNOWN instance: a session is running whose
    # row could not be read, so it cannot appear in any attribution above, and a red
    # is exactly the moment someone is looking for a party to blame.
    if unreadable:
        where = ", ".join(f"pid {u['pid']} ({u['profile']})" for u in unreadable)
        print(f"  And here it is not hypothetical: {len(unreadable)} unreadable "
              f"registry row(s) for LIVE pid(s): {where}.\n  A session is running "
              f"there whose identity could not be read — resolve it by hand before "
              f"attributing this red.")
    return 0


if __name__ == "__main__":
    for _stream in (sys.stdin, sys.stdout, sys.stderr):  # the server writes and reads UTF-8, and the locale of Windows is not
        if _stream is not None:
            _stream.reconfigure(encoding="utf-8", errors=_stream.errors)
    sys.exit(main(sys.argv[1:]))
