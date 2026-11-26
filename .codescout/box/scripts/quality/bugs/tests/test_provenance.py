"""Tests for the `provenance` verb of the `bugs` box.

The verb is loaded by path, with a fake `codescout` module in `sys.modules`: no test runs a real
binary, git or the real ledger. The fake `box.edit` mirrors the core: `old` must occur exactly once
in the body, and the body it rewrote is what the next read returns, so a test reads back what the
verb wrote.
"""
import importlib.util
import io
import sys
import types
from pathlib import Path

import pytest

# The repository root: the nearest folder above this test that holds `Cargo.toml`, at any depth.
ROOT = next((p for p in Path(__file__).resolve().parents if (p / "Cargo.toml").is_file()), None)
assert ROOT is not None, f"no folder above {__file__} holds Cargo.toml"
VERB_PATH = Path(__file__).resolve().parent.parent / "provenance.py"
DOCTOR_PATH = ROOT / "src" / "librarian" / "tools" / "doctor.rs"
BOX_DIR = "docs/boxes/quality/bugs"
KEY = "2026-11-23-a-bug"
REFUSAL = "NOT DONE — "
SHA_A, PID_A = "a" * 40, "1" * 40
SHA_B, PID_B = "b" * 40, "2" * 40
SHA_C, PID_C = "c" * 40, "3" * 40
BODY = "**Summary:** s\n\n**Fix:** f\n"


def section(*pairs, branch="experiments"):
    lines = ["## Fix provenance", ""]
    for sha, patch_id in pairs:
        lines += [f"- **SHA:** `{sha}` (`{branch}`)", f"- **patch-id:** `{patch_id}`"]
    return "\n".join(lines)


class FakeCodescout(types.ModuleType):
    """A stand-in for the helper module: answers from what the test set, records every edit."""

    class CodescoutError(Exception):
        pass

    def __init__(self):
        super().__init__("codescout")
        fake = self
        self.body = BODY
        self.entry_kind = "bug"
        # The row of a project-scope `doc find` (the derived read): a key and a path relative to the
        # checkout, no `id` and no `abs_path`.
        self.rows = [
            {
                "key": KEY,
                "kind": "entry",
                "rel_path": f"{BOX_DIR}/{KEY}.md",
                "status": "open",
                "title": "a bug",
                "updated_at": 1,
            }
        ]
        self.gets = []
        self.finds = []
        self.edits = []
        self.patch_ids = {
            "a1": (SHA_A, PID_A),
            "b2": (SHA_B, PID_B),
            "a1x": (SHA_A, PID_A),
            "c3": (SHA_C, PID_C),
        }
        self.current_branch = "experiments"
        # The entry status that `doc get` answers with (`None`: the answer has no status) and the
        # status classes of the collection readme; `status_edits` records every `edit(status=...)`.
        self.status = None
        self.statuses = {
            "open": "open",
            "taken": "open",
            "landed": "open",
            "blocked": "deferred",
            "fixed": "terminal",
        }
        self.collection_rows = [{"key": "bugs-readme", "kind": "collection"}]
        self.status_edits = []
        self.status_refusal = None

        class Doc:
            def find_iter(self, *, page=200, **filters):
                if "eq" in filters["filter"]["rel_path"]:
                    assert filters["filter"]["rel_path"]["eq"] == f"{BOX_DIR}/readme.md"
                    return iter(fake.collection_rows)
                fake.finds.append(filters)
                tail = filters["filter"]["rel_path"]["contains"]
                return iter(
                    [
                        r
                        for r in fake.rows
                        if tail in (r.get("abs_path") or r.get("rel_path") or "")
                    ]
                )

            def get(self, **args):
                if args["id"] == "bugs-readme":
                    return {"id": "bugs-readme", "extra": {"statuses": fake.statuses}}
                fake.gets.append(args)
                got = {"id": args["id"], "extra": {"entry_kind": fake.entry_kind}, "body": fake.body}
                if fake.status is not None:
                    got["status"] = fake.status
                return got

        class Box:
            def key(self):
                return "bugs"

            def dir(self):
                return BOX_DIR

            def edit(self, entry, old=None, new=None, *, status=None):
                if status is not None:
                    if fake.status_refusal is not None:
                        raise fake.status_refusal
                    fake.status_edits.append((entry, status))
                    fake.status = status
                    return entry
                count = fake.body.count(old)
                if count != 1:
                    raise fake.CodescoutError(f"`old` occurs {count} times in the body")
                fake.edits.append((entry, old, new))
                fake.body = fake.body.replace(old, new, 1)
                return entry

        class Git:
            def patch_id(self, sha):
                found = fake.patch_ids.get(sha)
                if found is None:
                    raise fake.CodescoutError(f"{sha} does not name a commit")
                if isinstance(found, Exception):
                    raise found
                return found

            def branch(self):
                if isinstance(fake.current_branch, Exception):
                    raise fake.current_branch
                return fake.current_branch

        self.doc = Doc()
        self.box = Box()
        self.git = Git()


