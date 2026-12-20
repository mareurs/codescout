"""Repoint the citations of documents that moved, in any box: `codescout box repoint '<json>'`.

A move re-keys a document: its path, its key (the file name without `.md`) and its id change, and
every citation of the old name resolves to nothing. This verb rewrites those citations in the
bodies of the live documents of the catalog, through the door `codescout.doc.update`.

Input is one JSON object, as the first argument or on stdin:
    {"moves": {"docs/issues/old-name.md": "docs/boxes/quality/bugs/new-name.md"},
     "ids": {"<old id>": "<new id>"}, "apply": false, "skip": ["docs/plans/busy.md"]}
`moves` is required: each old path maps either to its new path (a 1-to-1 move) or to a
split-ledger object `{"file": "<new notes path>", "entries": {"WIN-38": "<new entry path>"}}`
(either `file` or `entries` may be omitted, but at least one must be given). The old and new keys
come from the file names. `ids` is optional. `apply` is optional and false by default: a dry run
lists what would change, previews each touched line, and writes nothing. `skip` is optional:
documents matching a file suffix or a directory segment listed there are left alone and reported
(a verb cannot run `git`, so a caller that must not touch a document or folder with uncommitted
edits lists them here). `--text moves <file>` reads the moves from a JSON file.

What it rewrites, in one pass (so `a -> b` and `b -> c` do not chain):
- For a 1-to-1 move: the old path, the old key when nothing joins it to a longer name
  (`[[old-key]]`, a bare key), and each old id.
- For a split ledger: entry-qualified citations (`[[old-key:ENTRY]]`, `ENTRY in old-path`,
  `ENTRY in old-key`) rewrite to the target mapped in `entries` (or are left untouched and
  flagged when `ENTRY` is not mapped). Plain occurrences of the old path or key rewrite to `file`
  only when `file` is given; otherwise they are left untouched and flagged.
It never touches frontmatter: a document that names an old path or key there is reported, as is a
document that still names an old key after the rewrite (a relative link such as
`../issues/old-name.md` needs a path that only the author can choose). Archived documents are not
read: rows whose status is `archived`, `superseded`, or `retired`, documents under an `archive/`
directory (outside `docs/boxes/`), and documents whose frontmatter carries `archived:` are skipped.

Output: one line per document (with indented line previews in dry-run mode), then a summary. A
refusal prints `NOT DONE — <reason>`, exit 2.

Duration: a dry run reads every live document (7 s in this repository), and `apply` also writes each
one through the door, so a repository with many documents can take longer than the 30 s default of
`run_command`: pass `timeout_secs` of 300. A call that dies half way is safe to run again, because
a rewritten citation no longer matches: the rerun rewrites only what is left. `apply` prints
`writing N document(s)` before the first write, then one `rewrote` line per document as it is written.

Maintain it as any verb (see `.codescout/harness.md`, "Add a verb"): its test is
`docs/boxes/scripts/tests/test_repoint.py`.
"""
import os
import re
import sys

import codescout

REFUSAL = "NOT DONE — "
ARCHIVED_STATUSES = ("archived", "superseded", "retired")
ENTRY_ID_RE = r"[A-Z][A-Z0-9]*-\d+"
PREVIEW_MAX_CHARS = 200


class Refusal(Exception):
    """The verb refuses to run; the message is the reason."""


def string_map(data, name, required):
    value = data.get(name)
    if value is None and not required:
        return {}
    if not isinstance(value, dict) or (required and not value):
        raise Refusal(f"`{name}` must be a JSON object that maps a name to a name" + (", and not empty" if required else ""))
    if not all(isinstance(k, str) and isinstance(v, str) and k and v for k, v in value.items()):
        raise Refusal(f"every key and value of `{name}` must be a non-empty string")
    return value


