#!/usr/bin/env python3
"""Prove that a run of migration steps lost no prompt text.

usage: verify_migration.py BASE HEAD     (run in a checkout of the repository)

For each PROMPT_SOURCES file, at the commit BASE and at the commit HEAD, cut the text into segments as
`scripts/prompt-text-to-box.py` cuts it. A segment whose body is `<!-- @box -->`, at either commit, takes
the text of its one file under the box folder `files/` at that commit. Then compare each segment of BASE
with the same segment at HEAD. A file that BASE lacks (added later) is compared with itself at the commit
that added it.

Print per file: same, changed, new. Exit 1 on: a segment, or a whole file, that HEAD lacks (LOST); a
segment that BASE lacks (new text); a moved segment without exactly one text file; a changed preamble;
a ref that is no commit; no file compared. A changed segment does not fail the run: a commit that edits a
prompt on purpose changes one. Name the commit of each change (`git log -S`) before you call it explained.
"""
import importlib.util
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

TEXT = "docs/boxes/context-engineering/composition/files/"
BOX_LINE = "<!-- @box -->"
MIGRATION_SCRIPT = Path(__file__).resolve().parents[3] / "scripts" / "prompt-text-to-box.py"


def main(base, head):
    top = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True)
    if top.returncode:
        print("refused: not inside a git checkout")
        return 2
    root = Path(top.stdout.strip())

    def git(*args):
        return subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True)

    for ref in (base, head):
        if git("rev-parse", "--verify", "--quiet", f"{ref}^{{commit}}").returncode:
            print(f"refused: `{ref}` is no commit of this repository")
            return 2

    spec = importlib.util.spec_from_file_location("mig", MIGRATION_SCRIPT)
    mig = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mig)

    def show(rev, path):
        r = subprocess.run(["git", "-C", str(root), "show", f"{rev}:{path}"], capture_output=True)
        return r.stdout.decode("utf-8") if r.returncode == 0 else None

    def sources(rev):
        text = show(rev, "src/markdown/prompt_assembly.rs")
        block = re.search(r"PROMPT_SOURCES\s*:[^=]*=\s*&\[(.*?)\]\s*;", text or "", re.S)
        return re.findall(r'"([^"]+\.md)"', block.group(1)) if block else []

    text_cache = {}

    def texts_at(rev):
        if rev not in text_cache:
            found = defaultdict(list)
            for p in git("ls-tree", "-r", "--name-only", rev, TEXT).stdout.split("\n"):
                if p.endswith(".md"):
                    found[p.rsplit("/", 1)[1][:-3]].append(p)
            text_cache[rev] = found
        return text_cache[rev]

    problems = []

    def segments(rev, path, text):
        """(preamble, {name: [bodies]}) with each `<!-- @box -->` body replaced by its text file at `rev`."""
        lines = mig.split_lines(text)
        marks = [(i, mig.marker(line)) for i, line in enumerate(lines) if mig.marker(line)]
        first = marks[0][0] if marks else len(lines)
        out = {}
        for k, (i, m) in enumerate(marks):
            end = marks[k + 1][0] if k + 1 < len(marks) else len(lines)
            if m[0] != "seg":
                continue
            body = "".join(lines[i + 1:end])
            if body.strip() == BOX_LINE:
                found = texts_at(rev).get(m[1], [])
                if len(found) != 1:
                    tot["text_file_wrong"] += 1
                    problems.append(f"{path}#{m[1]} at {rev[:9]}: {len(found)} text files, want 1")
                    continue
                body = show(rev, found[0]) or ""
            out.setdefault(m[1], []).append(body)
        return "".join(lines[:first]), out

    def first_commit_of(path):
        r = git("log", "--diff-filter=A", "--format=%H", "--reverse", head, "--", path)
        shas = r.stdout.split()
        return shas[0] if shas else None

    tot = dict(same=0, changed=0, lost=0, new=0, moved=0, text_file_wrong=0, files=0)
    for path in sorted(set(sources(base)) | set(sources(head))):
        at = base
        b = show(base, path)
        if b is None:
            at = first_commit_of(path)
            b = show(at, path) if at else None
            if b is None:
                print(f"{path}: not at base and no commit adds it: not checked")
                problems.append(f"{path}: not checked")
                continue
            print(f"{path}: not at base; compared with itself at {at[:9]}, the commit that added it")
        h = show(head, path)
        bpre, bseg = segments(at, path, b)
        if h is None:
            tot["lost"] += len(bseg)
            tot["files"] += 1
            print(f"{path}: LOST at head ({len(bseg)} segments)")
            problems.append(f"{path} LOST at head")
            continue
        hpre, hseg = segments(head, path, h)
        tot["files"] += 1
        same = changed = 0
        for name, bodies in bseg.items():
            if name not in hseg:
                tot["lost"] += 1
                problems.append(f"{path}#{name} LOST")
            elif hseg[name] == bodies:
                tot["same"] += 1
                same += 1
            else:
                tot["changed"] += 1
                changed += 1
                problems.append(f"{path}#{name} CHANGED base={sum(map(len, bodies))}B head={sum(map(len, hseg[name]))}B")
        new = [n for n in hseg if n not in bseg]
        tot["new"] += len(new)
        problems.extend(f"{path}#{n} NEW (not at base)" for n in new)
        pre = "same" if bpre == hpre else "CHANGED"
        if pre == "CHANGED":
            problems.append(f"{path}: preamble CHANGED")
        print(f"{path}: base segs {len(bseg)}, same {same}, changed {changed}, new at head {len(new)}, preamble {pre}")
    print(tot)
    print("\n".join(problems) or "no problems")
    if not tot["files"]:
        print("refused: no file was compared")
        return 1
    fatal = tot["lost"] or tot["new"] or tot["text_file_wrong"] or any(
        p.endswith("preamble CHANGED") or p.endswith("not checked") for p in problems)
    return 1 if fatal else 0


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    sys.exit(main(sys.argv[1], sys.argv[2]))
