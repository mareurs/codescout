"""Tests for `compose.py` and for the helpers it uses: the segment cutter, the anchor splitter and the drift reader.

Fragment files are real files under `tmp_path`; `CODESCOUT_PROJECT` points at it.
"""
import pytest

ANCHOR_HASH = " sha256:0"
FILE = (
    "<!-- @surface s -->\n"
    "<!-- @seg sa -->\nTEXT OF A\n"
    "<!-- @seg sb -->\nTEXT OF B\n"
    "<!-- @end -->\n"
)


@pytest.fixture
def proj(tmp_path, monkeypatch):
    monkeypatch.setenv("CODESCOUT_PROJECT", str(tmp_path))
    (tmp_path / "src").mkdir()
    (tmp_path / "src" / "p.md").write_text(FILE, encoding="utf-8")
    return tmp_path


def feature(fake, key):
    fake.add(key, f"Feature {key}", kind="feature")


def frag(fake, key, anchor, provides=(), requires=(), part_of=("S1",), conflicts=(), status="current"):
    fake.add(key, f"Fragment {key}", anchors=[anchor + ANCHOR_HASH], status=status)
    for rel, targets in (("provides", provides), ("requires", requires), ("part_of", part_of), ("conflicts_with", conflicts)):
        for t in targets:
            fake.link(key, rel, t)


def test_segment_text_follows_the_rust_rules(fake):
    pg = fake.load("compose").pg
    text = (
        "<!-- @seg a -->\nline a\n"
        "  <!-- @seg b -->\nB1\n"
        "B2 quotes `<!-- @seg x -->` inline\n"
        "<!-- @seg c <!-- d -->\nstill b\n"
        "<!-- @end -->\nafter\n"
    )
    assert pg.segment_text(text, "a") == "line a\n"
    assert pg.segment_text(text, "b") == "B1\nB2 quotes `<!-- @seg x -->` inline\n<!-- @seg c <!-- d -->\nstill b\n"
    for gone in ("x", "c <!-- d"):
        with pytest.raises(pg.SegmentNotFound):
            pg.segment_text(text, gone)
    assert pg.segment_text("<!-- @seg a -->\r\nx\r\ny\r\n<!-- @end -->\r\n", "a") == "x\r\ny\r\n"
    assert pg.segment_text("<!-- @seg a -->\nlast", "a") == "last"
    assert pg.segment_text("<!-- @seg a -->\nx\n<!-- @surface s -->\ny\n", "a") == "x\n"
    with pytest.raises(pg.SegmentAmbiguous) as caught:
        pg.segment_text("<!-- @seg a -->\nx\n<!-- @surface s -->\n<!-- @seg b -->\n<!-- @seg a -->\n", "a")
    assert caught.value.lines == [1, 5]


# The Unicode `White_Space` property, which Rust's `str::trim` removes; written out here and not read from Python.
RUST_WHITE_SPACE = "\t\x0b\x0c\r \x85\xa0\u1680" + "".join(chr(c) for c in range(0x2000, 0x200B)) + "\u2028\u2029\u202f\u205f\u3000"


@pytest.mark.parametrize("space", RUST_WHITE_SPACE)
def test_a_marker_line_is_trimmed_of_each_space_that_rust_trims(fake, space):
    pg = fake.load("compose").pg
    assert pg.segment_text(f"{space}<!-- @seg a -->{space}\nbody\n", "a") == "body\n"


@pytest.mark.parametrize("control", "\x1c\x1d\x1e\x1f")
def test_a_separator_control_is_no_space_to_rust_so_it_does_not_trim_a_marker_line(fake, control):
    """Python's `str.strip` removes these four, Rust's `str::trim` does not: a line wrapped in one is no marker."""
    pg = fake.load("compose").pg
    for wrapped in (f"{control}<!-- @seg a -->\nbody\n", f"<!-- @seg a -->{control}\nbody\n"):
        with pytest.raises(pg.SegmentNotFound):
            pg.segment_text(wrapped, "a")


