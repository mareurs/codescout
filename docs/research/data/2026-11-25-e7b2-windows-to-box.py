#!/usr/bin/env python3
"""E7b-2 Task 1: move the 37 params rows of windows-platform-support into the box `windows`.

Modes (the catalog is opened read-only, never written):
  table              one line per row: id, row status, box status, start of the summary
  apply [--only ID]  `codescout box windows add` once per row not yet present
  verify             every row against its entry file: status, fields, section text

Run from the repository root. Evidence of the move; see
docs/superpowers/plans/2026-11-25-artifact-identity-plan-e7b2-params-leave-the-store.md.
"""
import json, os, re, sqlite3, subprocess, sys
from pathlib import Path

CATALOG = os.path.expanduser("~/.local/share/librarian/catalog.db")
ARTIFACT = "52451519052d207c"
COLLECTION = "issues"
TRACKER = "docs/trackers/windows-platform-support.md"
BOX = "windows"
BOX_DIR = Path("docs/trackers/ledgers/windows")
# R2 of the plan: the one `deferred` row takes `open`; its reason stays in the body.
STATUS = {"fixed": "fixed", "mitigated": "mitigated", "open": "open", "deferred": "open"}
NO_FIX = "migrated from windows-platform-support; the fix is the ref and the summary of this entry"


def rows():
    con = sqlite3.connect(f"file:{CATALOG}?mode=ro", uri=True)
    raw = con.execute("select params from artifact_augmentation where artifact_id=?", (ARTIFACT,)).fetchone()[0]
    return json.loads(raw)[COLLECTION]


def git_head_text():
    # The file at HEAD: the same bytes `trackers` and the body-compare read.
    return subprocess.run(["git", "show", f"HEAD:{TRACKER}"], capture_output=True, text=True, check=True).stdout


def sections(text):
    """`### WIN-n — title` sections: token -> (title, text after the heading line)."""
    out = {}
    heads = list(re.finditer(r"^(#{1,3}) (.*)$", text, re.M))
    for i, m in enumerate(heads):
        h = re.match(r"(WIN-\d+) — (.*)$", m.group(2))
        if m.group(1) == "###" and h:
            end = heads[i + 1].start() if i + 1 < len(heads) else len(text)
            out[h.group(1)] = (h.group(2).strip(), text[m.end():end].strip("\n"))
    return out


def entry_of(row, secs):
    title_part, section = secs.get(row["id"], (None, ""))
    short = title_part or row["summary"][:90]
    lines = [
        f"**Old id:** {row['id']}",
        f"**Area:** {row.get('area', '')}",
        f"**Since:** {row.get('since', '')}",
        f"**Ref:** {row.get('ref', '')}",
        f"**Old status:** {row['status']}",
        f"**Summary:** {row['summary']}",
    ]
    body = "\n".join(lines) + ("\n\n" + section if section else "")
    status = STATUS[row["status"]]
    doc = {"title": f"{row['id']}: {short}", "kind": "bug", "status": status, "body": body}
    if status in ("fixed", "mitigated"):
        doc["fields"] = {"no_fix_commit": NO_FIX}
    return doc


def present():
    """Old ids already in the box, read from the entry files (a terminal entry is not live)."""
    found = {}
    for f in BOX_DIR.glob("*.md"):
        if f.name == "readme.md":
            continue
        m = re.search(r"^\*\*Old id:\*\* (WIN-\d+)", f.read_text(), re.M)
        if m:
            found[m.group(1)] = f
    return found


def main(argv):
    mode = argv[1] if len(argv) > 1 else "table"
    only = argv[argv.index("--only") + 1] if "--only" in argv else None
    rs, secs = rows(), sections(git_head_text())
    ids = [r["id"] for r in rs]
    assert len(ids) == len(set(ids)), "duplicate ids in params"
    if mode == "table":
        for r in rs:
            print(f"{r['id']:7} {r['status']:10} -> {STATUS[r['status']]:10} {'sec' if r['id'] in secs else 'NOSEC'} {r['summary'][:60]}")
        from collections import Counter
        print(Counter(STATUS[r["status"]] for r in rs), "rows:", len(rs), "sections:", len(secs))
        return 0
    if mode == "apply":
        have, written = present(), 0
        for r in rs:
            if only and r["id"] != only:
                continue
            if r["id"] in have:
                continue
            p = subprocess.run(["codescout", "box", BOX, "add", json.dumps(entry_of(r, secs))], capture_output=True, text=True)
            if p.returncode != 0:
                print(f"{r['id']}: add failed: {p.stdout.strip()} {p.stderr.strip()[-300:]}")
                return 1
            written += 1
        print(f"{written} written, {len(present())} present")
        return 0
    if mode == "verify":
        have, bad = present(), []
        for r in rs:
            f = have.get(r["id"])
            if f is None:
                bad.append(f"{r['id']}: no entry")
                continue
            text = f.read_text()
            want = entry_of(r, secs)
            if not re.search(rf"^status: {want['status']}$", text, re.M):
                bad.append(f"{r['id']}: status is not {want['status']}")
            if want["body"] not in text:
                bad.append(f"{r['id']}: body differs")
        print(f"{len(rs) - len({b.split(':')[0] for b in bad})} of {len(rs)}")
        print("\n".join(bad))
        return 1 if bad else 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
