"""Check the decisions box: statuses that do not fit, decided-but-unanchored, drifted anchors, stale citations.

`codescout box adr check` reports the findings of the core `check`, then runs this script. It prints
one line per finding, `F<n> <entry or file>: <text>`, each with its remedy, and a note as
`note: F<n> ...`. Read-only: it writes nothing and runs one process, the list of the entries (it reads
the git index itself).

Findings:
  - F1  a `decision` that is `proposed` or `adopted`, or a `proposal` that is `accepted` or `superseded`.
  - F2  an `accepted` decision with no anchors and no `**Unanchored:** <why>` line: decided, not built.
  - F3  a whole-file anchor on a tracked file of more lines than the limit (`Anchor line limit: N.` in
        the readme, default 500): anchor `path#symbol` instead. Entries in force only.
  - F4  a `proposal` with no `revisit_by` (a passed date is reported by the core as `revisit_due`).
  - F5  a decision in force with no `**Scope:**` line.
  - F6  a whole-file anchor whose path is not tracked: "moved to X" when exactly one tracked file with
        the same basename has the recorded hash, otherwise "re-anchor by hand". A missing
        `path#symbol` or `path#heading` anchor is always "re-anchor by hand". Entries in force only:
        an entry is in force unless it is `superseded` or `dropped` (an `adopted` one is in force).
  - F7  a `superseded` entry with no `**Superseded by:**` line; repairable when exactly one entry's
        `**Supersedes:**` line names it.
  - F8  a tracked file outside the evidence that cites a `superseded` or `dropped` entry by `[[key]]`
        or by its path.
  - F9  a tracked file outside the evidence that names a `docs/adrs/<date>-<slug>.md` path and is not
        followed by `(deleted; git log --all -- <path> finds it)`.
  - F10 (note) two decisions in force with the same anchor target.

Evidence, never scanned: tracked files under `docs/research/evidence/`,
`docs/trackers/ecc-integration/evidence/`, `.codescout/audit/`, `docs/boxes/quality/probes/files/`,
`docs/issues/archive/` and `docs/trackers/archive/`, files ending in `.jsonl`, `CHANGELOG.md`, and
files under `docs/evals/data/` that do not end in `.md`. F8 and F9 also skip this box's own folder
and files over 2 MB, binary files and `NOT_CITATIONS`; F9 ignores `<!-- audit-doc-refs:ignore-refs`
suppression directives.

The entries are those of one `codescout box <this box> list --all --json`, the archived ones left out;
their text is read from disk. An entry file that does not parse is reported by the core `check`.

For `heal.py`, which loads this script by path: `entries`, `findings`, `tracked_paths`, `read_text`,
`anchors`, `key_of`, `Refusal` and `REFUSAL`. An F6 finding carries `repair={"from": <anchor target>,
"to": <the moved path, or None when it is re-anchored by hand>}`; an F7 finding with one successor
carries `repair={"successor": <key>}`, and with none `repair=None`.

Exit codes: 1 when a finding that is not a note exists, 0 otherwise (nothing printed on a clean box),
2 with `NOT DONE — <reason>` when the git index, an entry file or codescout cannot be read.
"""
import collections
import hashlib
import os
import re
import shlex
import sys

import codescout

REFUSAL = "NOT DONE — "
DEFAULT_LINE_LIMIT = 500
TEMPLATE_README = ".codescout/box/templates/adr/readme.md"
MAX_BYTES = 2 * 1024 * 1024

EVIDENCE_PREFIXES = (
    "docs/research/evidence/",
    "docs/trackers/ecc-integration/evidence/",
    ".codescout/audit/",
    "docs/boxes/quality/probes/files/",
    "docs/issues/archive/",
    "docs/trackers/archive/",
)
EVIDENCE_SUFFIXES = (".jsonl",)
EVIDENCE_FILES = ("CHANGELOG.md",)
EVIDENCE_DATA_DIR = "docs/evals/data/"

# Any path that ends in `adrs/<date>-<slug>.md`: `docs/adrs/...` and relative links like `../adrs/...`.
# The lookbehind holds every character of the run, so a run is tried only from its start: linear time.
OLD_ADR = re.compile(r"(?<![\w./-])(?:[\w./-]*/)?adrs/\d{4}-\d{2}-\d{2}-[a-z0-9-]+\.md")
DELETED_NOTE = re.compile(r"\s*\(deleted; git log --all -- (\S+?) finds it\)")
LINE_LIMIT = re.compile(r"Anchor line limit: (\d+)\.")
FRONTMATTER = re.compile(r"---[ \t]*\r?\n(.*?)^---[ \t]*(?:\r?\n|\Z)", re.S | re.M)
REVISIT_BY = re.compile(r"(?m)^revisit_by:(.*)$")