def test_split_anchor_cuts_the_hash_and_the_fragment(fake):
    pg = fake.load("compose").pg
    assert pg.split_anchor("src/p.md#@sa sha256:abc") == ("src/p.md", "@sa")
    assert pg.split_anchor("src/x.rs#CONST sha256:abc") == ("src/x.rs", "CONST")
    assert pg.split_anchor("src/x.md sha256:abc") == ("src/x.md", None)


def test_compose_prints_one_fragment_per_feature_with_anchor_and_text(fake, proj, capsys):
    feature(fake, "F1")
    feature(fake, "F2")
    frag(fake, "a", "src/p.md#@sa", provides=["F1"])
    frag(fake, "b", "src/p.md#@sb", provides=["F2"])
    assert fake.load("compose").main(["F1", "F2"]) == 0
    out = capsys.readouterr().out
    assert out.splitlines()[0] == "compose: 2 features -> 2 fragments"
    assert "F1: a" in out and "F2: b" in out
    a, b = out.index("== a — src/p.md#@sa\nTEXT OF A\n"), out.index("== b — src/p.md#@sb\nTEXT OF B\n")
    assert a < b


def test_requires_are_added_before_the_fragment_that_needs_them(fake, proj, capsys):
    feature(fake, "F1")
    frag(fake, "r", "src/p.md#@sb")
    frag(fake, "a", "src/p.md#@sa", provides=["F1"], requires=["r"])
    assert fake.load("compose").main(["F1"]) == 0
    out = capsys.readouterr().out
    assert out.index("== r —") < out.index("== a —")
    assert out.splitlines()[0] == "compose: 1 features -> 2 fragments"


def test_a_fragment_that_gives_two_asked_features_is_printed_once(fake, proj, capsys):
    feature(fake, "F1")
    feature(fake, "F2")
    frag(fake, "a", "src/p.md#@sa", provides=["F1", "F2"])
    assert fake.load("compose").main(["F1", "F2"]) == 0
    out = capsys.readouterr().out
    assert out.count("== a —") == 1
    assert out.splitlines()[0] == "compose: 2 features -> 1 fragments"


def test_the_provider_in_most_surfaces_wins_and_the_others_are_named(fake, proj, capsys):
    feature(fake, "F")
    frag(fake, "a", "src/p.md#@sa", provides=["F"], part_of=["S1", "S2"])
    frag(fake, "b", "src/p.md#@sb", provides=["F"], part_of=["S1"])
    assert fake.load("compose").main(["F"]) == 0
    out = capsys.readouterr().out
    assert "F: a (also: b)" in out
    assert "== a —" in out and "== b —" not in out


def test_a_tie_goes_to_the_shorter_text_then_the_lower_key(fake, proj, capsys):
    (proj / "src" / "t.md").write_text(
        "<!-- @seg long -->\nsome longer text\n<!-- @seg short -->\nx\n<!-- @seg e1 -->\naa\n<!-- @seg e2 -->\nbb\n",
        encoding="utf-8",
    )
    feature(fake, "F")
    feature(fake, "G")
    frag(fake, "k-long", "src/t.md#@long", provides=["F"])
    frag(fake, "z-short", "src/t.md#@short", provides=["F"])
    frag(fake, "k2", "src/t.md#@e2", provides=["G"])
    frag(fake, "k1", "src/t.md#@e1", provides=["G"])
    assert fake.load("compose").main(["F", "G"]) == 0
    out = capsys.readouterr().out
    assert "F: z-short (also: k-long)" in out
    assert "G: k1 (also: k2)" in out


