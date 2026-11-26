#!/usr/bin/env python3
"""E7b-3: move the entries of a params ledger into a box.

Usage: 2026-11-26-e7b3-ledger-to-box.py [<ledger>|all] [mode]

Modes (the old catalog is opened read-only, never written):
  table     one line per old id: row and section present, proposed status, title start
  proposal  write the status mapping file (an id the script cannot place gets "")
  apply     `codescout box <key> add` once per entry not yet present; refuses until the
            mapping holds a valid status for every id
  verify    every entry against its params row and its section: status, fields, text
  cut       print the old file without the entry sections (what the history note keeps)

Run from the repository root. Plan:
docs/superpowers/plans/2026-11-26-artifact-identity-plan-e7b3-params-ledgers-into-boxes.md.
An entry is its params row (every field becomes a `**Field:** value` line) followed by its
section of the old file, verbatim. A row with no section is filed from its fields alone.
"""
import json, os, re, sqlite3, subprocess, sys
from collections import Counter
from pathlib import Path

CATALOG = os.path.expanduser("~/.local/share/librarian/catalog.db")
DATA = Path("docs/research/data")

# status_from: the params field whose value proposes the status; recorded: value used when
# the field is empty. `dead`: 16-hex ids the text mentions that nothing resolves (fenced).
LEDGERS = {
    "claim-decay": dict(artifact="7d813ce54cb9f1c5", file="docs/trackers/claim-decay.md",
                        home="quality", kind="claim", status_from="status", empty="open"),
    "system-retrospective-improvements": dict(
        artifact="6f5ec09c63aef864", file="docs/trackers/system-retrospective-improvements.md",
        home="runtime", kind="task", status_from="status", empty="open"),
    "tool-usage-patterns": dict(artifact="f2ecdd76a6189efb", file="docs/trackers/tool-usage-patterns.md",
                                home="quality", kind="observation", status_from="status", empty="recorded"),
    "review-catches": dict(artifact="3fc46942aafb886e", file="docs/trackers/review-catches.md",
                           home="quality", kind="catch", status_from="promotion", empty="pending"),
    "provenance-subsystem": dict(artifact="e12cd7e0060ed9b8", file="docs/trackers/provenance-subsystem.md",
                                 home="knowledge", kind="item", kind_from="type", status_from="status", empty="open"),
    "open-issue-work-queue": dict(artifact="9a892c2a5976e296", file="docs/trackers/open-issue-work-queue.md",
                                  home="runtime", kind="task", status_from="status", empty="open",
                                  dead={"BL-16": ["403e3fad0356f171"], "BL-38": ["88129ecc9c4c87a2"],
                                        "BL-65": ["d4b61746950b86b7"], "BL-75": ["e311751dbff4bb9d"],
                                        "BL-77": ["2459a3965d98170b"]}),
}
for name, L in LEDGERS.items():
    L.setdefault("dead", {})
    L["box"] = name
    L["box_dir"] = Path("docs/boxes") / L["home"] / name
    L["mapping"] = DATA / f"2026-11-26-e7b3-{name}-statuses.json"


def rows(L):
    con = sqlite3.connect(f"file:{CATALOG}?mode=ro", uri=True)
    raw, col = con.execute("select params, entry_collection from artifact_augmentation where artifact_id=?",
                           (L["artifact"],)).fetchone()
    return {str(r["id"]): r for r in json.loads(raw)[col]}


def head_text(L):
    """The old file: from HEAD, or, once the move is committed, from the commit before its removal."""
    p = subprocess.run(["git", "show", f"HEAD:{L['file']}"], capture_output=True, text=True)
    if p.returncode == 0:
        return p.stdout
    last = subprocess.run(["git", "rev-list", "-n1", "HEAD", "--", L["file"]], capture_output=True, text=True,
                          check=True).stdout.strip()
    return subprocess.run(["git", "show", f"{last}^:{L['file']}"], capture_output=True, text=True,
                          check=True).stdout


def sections(text, ids):
    """For each id: the heading text and the section, from its `##`..`####` heading to the next
    heading of the same or a higher level (deeper headings stay inside)."""
    lines = text.split("\n")
    heads = [(i, len(m.group(1)), m.group(2)) for i, ln in enumerate(lines)
             if (m := re.match(r"^(#{1,6}) (.*)$", ln))]
    out = {}
    for pos, (i, lvl, title) in enumerate(heads):
        m = re.match(r"^`?([A-Za-z]+-\d+)`?\b\s*(?:—|-|:)?\s*(.*)$", title)
        if not m or m.group(1) not in ids or not 2 <= lvl <= 4 or m.group(1) in out:
            continue
        end = next((j for j, l2, _ in heads[pos + 1:] if l2 <= lvl), len(lines))
        out[m.group(1)] = (m.group(2).strip(), "\n".join(lines[i:end]).rstrip("\n"), i, end)
    return out


def num(i):
    return int(re.search(r"(\d+)$", i).group(1))


def fmt(v):
    return v if isinstance(v, str) else json.dumps(v, ensure_ascii=False)


def propose(L, row):
    v = str((row or {}).get(L["status_from"]) or "").strip().lower()
    return v or L["empty"]