def parse_moves(data):
    value = data.get("moves")
    if not isinstance(value, dict) or not value:
        raise Refusal("`moves` must be a non-empty JSON object")
    plain = {}
    splits = {}
    for old, target in value.items():
        if not isinstance(old, str) or not old:
            raise Refusal("every key of `moves` must be a non-empty string")
        if isinstance(target, str):
            if not target:
                raise Refusal(f"target for `{old}` must be a non-empty string")
            plain[old] = target
        elif isinstance(target, dict):
            file_target = target.get("file")
            entries = target.get("entries")
            extra = set(target.keys()) - {"file", "entries"}
            if extra:
                raise Refusal(f"split move for `{old}` has unknown key(s): " + ", ".join(sorted(extra)))
            if file_target is not None and (not isinstance(file_target, str) or not file_target):
                raise Refusal(f"split move `file` for `{old}` must be a non-empty string")
            if entries is not None:
                if not isinstance(entries, dict) or not all(
                    isinstance(k, str) and isinstance(v, str) and k and v for k, v in entries.items()
                ):
                    raise Refusal(f"split move `entries` for `{old}` must map non-empty strings to non-empty strings")
            if file_target is None and entries is None:
                raise Refusal(f"split move for `{old}` must give `file`, `entries`, or both")
            splits[old] = {"file": file_target, "entries": dict(entries or {})}
        else:
            raise Refusal(f"target for `{old}` must be a non-empty string or a split-ledger object")
    return plain, splits


def read_input():
    try:
        data, rest = codescout.read_input()
    except codescout.InputError as e:
        raise Refusal(str(e))
    if rest:
        raise Refusal("unexpected argument(s): " + " ".join(rest))
    plain_moves, split_moves = parse_moves(data)
    ids = string_map(data, "ids", False)
    apply = data.get("apply", False)
    if not isinstance(apply, bool):
        raise Refusal("`apply` must be true or false")
    skip = data.get("skip", [])
    if not isinstance(skip, list) or not all(isinstance(s, str) and s for s in skip):
        raise Refusal("`skip` must be a list of non-empty path strings")
    return plain_moves, split_moves, ids, apply, skip


def stem(path):
    base = path.rstrip("/").rsplit("/", 1)[-1]
    return base[:-3] if base.endswith(".md") else base


def build(moves, ids):
    """The three maps of one pass: whole paths, keys, ids."""
    paths = dict(moves)
    keys = {stem(old): stem(new) for old, new in moves.items() if stem(old) != stem(new)}
    return paths, keys, dict(ids)


def alternatives(names):
    return "|".join(re.escape(n) for n in sorted(names, key=len, reverse=True))


def patterns(paths, keys, ids):
    """The rewrite pattern, and the pattern that finds a key the rewrite left behind."""
    parts = []
    if paths:
        parts.append(r"(?<![\w-])(?:%s)" % alternatives(paths))
    if keys:
        parts.append(r"(?<![\w/.-])(?:%s)" % alternatives(keys))
    if ids:
        parts.append(r"(?<![\w-])(?:%s)" % alternatives(ids))
    rewrite = re.compile("(?:" + "|".join(parts) + r")(?![\w-])")
    left = [*paths, *keys]
    leftover = re.compile("(?:" + alternatives(left) + r")(?![\w-])") if left else None
    return rewrite, leftover


def split(text):
    """The frontmatter and the body of a document; `None` for the frontmatter when there is none."""
    if text.startswith("---\n"):
        parts = text.split("---\n", 2)
        if len(parts) == 3:
            return parts[1], parts[2]
    return None, text


def in_archive_dir(path):
    """True when `path` sits under an `archive/` directory outside `docs/boxes/`."""
    norm = path.replace("\\", "/")
    parts = [p for p in norm.split("/") if p]
    dirs = parts[:-1]
    for i in range(len(dirs) - 1):
        if dirs[i] == "docs" and dirs[i + 1] == "boxes":
            return False
    return "archive" in dirs


def is_skipped(abs_path, skip):
    """Match a skip entry against a file suffix or a directory segment boundary."""
    norm = abs_path.replace("\\", "/")
    for raw in skip:
        s = raw.replace("\\", "/").rstrip("/")
        if not s:
            continue
        if s.startswith("/"):
            if norm == s or norm.startswith(s + "/"):
                return True
        else:
            if (
                norm == s
                or norm.endswith("/" + s)
                or norm.startswith(s + "/")
                or ("/" + s + "/") in norm
            ):
                return True
    return False