# Files that name old `docs/adrs/` or ended-ADR paths on purpose, as a fixture, baseline,
# migration/supersession plan, or closed historical record, and not as a live citation.
NOT_CITATIONS = (
    # A test fixture: the path of a referencing document in a severity table; the file cites no ADR.
    "src/librarian/tools/audit_doc_refs/resolver.rs",
    # Machine-read CI baseline of known `audit-doc-refs` findings (`<file>\t<reference>`).
    "scripts/audit-doc-refs-baseline.txt",
    # Migration and supersession plans that name the old or superseded ADR paths on purpose.
    "docs/superpowers/specs/2026-11-23-adr-box-design.md",
    "docs/superpowers/plans/2026-11-23-adr-box.md",
    "docs/superpowers/plans/2026-12-02-artifact-identity-plan-e8-2-the-live-readers-drop-the-catalog.md",
    # The tests of this check plant old `docs/adrs/` paths as fixtures.
    "docs/boxes/knowledge/adr/scripts/tests/test_check.py",
    # Closed historical bug records about ended ADRs (their own resolutions record the supersession).
    "docs/issues/2026-10-16-artifact-id-adr-promises-full-fidelity-on-any-developer-machine.md",
    "docs/boxes/quality/bugs/2026-11-23-the-artifact-vec-v2-dimension-rebuild-warns-about-every.md",
    # Recorded output names the path as output: the paths sit inside fenced blocks of tool
    # output captured at a date (a usage.db row dump).
    "docs/research/2026-11-11-usage-stats-latency.md",
    # Recorded model output names the path as output: eval review runs that
    # `check_reviews.py score` reads back as scoring input.
    "docs/evals/data/2026-09-24-review-model-vs-context/runs/s2-claude-cold-1.review.md",
    "docs/evals/data/2026-09-24-review-model-vs-context/runs/s2-claude-primed-0.review.md",
    "docs/evals/data/2026-09-24-review-model-vs-context/runs/s2-claude-primed-2.review.md",
    # Eval `source:` fields are machine-read data naming the path as data: `scripts/measure/judge.py`
    # parses the `source:` and `rule` fields (and the answer key) and reads each cited file with
    # `git show <pinned sha>:<path>`, never from the working tree. The prose citations of these two
    # files are in the deleted form.
    "docs/evals/rule-tell-controls.md",
    "docs/evals/rule-tell-detection.md",
)

ENDED = {"superseded", "dropped"}
HASH_MARK = " sha256:"
# Rust `char::is_whitespace`, which `str::trim_end` uses; Python's `str.rstrip()` differs on \x1c-\x1f.
_WHITESPACE = "\t\n\x0b\x0c\r \x85\xa0          " \
    "      　"

Finding = collections.namedtuple("Finding", "code entry text note repair")


class Refusal(Exception):
    """The check cannot run: it prints `NOT DONE — <reason>` and exits 2."""


def _box_dir():
    """The folder of this box, from the door."""
    return codescout.box.dir().rstrip("/")


def _finding(code, entry, text, note=False, repair=None):
    return Finding(code, entry, text, note, repair)


# -- hashing and reading -----------------------------------------------------------------------


def normalised_hash(text):
    """Lowercase hex SHA-256 of the normalised text, the rule of `anchor/mod.rs::hash_text`: line ends
    become `\\n`, each line loses trailing whitespace, trailing blank lines are dropped."""
    unified = text.replace("\r\n", "\n").replace("\r", "\n")
    lines = [line.rstrip(_WHITESPACE) for line in unified.split("\n")]
    return hashlib.sha256("\n".join(lines).rstrip(_WHITESPACE).encode()).hexdigest()


def parse_anchor(item):
    """`"<target> sha256:<hex>"` to `(target, hex)`; `(item, "")` when the item has no hash."""
    target, mark, digest = item.strip().rpartition(HASH_MARK)
    return (target, digest) if mark else (item.strip(), "")


def read_text(path):
    """The text of a file, or None when it is missing, over 2 MB, binary or not UTF-8."""
    try:
        with open(path, "rb") as handle:
            raw = handle.read(MAX_BYTES + 1)
    except OSError:
        return None
    if len(raw) > MAX_BYTES or b"\0" in raw:
        return None
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError:
        return None