@pytest.fixture
def world(monkeypatch):
    fake = FakeCodescout()
    monkeypatch.setitem(sys.modules, "codescout", fake)
    spec = importlib.util.spec_from_file_location("bugs_provenance_under_test", VERB_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    fake.verb = module
    return fake


def run(world, monkeypatch, capsys, *args):
    monkeypatch.setattr(sys, "argv", ["provenance.py", *args])
    monkeypatch.setattr(sys, "stdin", io.StringIO(""))
    code = world.verb.main()
    return code, capsys.readouterr().out


def test_the_first_run_appends_the_section_after_the_last_line(world, monkeypatch, capsys):
    code, out = run(world, monkeypatch, capsys, KEY, "a1")
    assert (code, out) == (0, KEY + "\n")
    assert [e[0] for e in world.edits] == [KEY]
    assert world.body == BODY + "\n" + section((SHA_A, PID_A)) + "\n"

def test_a_derived_row_with_a_key_and_no_id_or_abs_path_finds_the_entry(world, monkeypatch, capsys):
    # The shape that the real helper returns for a project-scope find. A fake that answered with an
    # `id` and an `abs_path` let the verb refuse every entry of the box and stay green.
    assert set(world.rows[0]) == {"key", "kind", "rel_path", "status", "title", "updated_at"}
    code, out = run(world, monkeypatch, capsys, KEY, "a1")
    assert (code, out) == (0, KEY + "\n")
    assert world.gets == [{"id": KEY, "full": True}]


def test_a_row_with_an_id_and_an_abs_path_still_finds_the_entry(world, monkeypatch, capsys):
    world.rows = [{"id": "e1", "abs_path": f"/repo/{BOX_DIR}/{KEY}.md", "title": "a bug"}]
    code, out = run(world, monkeypatch, capsys, KEY, "a1")
    assert (code, out) == (0, KEY + "\n")
    assert world.gets == [{"id": "e1", "full": True}]

def plain_section(*pairs, branch="experiments"):
    """The form that the bugs readme prescribes: bare values, a short SHA, the branch in brackets."""
    lines = ["## Fix provenance", ""]
    for sha, patch_id in pairs:
        lines += [f"- **SHA:** {sha[:9]} ({branch})", f"- **patch-id:** {patch_id}"]
    return "\n".join(lines)


def test_a_pair_written_bare_as_the_readme_prescribes_is_kept_on_a_rerun(world, monkeypatch, capsys):
    world.body = BODY + "\n" + plain_section((SHA_A, PID_A)) + "\n"
    before = world.body
    world.current_branch = "a-worktree-branch"
    code, _ = run(world, monkeypatch, capsys, KEY, "a1")
    assert code == 0
    # Nothing is rewritten: the SHA stays short, the branch is not the one the run happened on.
    assert world.body == before
    assert "a-worktree-branch" not in world.body


# The verb names the collection it runs in, so one copy serves a `bugs` collection in any box.
def test_the_refusal_names_the_address_the_verb_runs_under(world, monkeypatch, capsys):
    monkeypatch.setattr(world.box, "key", lambda: "other/bugs")
    code, out = run(world, monkeypatch, capsys)
    assert code == 2
    assert "codescout box other/bugs provenance <entry-key> <sha>..." in out


def test_a_bare_pair_that_the_run_does_not_name_is_refused_and_not_dropped(
    world, monkeypatch, capsys
):
    world.body = BODY + "\n" + plain_section((SHA_A, PID_A)) + "\n"
    before = world.body
    code, out = run(world, monkeypatch, capsys, KEY, "b2")
    assert code == 2 and out.startswith(REFUSAL) and SHA_A[:9] in out, out
    assert world.body == before and world.edits == []


def test_a_bare_pair_and_a_new_commit_give_both_pairs_and_the_bare_one_stays_as_written(
    world, monkeypatch, capsys
):
    world.body = BODY + "\n" + plain_section((SHA_A, PID_A)) + "\n"
    code, _ = run(world, monkeypatch, capsys, KEY, "a1", "b2")
    assert code == 0
    assert f"- **SHA:** {SHA_A[:9]} (experiments)\n- **patch-id:** {PID_A}" in world.body
    assert f"- **SHA:** `{SHA_B}` (`experiments`)\n- **patch-id:** `{PID_B}`" in world.body
    assert world.body.count("## Fix provenance") == 1

@pytest.mark.parametrize(
    "lines",
    [
        # The state the doctor reports as a missing patch-id: a SHA bullet and nothing after it.
        [f"- **SHA:** `{SHA_A}` (`experiments`)"],
        # A blank line between the two bullets of one pair.
        [f"- **SHA:** `{SHA_A}` (`experiments`)", "", f"- **patch-id:** `{PID_A}`"],
        # The patch-id before its SHA.
        [f"- **patch-id:** `{PID_A}`", f"- **SHA:** `{SHA_A}` (`experiments`)"],
    ],
    ids=["no-patch-id", "blank-between", "patch-id-first"],
)
def test_a_recorded_commit_that_the_run_does_not_name_is_refused_whatever_the_shape_of_its_bullets(
    world, monkeypatch, capsys, lines
):
    world.body = BODY + "\n## Fix provenance\n\n" + "\n".join(lines) + "\n"
    before = world.body
    code, out = run(world, monkeypatch, capsys, KEY, "b2")
    assert code == 2 and out.startswith(REFUSAL) and SHA_A[:9] in out, out
    assert world.body == before and world.edits == []


@pytest.mark.parametrize(
    "sha_line",
    [
        f"- **SHA:** {SHA_A[:9]}, experiments",
        f"- **SHA:** **{SHA_A[:9]}** (experiments)",
        f"- **SHA:** [{SHA_A[:9]}](https://example.test/c) (experiments)",
        f"- **SHA:** commit {SHA_A[:9]}",
        f"- **SHA:** `{SHA_A[:9]}`(`experiments`)",
    ],
    ids=["comma", "bold", "link", "word", "no-space"],
)
def test_the_sha_of_a_bullet_is_the_first_run_of_hex_whatever_surrounds_it(
    world, monkeypatch, capsys, sha_line
):
    world.body = BODY + "\n## Fix provenance\n\n" + sha_line + f"\n- **patch-id:** {PID_A}\n"
    before = world.body
    code, out = run(world, monkeypatch, capsys, KEY, "a1")
    # The same commit again is no refusal ("records aaaaaaaaa,, which you did not name"), and the
    # bullets stay as the person wrote them.
    assert code == 0, out
    assert world.body == before








@pytest.mark.parametrize("body", ["x\ny", "x\ny\n", "x\ny\n\n\n\n"], ids=["no-final-newline", "one", "blanks"])
def test_exactly_one_blank_line_separates_the_old_text_from_the_new_section(
    world, monkeypatch, capsys, body
):
    world.body = body
    code, _ = run(world, monkeypatch, capsys, KEY, "a1")
    assert code == 0
    assert "y\n\n## Fix provenance" in world.body
    assert "\n\n\n## Fix provenance" not in world.body


def test_the_second_run_replaces_the_pair_and_keeps_the_prose_after_it(world, monkeypatch, capsys):
    world.body = (
        "**Summary:** s\n\n" + section(("c" * 40, "3" * 40)) + "\n\n**Resume:** wait for the review.\n"
    )
    code, _ = run(world, monkeypatch, capsys, KEY, "a1", "--replace")
    assert code == 0
    assert world.body.count("## Fix provenance") == 1
    assert "c" * 40 not in world.body and "3" * 40 not in world.body
    assert section((SHA_A, PID_A)) in world.body
    assert world.body.endswith("\n\n**Resume:** wait for the review.\n")
    [(_, old, _)] = world.edits
    assert old == section(("c" * 40, "3" * 40))


def test_two_shas_give_two_pairs_in_the_order_given_and_the_same_sha_twice_gives_one(
    world, monkeypatch, capsys
):
    run(world, monkeypatch, capsys, KEY, "b2", "a1")
    assert section((SHA_B, PID_B), (SHA_A, PID_A)) in world.body

    world.body = BODY
    world.edits.clear()
    run(world, monkeypatch, capsys, KEY, "a1", "a1x")
    assert world.body.count("- **SHA:**") == 1


def test_a_quoted_section_inside_a_fence_is_left_alone(world, monkeypatch, capsys):
    quoted = "```\n" + section(("d" * 40, "4" * 40)) + "\n```\n"
    world.body = "**Fix:** f\n\nThe grammar reads:\n\n" + quoted
    code, _ = run(world, monkeypatch, capsys, KEY, "a1")
    assert code == 0
    assert quoted in world.body
    assert world.body.count("## Fix provenance") == 2
    assert world.body.endswith(section((SHA_A, PID_A)) + "\n")
    [(_, old, _)] = world.edits
    assert "d" * 40 not in old


def test_a_fenced_quote_does_not_hide_a_real_section_below_it(world, monkeypatch, capsys):
    quoted = "```\n" + section(("d" * 40, "4" * 40)) + "\n```\n"
    world.body = quoted + "\n" + section(("c" * 40, "3" * 40)) + "\n"
    run(world, monkeypatch, capsys, KEY, "a1", "--replace")
    assert quoted in world.body
    assert "c" * 40 not in world.body
    assert section((SHA_A, PID_A)) in world.body


def read_pairs(body):
    """A reader of the two prefixes `structured_fix_pointers` reads (`doctor.rs`)."""
    pairs, in_fence = [], False
    for line in body.splitlines():
        t = line.lstrip()
        if t.startswith("```"):
            in_fence = not in_fence
        elif in_fence:
            continue
        elif t.startswith("- **SHA:**"):
            pairs.append([t.split("`")[1], None])
        elif t.startswith("- **patch-id:**") and pairs and pairs[-1][1] is None:
            pairs[-1][1] = t.split("`")[1]
    return [tuple(p) for p in pairs]


def test_the_section_is_read_back_by_the_two_prefixes_the_check_reads(world, monkeypatch, capsys):
    run(world, monkeypatch, capsys, KEY, "b2", "a1")
    assert read_pairs(world.body) == [(SHA_B, PID_B), (SHA_A, PID_A)]
    source = DOCTOR_PATH.read_text(encoding="utf-8")
    assert 'strip_prefix("- **SHA:**")' in source
    assert 'strip_prefix("- **patch-id:**")' in source


def test_the_entry_is_found_by_its_exact_key_under_the_box_folder(world, monkeypatch, capsys):
    run(world, monkeypatch, capsys, KEY, "a1")
    assert world.finds == [{"filter": {"rel_path": {"contains": f"{BOX_DIR}/{KEY}.md"}}}]


def test_the_branch_flag_overrides_the_helper(world, monkeypatch, capsys):
    world.current_branch = world.CodescoutError("HEAD is detached")
    code, _ = run(world, monkeypatch, capsys, KEY, "a1", "--branch", "release")
    assert code == 0
    assert section((SHA_A, PID_A), branch="release") in world.body


REFUSALS = {
    "no-arguments": ([], None),
    "no-sha": ([KEY], None),
    "unknown-option": ([KEY, "a1", "--bogus"], None),
    "unknown-entry": (["no-such-key", "a1"], None),
    "not-a-bug": ([KEY, "a1"], "friction"),
    "sha-does-not-resolve": ([KEY, "bad"], None),
    "merge-has-no-patch-id": ([KEY, "merge"], None),
    "detached-head": ([KEY, "a1"], None),
}


@pytest.mark.parametrize("name", list(REFUSALS))
def test_a_refusal_prints_not_done_exits_2_and_never_calls_edit(world, monkeypatch, capsys, name):
    args, entry_kind = REFUSALS[name]
    if entry_kind:
        world.entry_kind = entry_kind
    world.patch_ids["bad"] = world.CodescoutError("bad does not name a commit")
    world.patch_ids["merge"] = world.CodescoutError("commit 1234 has no patch-id")
    if name == "detached-head":
        world.current_branch = world.CodescoutError("HEAD is detached")
    code, out = run(world, monkeypatch, capsys, *args)
    assert code == 2
    assert out.startswith(REFUSAL)
    assert world.edits == [] and world.body == BODY
    if name == "detached-head":
        assert "--branch" in out
    if name == "merge-has-no-patch-id":
        assert "no patch-id" in out


def test_an_empty_body_is_refused(world, monkeypatch, capsys):
    world.body = "\n\n"
    code, out = run(world, monkeypatch, capsys, KEY, "a1")
    assert code == 2 and out.startswith(REFUSAL) and world.edits == []


def test_a_refusal_of_the_core_edit_is_relayed_as_not_done(world, monkeypatch, capsys):
    def refuse(entry, old, new):
        raise world.CodescoutError("entry is read-only here")

    world.box.edit = refuse
    code, out = run(world, monkeypatch, capsys, KEY, "a1")
    assert code == 2
    assert out.startswith(REFUSAL) and "entry is read-only here" in out


ANNOTATED = (
    "**Summary:** s\n\n## Fix provenance\n\n"
    f"- **SHA:** `{SHA_A}` (`experiments`) (part 1, the line numbers)\n"
    f"- **patch-id:** `{PID_A}`\n"
    f"- **SHA:** `{SHA_C}` (`experiments`) (part 2)\n"
    f"- **patch-id:** `{PID_C}`\n\n## References\n"
)


def test_a_rerun_with_the_same_commits_changes_nothing(world, monkeypatch, capsys):
    world.body = ANNOTATED
    code, _ = run(world, monkeypatch, capsys, KEY, "a1", "c3")
    assert code == 0
    assert world.body == ANNOTATED


def test_a_commit_that_stays_keeps_what_a_person_wrote_on_its_bullet(world, monkeypatch, capsys):
    world.body = ANNOTATED
    run(world, monkeypatch, capsys, KEY, "a1", "b2", "--replace")
    assert f"- **SHA:** `{SHA_A}` (`experiments`) (part 1, the line numbers)\n" in world.body
    assert f"- **SHA:** `{SHA_B}` (`experiments`)\n- **patch-id:** `{PID_B}`\n" in world.body
    assert SHA_C not in world.body
    assert world.body.endswith("\n## References\n")


def test_a_wrong_recorded_patch_id_is_corrected_and_the_annotation_stays(
    world, monkeypatch, capsys
):
    world.body = ANNOTATED.replace(PID_A, "0" * 40)
    run(world, monkeypatch, capsys, KEY, "a1", "c3")
    assert world.body == ANNOTATED


def test_a_rerun_that_leaves_out_a_recorded_commit_is_refused_unless_replace_is_given(
    world, monkeypatch, capsys
):
    world.body = ANNOTATED
    code, out = run(world, monkeypatch, capsys, KEY, "a1", "b2")
    assert code == 2 and out.startswith(REFUSAL)
    assert SHA_C[:9] in out and "--replace" in out
    assert world.edits == [] and world.body == ANNOTATED
    code, _ = run(world, monkeypatch, capsys, KEY, "a1", "b2", "--replace")
    assert code == 0
    assert SHA_C not in world.body and SHA_B in world.body


def test_a_recorded_short_sha_counts_as_named_and_keeps_its_note(world, monkeypatch, capsys):
    body = (
        "**Summary:** s\n\n## Fix provenance\n\n"
        f"- **SHA:** `{SHA_A[:9]}` (`experiments`) (the fix)\n"
        f"- **patch-id:** `{PID_A}`\n"
    )
    world.body = body
    code, _ = run(world, monkeypatch, capsys, KEY, "a1")
    assert code == 0
    assert world.body == body


def test_a_blank_line_between_two_pairs_is_one_section_and_makes_no_duplicate(
    world, monkeypatch, capsys
):
    world.body = (
        "**Summary:** s\n\n## Fix provenance\n\n"
        f"- **SHA:** `{SHA_A}` (`experiments`)\n- **patch-id:** `{PID_A}`\n\n"
        f"- **SHA:** `{SHA_C}` (`experiments`)\n- **patch-id:** `{PID_C}`\n\n"
        "**Resume:** r\n"
    )
    code, _ = run(world, monkeypatch, capsys, KEY, "a1", "c3")
    assert code == 0
    assert world.body.count("- **SHA:**") == 2
    assert world.body.endswith("\n\n**Resume:** r\n")


def test_bullets_after_other_text_in_the_section_are_refused_not_duplicated(
    world, monkeypatch, capsys
):
    body = (
        "## Fix provenance\n\nSee the commits below.\n\n"
        f"- **SHA:** `{SHA_A}` (`experiments`)\n- **patch-id:** `{PID_A}`\n"
    )
    world.body = body
    code, out = run(world, monkeypatch, capsys, KEY, "a1")
    assert code == 2 and out.startswith(REFUSAL) and "by hand" in out
    assert world.edits == [] and world.body == body


def test_provenance_sets_landed_on_an_open_entry(world, monkeypatch, capsys):
    world.status = "taken"
    code, out = run(world, monkeypatch, capsys, KEY, "a1")
    assert (code, out) == (0, KEY + "; status landed\n")
    assert world.status_edits == [(KEY, "landed")]
    assert world.status == "landed" and section((SHA_A, PID_A)) in world.body


def test_provenance_leaves_a_terminal_entry_status(world, monkeypatch, capsys):
    world.status = "fixed"
    code, out = run(world, monkeypatch, capsys, KEY, "a1")
    assert (code, out) == (0, KEY + "\n")
    assert world.status_edits == [] and world.status == "fixed"
    assert section((SHA_A, PID_A)) in world.body


def test_provenance_leaves_a_landed_or_non_open_class_status(world, monkeypatch, capsys):
    for status in ("landed", "blocked"):
        world.status, world.body, world.edits = status, BODY, []
        code, out = run(world, monkeypatch, capsys, KEY, "a1")
        assert (code, out) == (0, KEY + "\n")
        assert world.status_edits == [] and world.status == status


def test_a_refused_status_move_says_the_section_is_written(world, monkeypatch, capsys):
    world.status = "open"
    world.status_refusal = world.CodescoutError("status landed is not allowed")
    code, out = run(world, monkeypatch, capsys, KEY, "a1")
    assert code == 1 and out.startswith("FAILED AFTER WRITING — "), (code, out)
    assert not out.startswith(REFUSAL), out
    assert f"the provenance section of {KEY} is written" in out, out
    assert "only the status move to landed failed" in out, out
    assert "status landed is not allowed" in out
    assert section((SHA_A, PID_A)) in world.body


def test_a_readme_row_without_id_or_key_keeps_the_old_behaviour(world, monkeypatch, capsys):
    # The readme row names neither `id` nor `key`: `doc get` raises, and the verb writes the
    # section and moves no status, as before the status move existed.
    world.status = "open"
    world.collection_rows = [{"kind": "collection"}]
    real_get = world.doc.get

    def get(**args):
        if args.get("id") is None:
            raise world.CodescoutError("id or key required")
        return real_get(**args)

    world.doc.get = get
    code, out = run(world, monkeypatch, capsys, KEY, "a1")
    assert (code, out) == (0, KEY + "; the readme of this box is not in the catalog, so the status was not checked\n")
    assert world.status_edits == [] and section((SHA_A, PID_A)) in world.body

def test_a_box_that_does_not_declare_landed_keeps_the_old_behaviour(world, monkeypatch, capsys):
    world.status = "open"
    world.statuses = {"open": "open", "taken": "open", "fixed": "terminal"}
    code, out = run(world, monkeypatch, capsys, KEY, "a1")
    assert (code, out) == (0, KEY + "\n")
    assert world.status_edits == [] and section((SHA_A, PID_A)) in world.body

def test_a_readme_that_is_not_in_the_catalog_is_named_and_the_status_is_kept(world, monkeypatch, capsys):
    world.status = "open"
    world.collection_rows = []
    code, out = run(world, monkeypatch, capsys, KEY, "a1")
    assert code == 0
    assert out == KEY + "; the readme of this box is not in the catalog, so the status was not checked\n"
    assert world.status_edits == [] and section((SHA_A, PID_A)) in world.body



def test_an_entry_status_the_readme_does_not_declare_keeps_its_status(world, monkeypatch, capsys):
    world.status = "mystery"
    code, out = run(world, monkeypatch, capsys, KEY, "a1")
    assert (code, out) == (0, KEY + "\n")
    assert world.status_edits == []