def fence(L, i, body):
    for d in L["dead"].get(i, []):
        if d in body:
            body = body.replace(d, "the id in the fenced block below")
            body += "\n\n**Id that the text above mentions as dead:**\n\n```\n" + d + "\n```"
    return body


def body_of(L, i, row, sec):
    lines = [f"**Old id:** {i}"]
    for k, v in (row or {}).items():
        if k != "id" and v not in (None, ""):
            lines.append(f"**{k.replace('_', ' ').capitalize()}:** {fmt(v)}")
    text = "\n".join(lines)
    return fence(L, i, text + ("\n\n" + sec[1] if sec else ""))


def title_of(i, row, sec):
    t = (sec[0] if sec and sec[0] else str((row or {}).get("title") or (row or {}).get("task")
                                           or (row or {}).get("summary") or "")).replace("\n", " ")
    t = t.strip()
    t = t[:110].rsplit(" ", 1)[0] if len(t) > 110 else t
    return f"{i}: {t}".rstrip(": ")


def kind_of(L, row):
    """The entry kind: the params field named by `kind_from` when the ledger has one, else its one kind."""
    k = L.get("kind_from")
    return str((row or {}).get(k) or L["kind"]).strip().lower() if k else L["kind"]


def present(L):
    found = {}
    if L["box_dir"].is_dir():
        for f in L["box_dir"].glob("*.md"):
            if f.name != "readme.md":
                m = re.search(r"^\*\*Old id:\*\* (\S+)$", f.read_text(), re.M)
                if m:
                    found[m.group(1)] = f
    return found


def load(L):
    rs = rows(L)
    secs = sections(head_text(L), set(rs))
    ids = sorted(set(rs) | set(secs), key=num)
    return rs, secs, ids


def run(name, L, mode):
    rs, secs, ids = load(L)
    if mode == "table":
        print(f"== {name} [{L['artifact']}] rows {len(rs)} sections {len(secs)}")
        for i in ids:
            r, s = rs.get(i), secs.get(i)
            tag = "row+sec" if r and s else ("ROW-ONLY" if r else "SEC-ONLY")
            print(f"{i:8} {tag:8} {propose(L, r):14} {title_of(i, r, s)[:78]}")
        print("statuses:", dict(Counter(propose(L, rs.get(i)) for i in ids)),
              "| fields:", sorted({k for r in rs.values() for k in r}))
        return 0
    if mode == "proposal":
        L["mapping"].write_text(json.dumps({i: propose(L, rs.get(i)) for i in ids}, indent=1) + "\n")
        print(f"wrote {L['mapping']}")
        return 0
    if mode == "cut":
        lines = head_text(L).split("\n")
        drop = set()
        for _, _, a, b in secs.values():
            drop.update(range(a, b))
        print("\n".join(l for k, l in enumerate(lines) if k not in drop))
        return 0
    mapping = json.loads(L["mapping"].read_text())
    if mode == "apply":
        statuses = set(re.findall(r"^  (\S+):", L["box_dir"].joinpath("readme.md").read_text().split("statuses:")[1]
                                  .split("\n---")[0], re.M)) if L["box_dir"].joinpath("readme.md").exists() else set()
        bad = [i for i in ids if mapping.get(i) not in statuses]
        if bad:
            print("mapping holds no status that the box readme declares for:", " ".join(bad))
            return 2
        have, written = present(L), 0
        for i in ids:
            if i in have:
                continue
            args = ["codescout", "box", L["box"], "add", "--title", title_of(i, rs.get(i), secs.get(i)),
                    "--kind", kind_of(L, rs.get(i)), "--status", mapping[i], "--text", "body", "-"]
            p = subprocess.run(args, input=body_of(L, i, rs.get(i), secs.get(i)), capture_output=True, text=True)
            if p.returncode != 0:
                print(f"{i}: add failed: {p.stdout.strip()} {p.stderr.strip()[-300:]}")
                return 1
            written += 1
        print(f"{written} written, {len(present(L))} present")
        return 0
    if mode == "verify":
        have, bad = present(L), []
        for i in ids:
            f = have.get(i)
            if f is None:
                bad.append(f"{i}: no entry")
                continue
            text = f.read_text()
            if not re.search(rf"^status: {re.escape(mapping[i])}$", text, re.M):
                bad.append(f"{i}: status is not {mapping[i]}")
            if not re.search(rf"^entry_kind: {re.escape(kind_of(L, rs.get(i)))}$", text, re.M):
                bad.append(f"{i}: entry kind is not {kind_of(L, rs.get(i))}")
            if body_of(L, i, rs.get(i), secs.get(i)) not in text:
                bad.append(f"{i}: body differs")
        print(f"{name}: {len(ids) - len({b.split(':')[0] for b in bad})} of {len(ids)}")
        print("\n".join(bad))
        return 1 if bad else 0
    print(__doc__)
    return 2


def main(argv):
    which = argv[1] if len(argv) > 1 else "all"
    mode = argv[2] if len(argv) > 2 else "table"
    if which not in LEDGERS and which != "all":
        print(__doc__)
        return 2
    code = 0
    for name in (LEDGERS if which == "all" else [which]):
        code = max(code, run(name, LEDGERS[name], mode))
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv))