# -- the git index -----------------------------------------------------------------------------


def _index_path(root):
    git = os.path.join(root, ".git")
    if os.path.isfile(git):
        try:
            with open(git, encoding="utf-8") as handle:
                first = handle.readline().strip()
        except OSError as e:
            raise Refusal(f"cannot read {git}: {e}")
        if not first.startswith("gitdir:"):
            raise Refusal(f"{git} is a file with no `gitdir:` line")
        git = first[len("gitdir:"):].strip()
        if not os.path.isabs(git):
            git = os.path.join(root, git)
    return os.path.join(git, "index")


def tracked_paths(root):
    """The paths of the git index, relative and `/`-separated. Reads versions 2 and 3."""
    index = _index_path(root)
    try:
        with open(index, "rb") as handle:
            data = handle.read()
    except OSError as e:
        raise Refusal(f"cannot read the git index {index}: {e}")
    if len(data) < 12 or data[:4] != b"DIRC":
        raise Refusal(f"{index} has a bad signature: not a git index")
    version = int.from_bytes(data[4:8], "big")
    if version not in (2, 3):
        raise Refusal(f"the git index is version {version}; only versions 2 and 3 are read")
    count = int.from_bytes(data[8:12], "big")
    paths, pos = [], 12
    for _ in range(count):
        if pos + 62 > len(data):
            raise Refusal(f"{index} is truncated")
        flags = int.from_bytes(data[pos + 60:pos + 62], "big")
        fixed = 62 + (2 if version == 3 and flags & 0x4000 else 0)
        length = flags & 0xFFF
        if length == 0xFFF:
            end = data.find(b"\0", pos + fixed)
            if end < 0:
                raise Refusal(f"{index} is truncated")
            length = end - (pos + fixed)
        raw = data[pos + fixed:pos + fixed + length]
        paths.append(raw.decode("utf-8", errors="replace").replace("\\", "/"))
        pos += (fixed + length + 8) & ~7
    end = len(data) - 20
    while pos + 8 <= end:
        signature = data[pos:pos + 4]
        if signature in (b"link", b"sdir"):
            raise Refusal(
                f"the git index has a `{signature.decode()}` extension (split or sparse index); it is not read"
            )
        pos += 8 + int.from_bytes(data[pos + 4:pos + 8], "big")
    return list(dict.fromkeys(paths))


# -- the entries -------------------------------------------------------------------------------


def key_of(doc):
    return doc["key"]


def split_frontmatter(text):
    """`(frontmatter, body)` of an entry file; the frontmatter is empty when the file has none."""
    match = FRONTMATTER.match(text)
    return (match.group(1), text[match.end():]) if match else ("", text)


def _revisit_by(frontmatter):
    """The `revisit_by` value of a frontmatter block, None when it is absent or null."""
    match = REVISIT_BY.search(frontmatter)
    value = match.group(1).strip().strip("'\"") if match else ""
    return None if value in ("", "null", "~") else value


def entries(root):
    """Each entry of the box that is not archived, ended ones included, with its body.

    One `list` call names them all and the text comes from disk: one `doc.get` per entry starts one
    process per entry, 15 to 67 s for 46 entries. `doc.find` also leaves out superseded entries, which
    F7 and F8 are about. The list has no `revisit_by`, so it is read from the frontmatter."""
    listed = codescout.run("box", "--project", root, codescout.box.key(), "list", "--all", "--json")
    docs = []
    for row in listed["entries"]:
        if row["archived"]:
            continue
        text = read_text(os.path.join(root, row["path"]))
        if text is None:
            raise Refusal(f"cannot read {row['path']}: missing, over 2 MB, binary or not UTF-8")
        frontmatter, body = split_frontmatter(text)
        docs.append({
            "key": row["key"],
            "rel_path": row["path"],
            "status": row["status"],
            "extra": {
                "entry_kind": row["kind"],
                "anchors": row["anchors"],
                "revisit_by": _revisit_by(frontmatter),
            },
            "body": body,
        })
    return sorted(docs, key=key_of)


def line_limit(readme_body):
    """The anchor line limit the readme sets, 500 when it sets none."""
    match = LINE_LIMIT.search(readme_body or "")
    return int(match.group(1)) if match else DEFAULT_LINE_LIMIT


def _extra(doc):
    return doc.get("extra") or {}


