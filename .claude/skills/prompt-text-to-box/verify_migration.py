#!/usr/bin/env python3
"""Prove that a run of migration steps lost no prompt text.

usage: verify_migration.py BASE HEAD     (run in any checkout of the repository)

For each PROMPT_SOURCES file, at the commit BASE and at the commit HEAD, cut the text into segments as
`scripts/prompt-text-to-box.py` cuts it. A segment whose body at HEAD is `<!-- @box -->` takes the
text of its one file under the box folder `files/`. Then compare each segment of BASE with the same
segment at HEAD. Print per file: same, changed, new. A segment of BASE that HEAD lacks is LOST.
A changed segment is not always a defect: a commit that edits a prompt on purpose changes one.
Name the commit of each change (`git log -S`) before you call it explained. Exit 1 on a lost segment,
a missing text file or a changed preamble.
"""
import importlib.util
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

TEXT = "docs/boxes/context-engineering/composition/files/"


def main(base, head):
    root = Path(subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True,
                               text=True, check=True).stdout.strip())
    spec = importlib.util.spec_from_file_location("mig", root / "scripts/prompt-text-to-box.py")
    mig = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mig)

    def show(rev, path):
        r = subprocess.run(["git", "-C", str(root), "show", f"{rev}:{path}"], capture_output=True)
        return r.stdout.decode("utf-8") if r.returncode == 0 else None

    def sources(rev):
        text = show(rev, "src/markdown/prompt_assembly.rs")
        if text is None:
            return []
        block = re.search(r"PROMPT_SOURCES\s*:[^=]*=\s*&\[(.*?)\]\s*;", text, re.S)
        return re.findall(r'"([^"]+\.md)"', block.group(1))

    listed = subprocess.run(["git", "-C", str(root), "ls-tree", "-r", "--name-only", head, TEXT],
                            capture_output=True, text=True).stdout.split("\n")
    texts = defaultdict(list)
    for p in listed:
        if p.endswith(".md"):
            texts[p.rsplit("/", 1)[1][:-3]].append(p)

    def segments(text):
        lines = mig.split_lines(text)
        marks = [(i, mig.marker(line)) for i, line in enumerate(lines) if mig.marker(line)]
        first = marks[0][0] if marks else len(lines)
        out = {}
        for k, (i, m) in enumerate(marks):
            end = marks[k + 1][0] if k + 1 < len(marks) else len(lines)
            if m[0] == "seg":
                out.setdefault(m[1], []).append("".join(lines[i + 1:end]))
        return "".join(lines[:first]), out

    tot = dict(same=0, changed=0, lost=0, new=0, moved=0, text_file_wrong=0)
    problems = []
    for path in sorted(set(sources(base)) | set(sources(head))):
        b, h = show(base, path), show(head, path)
        if b is None:
            print(f"{path}: not at base (added later)")
            continue
        if h is None:
            print(f"{path}: LOST at head")
            problems.append(path)
            continue
        bpre, bseg = segments(b)
        hpre, hseg = segments(h)
        same = changed = 0
        for name, bodies in bseg.items():
            if name not in hseg:
                tot["lost"] += 1
                problems.append(f"{path}#{name} LOST")
                continue
            body, moved = hseg[name][0], False
            if body.strip() == "<!-- @box -->":
                found = texts.get(name, [])
                if len(found) != 1:
                    tot["text_file_wrong"] += 1
                    problems.append(f"{path}#{name}: {len(found)} text files, want 1")
                    continue
                body, moved = show(head, found[0]) or "", True
            if body == bodies[0]:
                tot["same"] += 1
                tot["moved"] += moved
                same += 1
            else:
                tot["changed"] += 1
                changed += 1
                problems.append(f"{path}#{name} CHANGED ({'moved' if moved else 'in source'}) "
                                f"base={len(bodies[0])}B head={len(body)}B")
        new = [n for n in hseg if n not in bseg]
        tot["new"] += len(new)
        pre = "same" if bpre == hpre else "CHANGED"
        if pre == "CHANGED":
            problems.append(f"{path}: preamble CHANGED")
        print(f"{path}: base segs {len(bseg)}, same {same}, changed {changed}, new at head {len(new)}, preamble {pre}")
    print(tot)
    print("\n".join(problems) or "no problems")
    return 1 if tot["lost"] or tot["text_file_wrong"] or any("preamble" in p for p in problems) else 0


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    sys.exit(main(sys.argv[1], sys.argv[2]))