def test_a_conflict_prints_both_and_the_features_that_pulled_them_and_no_text(fake, proj, capsys):
    feature(fake, "F1")
    feature(fake, "F2")
    frag(fake, "a", "src/p.md#@sa", provides=["F1"])
    frag(fake, "b", "src/p.md#@sb", provides=["F2"])
    fake.link("a", "conflicts_with", "b")
    assert fake.load("compose").main(["F1", "F2"]) == 1
    out = capsys.readouterr().out
    assert "a" in out and "b" in out and "F1" in out and "F2" in out and "conflict" in out
    assert "== " not in out


def test_a_missing_feature_is_named_and_the_rest_composes(fake, proj, capsys):
    feature(fake, "F1")
    feature(fake, "F9")
    frag(fake, "a", "src/p.md#@sa", provides=["F1"])
    assert fake.load("compose").main(["F1", "F9"]) == 1
    out = capsys.readouterr().out
    assert "missing: no live fragment provides F9" in out
    assert "== a — src/p.md#@sa\nTEXT OF A\n" in out


def test_a_requires_cycle_is_a_finding_and_composes_nothing(fake, proj, capsys):
    feature(fake, "F")
    frag(fake, "a", "src/p.md#@sa", provides=["F"])
    frag(fake, "b", "src/p.md#@sb", requires=["a"])
    fake.link("a", "requires", "b")
    assert fake.load("compose").main(["F"]) == 1
    out = capsys.readouterr().out
    assert "requires cycle: a -> b -> a" in out
    assert "== " not in out


def test_a_drifted_fragment_is_printed_and_marked(fake, proj, capsys):
    feature(fake, "F1")
    feature(fake, "F2")
    frag(fake, "a", "src/p.md#@sa", provides=["F1"])
    frag(fake, "b", "src/p.md#@sb", provides=["F2"])
    path = fake.nodes["a"]["rel_path"]
    fake.drift("a")
    assert fake.load("compose").main(["F1", "F2"]) == 1
    out = capsys.readouterr().out
    assert "== a — src/p.md#@sa  DRIFTED — re-read and reaffirm\nTEXT OF A\n" in out
    assert "== b — src/p.md#@sb\n" in out


def test_a_gone_segment_is_named_and_the_rest_composes(fake, proj, capsys):
    feature(fake, "F1")
    feature(fake, "F2")
    frag(fake, "a", "src/p.md#@sa", provides=["F1"])
    frag(fake, "b", "src/p.md#@missing", provides=["F2"])
    assert fake.load("compose").main(["F1", "F2"]) == 1
    out = capsys.readouterr().out
    assert "== b — src/p.md#@missing\nsegment not found" in out
    assert "== a — src/p.md#@sa\nTEXT OF A\n" in out


def test_a_symbol_anchor_prints_where_to_read_it(fake, proj, capsys):
    feature(fake, "F")
    frag(fake, "a", "src/x.rs#CONST", provides=["F"])
    assert fake.load("compose").main(["F"]) == 0
    assert 'read it with symbols(name="CONST", path="src/x.rs", include_body=true)' in capsys.readouterr().out


TEXT_FILE = "docs/boxes/context-engineering/composition/files/k/a.md"


def test_a_text_file_anchor_prints_the_text(fake, proj, capsys):
    feature(fake, "F")
    (proj / "docs/boxes/context-engineering/composition/files/k").mkdir(parents=True)
    (proj / TEXT_FILE).write_text("A text\n", encoding="utf-8")
    frag(fake, "k", TEXT_FILE, provides=["F"])
    assert fake.load("compose").main(["F"]) == 0
    assert f"== k — {TEXT_FILE}\nA text\n\n" in capsys.readouterr().out


def test_a_text_file_is_counted_by_its_length_and_a_whole_file_anchor_is_not(fake, proj):
    (proj / "docs/boxes/context-engineering/composition/files/k").mkdir(parents=True)
    (proj / TEXT_FILE).write_text("A text\n", encoding="utf-8")
    frag(fake, "k", TEXT_FILE)
    frag(fake, "w", "src/p.md")
    frag(fake, "g", "docs/boxes/context-engineering/composition/files/k/gone.md")
    graph = fake.load("compose")
    pg = graph.pg
    g = pg.Graph()
    assert graph.text_length(g.node("k")) == len("A text\n")
    assert graph.text_length(g.node("w")) == float("inf")
    assert graph.text_length(g.node("g")) == float("inf")