def _kind(doc):
    return _extra(doc).get("entry_kind")


def _in_force(doc):
    return doc.get("status") not in ENDED


def anchors(doc):
    return [parse_anchor(a) for a in (_extra(doc).get("anchors") or [])]


def _has(doc, label):
    """True when a line of the body starts with `label`; the label in prose or backticks does not count."""
    return re.search(r"(?m)^[ \t]*" + re.escape(label), doc.get("body") or "") is not None


def is_evidence(path):
    if path.startswith(EVIDENCE_PREFIXES) or path.endswith(EVIDENCE_SUFFIXES):
        return True
    if path in EVIDENCE_FILES:
        return True
    return path.startswith(EVIDENCE_DATA_DIR) and not path.endswith(".md")


# -- the findings ------------------------------------------------------------------------------


def _entry_findings(docs):
    found = []
    for doc in docs:
        key, kind, status = key_of(doc), _kind(doc), doc.get("status")
        if (kind == "decision" and status in ("proposed", "adopted")) or (
            kind == "proposal" and status in ("accepted", "superseded")
        ):
            fix = (
                "a decision is accepted, superseded or dropped: close it with the right status"
                if kind == "decision"
                else "a proposal is proposed, adopted or dropped: close it with the right status"
            )
            found.append(_finding("F1", key, f"a {kind} cannot be {status}; {fix}"))
        if kind == "decision" and status == "accepted" and not anchors(doc) and not _has(doc, "**Unanchored:**"):
            found.append(_finding(
                "F2", key,
                "decided, not built: add anchors with `reaffirm --anchor`, or a `**Unanchored:** <why>` line",
            ))
        if kind == "proposal" and status not in ("adopted", "superseded", "dropped") \
                and not _extra(doc).get("revisit_by"):
            found.append(_finding("F4", key, "a proposal needs a `revisit_by` date; set it with `edit`"))
        if kind == "decision" and _in_force(doc) and not _has(doc, "**Scope:**"):
            found.append(_finding("F5", key, "a decision needs a `**Scope:**` line: what it covers and what it does not"))
    return found


def _oversize(path):
    """Whether the file is there and over `MAX_BYTES`, the size `read_text` refuses to read."""
    try:
        return os.path.getsize(path) > MAX_BYTES
    except OSError:
        return False



def _anchor_findings(docs, tracked, read, root, limit):
    found = []
    tracked_set = set(tracked)
    for doc in docs:
        if not _in_force(doc):
            continue
        key = key_of(doc)
        for target, digest in anchors(doc):
            path, hashed, _symbol = target.partition("#")
            if path in tracked_set:
                if not hashed:
                    full = os.path.join(root, path)
                    text = read(full)
                    if text is None and _oversize(full):
                        # `read_text` gives None for a file over 2 MB, which would count as zero lines.
                        found.append(_finding(
                            "F3", key,
                            f"the whole-file anchor {path} is over {MAX_BYTES // (1024 * 1024)} MB, over the "
                            f"limit {limit} lines: anchor a symbol, `{path}#<symbol>`, with `reaffirm --anchor`",
                        ))
                        continue
                    lines = len(text.splitlines()) if text is not None else 0
                    if lines > limit:
                        found.append(_finding(
                            "F3", key,
                            f"the whole-file anchor {path} has {lines} lines, over the limit {limit}: "
                            f"anchor a symbol, `{path}#<symbol>`, with `reaffirm --anchor`",
                        ))
                continue
            moved = []
            if not hashed and digest:
                base = os.path.basename(path)
                for candidate in tracked:
                    if os.path.basename(candidate) != base:
                        continue
                    text = read(os.path.join(root, candidate))
                    if text is not None and normalised_hash(text) == digest:
                        moved.append(candidate)
            if len(moved) == 1:
                found.append(_finding(
                    "F6", key,
                    f"the anchor {path} is not tracked; moved to {moved[0]}",
                    repair={"from": path, "to": moved[0]},
                ))
            else:
                found.append(_finding(
                    "F6", key,
                    f"the anchor {target} is not tracked: re-anchor by hand and pass every target "
                    "to keep with `--anchor` when running `reaffirm`.",
                    repair={"from": target, "to": None},
                ))
    return found


def _supersedes(doc, key):
    pattern = re.compile(r"(?<![\w-])" + re.escape(key) + r"(?![\w-])")
    return any(
        pattern.search(line)
        for line in (doc.get("body") or "").splitlines()
        if line.lstrip().startswith("**Supersedes:**")
    )