def build_split_matcher(plain_moves, split_moves, ids):
    """Build a single-pass matcher handling 1-to-1 moves, split ledgers, and ids.

    Returns (rewrite_fn, check_re, leftover_re).
    `rewrite_fn(body)` returns `(new_body, count, unmapped_notes)`.
    """
    paths, keys, idmap = build(plain_moves, ids)
    table = {**paths, **keys, **idmap}

    split_by_path = {}
    split_by_key = {}
    all_entry_ids = set()
    for old_path, spec in split_moves.items():
        old_key = stem(old_path)
        split_by_path[old_path] = spec
        split_by_key[old_key] = spec
        all_entry_ids.update(spec["entries"].keys())

    entry_alts = [ENTRY_ID_RE]
    if all_entry_ids:
        entry_alts.insert(0, alternatives(all_entry_ids))
    entry_pat = "(?:" + "|".join(entry_alts) + ")"

    branches = []
    if split_by_key:
        skeys = alternatives(split_by_key)
        branches.append(rf"(?P<wikilink>\[\[(?P<wl_key>{skeys}):(?P<wl_entry>{entry_pat})\]\])")
    if split_by_path or split_by_key:
        srefs = []
        if split_by_path:
            srefs.append(alternatives(split_by_path))
        if split_by_key:
            srefs.append(alternatives(split_by_key))
        sref_pat = "(?:" + "|".join(sorted(srefs, key=len, reverse=True)) + ")"
        branches.append(rf"(?P<in_entry>{entry_pat})(?P<in_sep>\s+in\s+)(?P<in_ref>{sref_pat})(?![\w-])")
        # Plain references to split sources (only rewritten if `file` is provided).
        if split_by_path:
            branches.append(rf"(?<![\w-])(?P<sp_path>{alternatives(split_by_path)})(?![\w-])")
        if split_by_key:
            branches.append(rf"(?<![\w/.-])(?P<sp_key>{alternatives(split_by_key)})(?![\w-])")

    if paths:
        branches.append(rf"(?<![\w-])(?P<p_path>{alternatives(paths)})(?![\w-])")
    if keys:
        branches.append(rf"(?<![\w/.-])(?P<p_key>{alternatives(keys)})(?![\w-])")
    if idmap:
        branches.append(rf"(?<![\w-])(?P<p_id>{alternatives(idmap)})(?![\w-])")

    combined = re.compile("|".join(branches)) if branches else None
    left = [*paths, *keys]
    for old_path, spec in split_moves.items():
        if spec["file"] is not None:
            left.append(old_path)
            left.append(stem(old_path))
    leftover = re.compile("(?:" + alternatives(left) + r")(?![\w-])") if left else None

    def rewrite_body(body):
        if combined is None:
            return body, 0, []
        count = 0
        unmapped = []

        def repl(m):
            nonlocal count
            groups = m.groupdict()
            if groups.get("wl_key") is not None:
                old_key = groups["wl_key"]
                entry = groups["wl_entry"]
                spec = split_by_key[old_key]
                target = spec["entries"].get(entry)
                if target is None:
                    unmapped.append(f"unmapped split entry `{entry}` in `[[{old_key}:{entry}]]` (not rewritten)")
                    return m.group(0)
                count += 1
                return f"[[{stem(target)}]]"
            if groups.get("in_ref") is not None:
                entry = groups["in_entry"]
                sep = groups["in_sep"]
                ref = groups["in_ref"]
                spec = split_by_path.get(ref) or split_by_key.get(ref)
                target = spec["entries"].get(entry)
                if target is None:
                    unmapped.append(f"unmapped split entry `{entry}` in `{entry}{sep}{ref}` (not rewritten)")
                    return m.group(0)
                count += 1
                is_path = ref in split_by_path
                shown = target if is_path else stem(target)
                return f"{entry}{sep}{shown}"
            if groups.get("sp_path") is not None:
                ref = groups["sp_path"]
                target = split_by_path[ref]["file"]
                if target is None:
                    unmapped.append(f"split source `{ref}` has no `file` target (not rewritten)")
                    return m.group(0)
                count += 1
                return target
            if groups.get("sp_key") is not None:
                ref = groups["sp_key"]
                target = split_by_key[ref]["file"]
                if target is None:
                    unmapped.append(f"split source `{ref}` has no `file` target (not rewritten)")
                    return m.group(0)
                count += 1
                return stem(target)
            token = m.group(0)
            count += 1
            return table[token]

        new_body = combined.sub(repl, body)
        return new_body, count, unmapped

    def find_changed_lines(old_body, new_body):
        lines = []
        for idx, (old_line, new_line) in enumerate(zip(old_body.splitlines(), new_body.splitlines()), start=1):
            if old_line != new_line:
                shown = old_line.strip()
                if len(shown) > PREVIEW_MAX_CHARS:
                    shown = shown[:PREVIEW_MAX_CHARS] + "…"
                lines.append((idx, shown))
        return lines

    return rewrite_body, combined, leftover, find_changed_lines


