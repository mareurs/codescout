#!/usr/bin/env python3
"""E7b-2 Task 2: move the audits of prompt-hamsa-audit-log into the box `prompt-hamsa`.

Modes (the catalog is opened read-only, never written):
  table      one line per audit: id, row/section, proposed status, start of the outcome
  proposal   write the status mapping file (an id the script cannot place gets "")
  apply      `codescout box prompt-hamsa add` once per audit not yet present; refuses
             until the mapping file holds a valid status for every audit
  verify     every audit against its entry file: status, row fields, section text
  cut        print the Protocol (P-1..P-8) section text that the research document keeps

Run from the repository root. See
docs/superpowers/plans/2026-11-25-artifact-identity-plan-e7b2-params-leave-the-store.md.
"""
import json, os, re, sqlite3, subprocess, sys
from pathlib import Path

CATALOG = os.path.expanduser("~/.local/share/librarian/catalog.db")
ARTIFACT = "59ebeebb6ed05c89"
COLLECTION = "audits"
TRACKER = "docs/trackers/prompt-hamsa-audit-log.md"
BOX = "prompt-hamsa"
BOX_DIR = Path("docs/trackers/ledgers/prompt-hamsa")
MAPPING = Path("docs/research/data/2026-11-25-e7b2-hamsa-statuses.json")
STATUSES = {"open", "held", "partial", "failed", "unobserved"}
FIELDS = ["date", "artifact", "gap", "move", "prediction", "confidence", "outcome"]


def rows():
    con = sqlite3.connect(f"file:{CATALOG}?mode=ro", uri=True)
    raw = con.execute("select params from artifact_augmentation where artifact_id=?", (ARTIFACT,)).fetchone()[0]
    return {r["id"]: r for r in json.loads(raw)[COLLECTION]}


def head_text():
    return subprocess.run(["git", "show", f"HEAD:{TRACKER}"], capture_output=True, text=True, check=True).stdout


def sections(text):
    """`## A-N — title` to the next `## A-` heading (a nested `###` and a `## What ...` stay inside)."""
    heads = list(re.finditer(r"^## (A-\d+) — (.*)$", text, re.M))
    out = {}
    for i, m in enumerate(heads):
        end = heads[i + 1].start() if i + 1 < len(heads) else len(text)
        out[m.group(1)] = (m.group(2).strip(), text[m.start():end].rstrip("\n"))
    return out


def propose(outcome):
    o = re.sub(r"[*_`]", "", outcome or "").strip().lower()
    if not o:
        return "open"
    if re.match(r"(held|confirmed)", o):
        return "held"
    if re.match(r"(refuted|not supported|does not ship|failed|contradicted)", o):
        return "failed"
    if re.match(r"partial", o):
        return "partial"
    return ""


def key(i):
    return int(i.split("-")[1])


def body_of(i, row, sec):
    lines = [f"**Old id:** {i}"]
    if row:
        for f in FIELDS:
            v = row.get(f)
            if v not in (None, ""):
                lines.append(f"**{f.capitalize()}:** {v}")
    return fence_dead_id(i, "\n".join(lines) + "\n\n" + sec[1])


# A dead id that the text mentions on purpose: the commit guard dead-artifact-ids refuses it inline
# and accepts it in a fenced block (context-migration entry of 2026-11-25). It is the one expected
# difference between an entry and its source.
DEAD = {"A-37": "bc0d99757221c176"}


def fence_dead_id(i, body):
    d = DEAD.get(i)
    if not d or d not in body:
        return body
    return (body.replace(d, "the id in the fenced block below")
            + "\n\n**Id that the text above mentions as dead:**\n\n```\n" + d + "\n```")


def title_of(i, sec):
    t = sec[0]
    return f"{i}: {t[:110].rsplit(' ', 1)[0] if len(t) > 110 else t}"


def present():
    found = {}
    for f in BOX_DIR.glob("*.md"):
        if f.name != "readme.md":
            m = re.search(r"^\*\*Old id:\*\* (A-\d+)$", f.read_text(), re.M)
            if m:
                found[m.group(1)] = f
    return found


def main(argv):
    mode = argv[1] if len(argv) > 1 else "table"
    rs, secs = rows(), sections(head_text())
    ids = sorted(set(rs) | set(secs), key=key)
    if mode == "table":
        for i in ids:
            r = rs.get(i)
            tag = ("row+sec" if i in secs else "ROW-ONLY") if r else "NOROW"
            out = (r or {}).get("outcome") or ""
            p = propose(out) if r else "open"
            print(f"{i:5} {tag:8} {p or '?':8} {re.sub(chr(10), ' ', out)[:80]}")
        from collections import Counter
        print(Counter((propose(rs[i].get('outcome')) if i in rs else 'open') or '?' for i in ids), "audits:", len(ids),
              "rows:", len(rs), "sections:", len(secs))
        return 0
    if mode == "proposal":
        m = {i: (propose(rs[i].get("outcome")) if i in rs else "open") for i in ids}
        MAPPING.write_text(json.dumps(m, indent=1) + "\n")
        print(f"wrote {MAPPING}; {sum(1 for v in m.values() if not v)} to decide")
        return 0
    if mode == "cut":
        t = head_text()
        m = re.search(r"^## Protocol — .*?(?=^## )", t, re.M | re.S)
        print(m.group(0).rstrip("\n"))
        return 0
    mapping = json.loads(MAPPING.read_text())
    if mode == "apply":
        bad = [i for i in ids if mapping.get(i) not in STATUSES]
        if bad:
            print("mapping holds no valid status for:", " ".join(bad))
            return 2
        have, written = present(), 0
        for i in ids:
            if i in have:
                continue
            if i not in secs:
                print(f"{i}: no section in the file")
                return 1
            args = ["codescout", "box", BOX, "add", "--title", title_of(i, secs[i]), "--kind", "audit",
                    "--status", mapping[i], "--text", "body", "-"]
            p = subprocess.run(args, input=body_of(i, rs.get(i), secs[i]), capture_output=True, text=True)
            if p.returncode != 0:
                print(f"{i}: add failed: {p.stdout.strip()} {p.stderr.strip()[-300:]}")
                return 1
            written += 1
        print(f"{written} written, {len(present())} present")
        return 0
    if mode == "verify":
        have, bad = present(), []
        for i in ids:
            f = have.get(i)
            if f is None:
                bad.append(f"{i}: no entry")
                continue
            text = f.read_text()
            if not re.search(rf"^status: {mapping[i]}$", text, re.M):
                bad.append(f"{i}: status is not {mapping[i]}")
            if body_of(i, rs.get(i), secs[i]) not in text:
                bad.append(f"{i}: body differs")
        print(f"{len(ids) - len({b.split(':')[0] for b in bad})} of {len(ids)}")
        print("\n".join(bad))
        return 1 if bad else 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