def _supersede_findings(docs):
    found = []
    for doc in docs:
        if doc.get("status") != "superseded" or _has(doc, "**Superseded by:**"):
            continue
        key = key_of(doc)
        successors = [key_of(d) for d in docs if d is not doc and _supersedes(d, key)]
        if len(successors) == 1:
            found.append(_finding(
                "F7", key,
                f"superseded with no `**Superseded by:**` line; {successors[0]} names it: heal adds the link",
                repair={"successor": successors[0]},
            ))
        else:
            found.append(_finding(
                "F7", key,
                "superseded with no `**Superseded by:**` line and no single successor: add the line with `edit`",
            ))
    return found


def _shared_findings(docs):
    holders = {}
    for doc in docs:
        if _kind(doc) == "decision" and _in_force(doc):
            for target in dict.fromkeys(t for t, _ in anchors(doc)):
                holders.setdefault(target, []).append(key_of(doc))
    return [
        _finding(
            "F10", keys[0],
            f"{' and '.join(keys)} are both in force and anchor {target}: review whether one replaces the other",
            note=True,
        )
        for target, keys in sorted(holders.items())
        if len(keys) > 1
    ]


def _scan_findings(docs, tracked, read, root):
    box = _box_dir()
    ended = [key_of(d) for d in docs if d.get("status") in ENDED]
    cite = None
    if ended:
        names = "|".join(re.escape(k) for k in ended)
        cite = re.compile(rf"\[\[({names})(?=[\]|#])|{re.escape(box)}/({names})\.md")
    found = []
    skip = set(NOT_CITATIONS)
    for path in sorted(tracked):
        if is_evidence(path) or path.startswith(box + "/") or path in skip:
            continue
        text = read(os.path.join(root, path))
        if text is None or len(text) > MAX_BYTES:
            continue
        if cite:
            for key in dict.fromkeys(m.group(1) or m.group(2) for m in cite.finditer(text)):
                found.append(_finding(
                    "F8", path, f"cites {key}, which is ended: point it at the successor or the convention",
                ))
        if "adrs/" not in text:
            continue
        cited = []
        for match in OLD_ADR.finditer(text):
            if text.endswith("git log --all -- ", 0, match.start()):
                continue
            line_start = text.rfind("\n", 0, match.start()) + 1
            if text[line_start:match.start()].lstrip().startswith("<!-- audit-doc-refs:ignore-refs"):
                continue
            note = DELETED_NOTE.match(text, match.end())
            if note and note.group(1) == match.group(0):
                continue
            if match.group(0) not in cited:
                cited.append(match.group(0))
        if cited:
            shown = ", ".join(cited[:3]) + (f" and {len(cited) - 3} more" if len(cited) > 3 else "")
            found.append(_finding(
                "F9", path,
                f"cites {shown}: repoint to the entry of the box, or add `(deleted; git log --all -- <path> finds it)`",
            ))
    return found


def _limit_text(root, read):
    """The readme text that sets the limit: the box's own, else the template's, which the box inherits."""
    own = read(os.path.join(root, _box_dir(), "readme.md")) or ""
    if LINE_LIMIT.search(own):
        return own
    return read(os.path.join(root, TEMPLATE_README)) or own


def findings(root, docs, tracked, read=read_text):
    """Every finding for `docs` (the entries read in full), the tracked paths and a reader.

    `read(absolute_path)` returns the text, or None for a missing, binary or non-UTF-8 file.
    Pure apart from `read`.
    """
    limit = line_limit(_limit_text(root, read))
    return (
        _entry_findings(docs)
        + _anchor_findings(docs, tracked, read, root, limit)
        + _supersede_findings(docs)
        + _shared_findings(docs)
        + _scan_findings(docs, tracked, read, root)
    )


def main(argv=None):
    root = os.environ.get("CODESCOUT_PROJECT") or os.getcwd()
    try:
        found = findings(root, entries(root), tracked_paths(root))
    except Refusal as e:
        print(f"{REFUSAL}{e}")
        return 2
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    for f in found:
        detail = f.text
        if f.code == "F6" and f.repair["to"]:
            collection = shlex.quote(codescout.box.key())
            detail += f". Run `codescout box {collection} heal --dry-run` to preview the repair."
        print(f"{'note: ' if f.note else ''}{f.code} {f.entry}: {detail}")
    return 1 if any(not f.note for f in found) else 0


if __name__ == "__main__":
    sys.exit(main())