def test_a_gone_text_file_is_named(fake, proj, capsys):
    feature(fake, "F")
    frag(fake, "k", TEXT_FILE, provides=["F"])
    assert fake.load("compose").main(["F"]) == 1
    assert f"== k — {TEXT_FILE}\nfile not readable: " in capsys.readouterr().out


@pytest.mark.parametrize(
    "path",
    ["docs/other/k/a.md", "docs/xfiles/k/a.md", "docs/files/a.md", "docs/files/k/sub/a.md", "docs/files/k/a.txt", "docs/files/k/.md"],
)
def test_a_file_anchor_that_is_not_a_text_file_prints_where_to_read_it(fake, proj, capsys, path):
    feature(fake, "F")
    frag(fake, "a", path, provides=["F"])
    assert fake.load("compose").main(["F"]) == 0
    assert f'read it with read_file(path="{path}")' in capsys.readouterr().out


def test_a_non_live_fragment_is_not_chosen(fake, proj, capsys):
    feature(fake, "F")
    frag(fake, "a", "src/p.md#@sa", provides=["F"], status="dropped")
    assert fake.load("compose").main(["F"]) == 1
    out = capsys.readouterr().out
    assert "missing: no live fragment provides F" in out
    assert "== " not in out


def test_a_word_that_is_no_feature_is_refused(fake, proj, capsys):
    frag(fake, "a", "src/p.md#@sa")
    fake.list_entries("a")
    assert fake.load("compose").main(["a"]) == 2
    out = capsys.readouterr().out
    assert out.startswith("NOT DONE — ") and "not a feature" in out


def test_a_gone_anchor_marks_the_fragment_and_a_rests_on_reason_does_not(fake, proj, capsys):
    feature(fake, "F1")
    feature(fake, "F2")
    frag(fake, "a", "src/p.md#@sa", provides=["F1"])
    frag(fake, "b", "src/p.md#@sb", provides=["F2"])
    fake.drift("a", "anchor_gone")
    fake.drift("b", "rests_on_suspect")
    assert fake.load("compose").main(["F1", "F2"]) == 1
    out = capsys.readouterr().out
    assert "== a — src/p.md#@sa  DRIFTED — re-read and reaffirm\n" in out
    assert "== b — src/p.md#@sb\n" in out


def test_a_word_that_is_another_documents_key_still_finds_the_feature(fake, proj, capsys):
    fake.add("scribe", "The scribe guide", kind="")
    fake.add("f-scribe", "Routes a tracker job to the scribe guide", kind="feature")
    frag(fake, "a", "src/p.md#@sa", provides=["f-scribe"])
    fake.list_entries("f-scribe", "a")
    assert fake.load("compose").main(["scribe"]) == 0
    assert "f-scribe: a" in capsys.readouterr().out


def test_a_word_whose_key_probe_fails_still_resolves_by_title(fake, proj, capsys):
    fake.broken["reconnaissance"] = "`id` `reconnaissance` is not in this checkout's derived index: the file lies outside the key space"
    fake.add("f-recon", "Runs reconnaissance before a change", kind="feature")
    frag(fake, "a", "src/p.md#@sa", provides=["f-recon"])
    fake.list_entries("f-recon", "a")
    assert fake.load("compose").main(["reconnaissance"]) == 0
    assert "f-recon: a" in capsys.readouterr().out


def test_compose_without_a_feature_is_refused(fake, capsys):
    assert fake.load("compose").main([]) == 2
    assert capsys.readouterr().out.startswith("NOT DONE — ")