def git_root(start):
    """The nearest folder at or above `start` that holds `.git` (a folder, or the file of a linked
    worktree), as `lookup_git_root` finds it in the core; `start` itself when there is none."""
    start = os.path.realpath(start) if start else start
    cur = start
    while cur:
        if os.path.exists(os.path.join(cur, ".git")):
            return cur
        parent = os.path.dirname(cur)
        if parent == cur:
            break
        cur = parent
    return start


def run():
    plain_moves, split_moves, ids, apply, skip = read_input()
    rewrite_body, combined, leftover, find_changed_lines = build_split_matcher(plain_moves, split_moves, ids)
    changed, flagged, unreadable, skipped, replaced = [], [], [], [], 0
    root = git_root(os.environ.get("CODESCOUT_PROJECT", ""))
    for row in codescout.doc.find_iter():
        if row.get("status") in ARCHIVED_STATUSES:
            continue
        abs_path = str(row.get("abs_path") or "")
        rel = row.get("rel_path")
        if not abs_path and isinstance(rel, str) and rel and not row.get("repo"):
            # The derived read of an opted-in checkout names a file by `rel_path` only, relative
            # to the git root (a project can be a subfolder of its repository).
            abs_path = os.path.join(root, rel) if root else rel
        if in_archive_dir(abs_path):
            continue
        if is_skipped(abs_path, skip):
            skipped.append(abs_path)
            continue
        try:
            with open(abs_path, encoding="utf-8") as handle:
                text = handle.read()
        except (OSError, UnicodeDecodeError):
            unreadable.append(abs_path)
            continue
        front, body = split(text)
        if front is not None and re.search(r"(?m)^archived:", front):
            continue
        if front is None:
            if (combined and combined.search(body)) or (leftover and leftover.search(body)):
                flagged.append((abs_path, ["has no frontmatter: the door would add one, so it is not rewritten"]))
            continue
        notes = []
        if combined and combined.search(front):
            notes.append("names an old path, key or id in its frontmatter (not rewritten)")
        new_body, count, unmapped = rewrite_body(body)
        notes.extend(dict.fromkeys(unmapped))
        if leftover and leftover.search(new_body):
            notes.append("still names an old key in a form that was not rewritten")
        if count:
            previews = find_changed_lines(body, new_body) if not apply else []
            changed.append((row, abs_path, new_body, count, previews))
            replaced += count
        if notes:
            flagged.append((abs_path, notes))
    if apply and changed:
        print(f"writing {len(changed)} document(s), {replaced} citation(s)")
    for row, abs_path, new_body, count, previews in changed:
        if apply:
            codescout.doc.update(id=row.get("id") or row["key"], patch={"body": new_body})
        print(f"{'rewrote' if apply else 'would rewrite'} {os.path.basename(abs_path)}: {count} citation(s)  [{abs_path}]")
        for lineno, snippet in previews:
            print(f"  L{lineno}: {snippet}")
    for abs_path, notes in flagged:
        for note in notes:
            print(f"not rewritten: {os.path.basename(abs_path)} {note}  [{abs_path}]")
    for abs_path in unreadable:
        print(f"unreadable, skipped: {abs_path}")
    for abs_path in skipped:
        print(f"skipped (named in skip): {os.path.basename(abs_path)}  [{abs_path}]")
    if not changed and not flagged:
        print("nothing to repoint")
    else:
        print(f"{len(changed)} document(s), {replaced} citation(s); {len(flagged)} document(s) need a hand")
    if changed and not apply:
        print('dry run: pass {"apply": true} to write')


def main():
    try:
        run()
    except Refusal as e:
        print(f"{REFUSAL}{e}")
        return 2
    except codescout.CodescoutError as e:
        print(f"{REFUSAL}codescout failed: {e}")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
