#!/usr/bin/env python3
"""Move the text of prompt segments into their fragment entries of context-engineering/composition.

usage: scripts/prompt-text-to-box.py [--dry-run] [--root DIR] SEGMENT...

For each SEGMENT: the one PROMPT_SOURCES file holding `<!-- @seg SEGMENT -->` gives the body, cut as
src/markdown/prompt_markers.rs cuts it; the one live `fragment` of the box whose title starts with
`SEGMENT:` receives the body as `files/<entry-key>/SEGMENT.md`; the body in the source becomes
`<!-- @box -->`. Every name is checked before anything is written; a refusal changes nothing.
"""
import argparse
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

BOX = "context-engineering/composition"
TEXT_DIR = "docs/boxes/context-engineering/composition/files"
BOX_LINE = "<!-- @box -->"
DEAD = {"closed", "superseded", "dropped"}


def prompt_sources(root):
    """The PROMPT_SOURCES paths, read from the text of src/markdown/prompt_assembly.rs."""
    text = (root / "src/markdown/prompt_assembly.rs").read_text(encoding="utf-8")
    block = re.search(r"PROMPT_SOURCES\s*:[^=]*=\s*&\[(.*?)\]\s*;", text, re.S)
    if not block:
        sys.exit("refused: no PROMPT_SOURCES const in src/markdown/prompt_assembly.rs")
    return re.findall(r'"([^"]+)"', block.group(1))


def split_lines(text):
    """Lines with their endings kept, as Rust's split_inclusive('\\n')."""
    parts = text.split("\n")
    lines = [p + "\n" for p in parts[:-1]]
    return lines + ([parts[-1]] if parts[-1] else [])


def marker(line):
    """The ('seg', name), ('surface', None) or ('end', None) a marker line is, else None."""
    t = line.strip()
    if t == "<!-- @end -->":
        return ("end", None)
    for kind, prefix in (("surface", "<!-- @surface "), ("seg", "<!-- @seg ")):
        if t.startswith(prefix) and t.endswith(" -->") and len(t) >= len(prefix) + 4:
            inner = t[len(prefix):-len(" -->")]
            if "<!--" not in inner:
                return (kind, inner.strip() if kind == "seg" else None)
    return None


def cuts(lines, name):
    """[(marker index, end index)] of each `@seg name` in `lines`; its body is lines[i+1:end]."""
    return [(i, next((j for j in range(i + 1, len(lines)) if marker(lines[j])), len(lines)))
            for i, line in enumerate(lines) if marker(line) == ("seg", name)]


def find_segment(root, sources, name):
    """[(path, lines, marker index, end index)], one per `@seg name` in the source files."""
    found = []
    for rel in sources:
        lines = split_lines((root / rel).read_bytes().decode("utf-8"))
        found += [(rel, lines, i, end) for i, end in cuts(lines, name)]
    return found


def find_fragment(root, name):
    """Live fragments titled `name:`; codescout runs in `root`, whose box the text goes to."""
    out = subprocess.run(["codescout", "box", BOX, "list", "--json"], cwd=root,
                         capture_output=True, text=True, check=True).stdout
    return [e for e in json.loads(out)["entries"]
            if e.get("kind") == "fragment" and e.get("title", "").startswith(name + ":")
            and e.get("status") not in DEAD and not e.get("archived")]


def plan(root, sources, name):
    """What moving `name` does, or a refusal sentence."""
    segs = find_segment(root, sources, name)
    if len(segs) != 1:
        return f"segment `{name}` is in {len(segs)} source files ({', '.join(s[0] for s in segs)}), not one"
    rel, lines, i, end = segs[0]
    body = "".join(lines[i + 1:end])
    if body.strip() == BOX_LINE:
        return f"segment `{name}` in {rel} is already `{BOX_LINE}`"
    if not body:
        return f"segment `{name}` in {rel} has an empty body: nothing to move"
    frags = find_fragment(root, name)
    if len(frags) != 1:
        return (f"segment `{name}`: {len(frags)} live fragments of {BOX} have a title starting `{name}:`"
                + "".join(f"\n  {f['key']}" for f in frags))
    eol = "\r\n" if lines[i].endswith("\r\n") else "\n"
    return {"name": name, "rel": rel, "lines": lines, "i": i, "end": end, "body": body,
            "key": frags[0]["key"], "eol": eol}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("segments", nargs="+", metavar="SEGMENT")
    ap.add_argument("--dry-run", action="store_true", help="print what would happen; write nothing")
    ap.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1],
                    help="repository root (default: this script's repository)")
    args = ap.parse_args()
    root = args.root.resolve()
    names = args.segments
    if len(set(names)) != len(names):
        sys.exit("refused: a segment name is given twice")
    sources = prompt_sources(root)
    plans, refusals = [], []
    for name in names:
        p = plan(root, sources, name)
        (refusals if isinstance(p, str) else plans).append(p)
    if refusals:
        sys.exit("refused, nothing written:\n" + "\n".join(refusals))

    changed = []
    with tempfile.TemporaryDirectory() as tmp:
        for p in plans:
            tmpfile = Path(tmp) / p["name"] / f"{p['name']}.md"
            cmd = ["codescout", "box", BOX, "edit", p["key"], "--attach", str(tmpfile)]
            print(f"{p['name']}: {p['rel']}, body {len(p['body'].encode('utf-8'))} bytes, "
                  f"fragment {p['key']}")
            if args.dry_run:
                print(f"  would run: {' '.join(cmd)}\n  would write: {p['rel']} (body -> {BOX_LINE})")
                continue
            tmpfile.parent.mkdir()
            tmpfile.write_bytes(p["body"].encode("utf-8"))
            subprocess.run(cmd, cwd=root, check=True)
            changed.append(f"{TEXT_DIR}/{p['key']}/{p['name']}.md")
    if args.dry_run:
        return
    # Every attach succeeded: now rewrite the sources, one write per file.
    for rel in dict.fromkeys(p["rel"] for p in plans):
        lines = None
        for p in (q for q in plans if q["rel"] == rel):
            lines = lines or p["lines"]
            # Earlier edits of this file shift later segments: re-find by name.
            i, end = cuts(lines, p["name"])[0]
            lines[i + 1:end] = [BOX_LINE + p["eol"]]
        (root / rel).write_bytes("".join(lines).encode("utf-8"))
        changed.append(rel)
    paths = " ".join(changed)
    print(f"\nchanged: {', '.join(changed)}\nnext, as two calls:\n  git add -- {paths}\n"
          f"  git commit -m 'feat(prompts): move the text of {', '.join(names)} into the box' -- {paths}\n"
          "then, per fragment:")
    for p in plans:
        print(f"  codescout box {BOX} reaffirm {p['key']} --anchor {TEXT_DIR}/{p['key']}/{p['name']}.md")


if __name__ == "__main__":
    main()
