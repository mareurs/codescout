"""Tests for `graph.py`: the edges around one node, or the out-edges of every live entry, and that it writes nothing."""


def test_graph_of_a_key_prints_its_edges_in_both_directions_then_titles(fake, capsys):
    fake.add("f", "Title of f", out=[("provides", "x")], inc=[("requires", "g")])
    fake.add("x", "Title of x", kind="feature")
    fake.add("g", "Title of g")
    assert fake.load("graph").main(["f"]) == 0
    assert capsys.readouterr().out.splitlines() == [
        "f --provides--> x",
        "g --requires--> f",
        "",
        "f: Title of f",
        "x: Title of x",
        "g: Title of g",
    ]


def test_graph_without_a_key_prints_every_out_edge_of_the_live_entries_once(fake, capsys):
    fake.add("a", "A", out=[("provides", "x")])
    fake.add("b", "B", out=[("provides", "x"), ("requires", "a")])
    fake.add("x", "X", kind="feature")
    fake.add("d", "D", out=[("provides", "x")])
    fake.list_entries("a", "b", dropped=["d"])
    assert fake.load("graph").main([]) == 0
    lines = capsys.readouterr().out.splitlines()
    assert lines[:3] == ["a --provides--> x", "b --provides--> x", "b --requires--> a"]
    assert "d --provides--> x" not in lines


def test_a_prose_citation_is_not_walked_unless_asked(fake, capsys):
    fake.add("f", "F", out=[("provides", "x"), ("cites", "n")])
    fake.add("x", "X", kind="feature")
    fake.add("n", "N")
    fake.load("graph").main(["f"])
    assert "--cites-->" not in capsys.readouterr().out
    fake.load("graph").main(["f", "--rel", "any"])
    assert "f --cites--> n" in capsys.readouterr().out


def test_no_edges_names_what_was_searched(fake, capsys):
    fake.add("f", "F")
    assert fake.load("graph").main(["f"]) == 0
    assert capsys.readouterr().out.strip() == (
        "no edges of f (direction both, rels conflicts_with,part_of,provides,requires, depth 1)"
    )


def test_an_unknown_key_is_refused(fake, capsys):
    assert fake.load("graph").main(["zz"]) == 2
    assert capsys.readouterr().out.startswith("NOT DONE — ")


def test_an_ambiguous_word_is_refused_with_its_candidates(fake, capsys):
    fake.add("verify-a", "Verify at the bytes")
    fake.add("verify-b", "Verify in a subagent")
    fake.list_entries("verify-a", "verify-b")
    assert fake.load("graph").main(["verify"]) == 2
    out = capsys.readouterr().out
    assert out.startswith("NOT DONE — ")
    assert "verify-a" in out and "verify-b" in out


def test_a_word_that_matches_one_title_is_resolved_and_said(fake, capsys):
    fake.add("one-key", "Verify at the bytes", out=[("provides", "x")])
    fake.add("two-key", "Load memories")
    fake.add("x", "X", kind="feature")
    fake.list_entries("one-key", "two-key")
    assert fake.load("graph").main(["verify"]) == 0
    assert capsys.readouterr().out.splitlines()[0] == 'graph of one-key (matched "verify")'


def test_graph_writes_nothing(fake, capsys):
    fake.add("a", "A", out=[("provides", "x")])
    fake.add("x", "X", kind="feature")
    fake.list_entries("a")
    fake.load("graph").main([])
    fake.load("graph").main(["a"])
    assert set(fake.runs) <= {("box", "context-engineering/composition", "list", "--json")}
    assert all(set(g) <= {"id", "include_links", "links_direction"} for g in fake.gets)


def test_a_phrase_that_is_no_key_syntax_still_resolves_by_title(fake, capsys):
    fake.add("one-key", "Verify at the bytes", out=[("provides", "x")])
    fake.add("x", "X", kind="feature")
    fake.list_entries("one-key")
    assert fake.load("graph").main(["verify at"]) == 0
    assert capsys.readouterr().out.splitlines()[0] == 'graph of one-key (matched "verify at")'


def test_a_keyed_graph_of_a_hub_stops_at_the_entry_budget_and_says_so(fake, capsys):
    for i in range(250):
        fake.link("hub", "cites", f"leaf{i}")
    assert fake.load("graph").main(["hub", "--rel", "any"]) == 0
    assert capsys.readouterr().out.splitlines()[-1] == "stopped after reading 200 entries; narrow --rel or --depth"
    assert len(fake.gets) == 200


def test_the_graph_of_every_entry_stops_at_the_entry_budget_and_says_so(fake, capsys):
    keys = [f"e{i:03}" for i in range(250)]
    for a, b in zip(keys, keys[1:]):
        fake.link(a, "requires", b)
    fake.list_entries(*keys)
    assert fake.load("graph").main([]) == 0
    assert capsys.readouterr().out.splitlines()[-1] == "stopped after reading 200 entries; narrow --rel or --depth"
    assert len(fake.gets) == 200


def test_a_graph_inside_the_budget_prints_no_budget_line(fake, capsys):
    fake.link("a", "requires", "b")
    fake.list_entries("a", "b")
    assert fake.load("graph").main([]) == 0
    assert "stopped after" not in capsys.readouterr().out


def test_a_word_equal_to_one_whole_title_wins_over_longer_titles_that_hold_it(fake, capsys):
    fake.add("k-short", "Verify", out=[("provides", "x")])
    fake.add("k-long", "Verify at the bytes")
    fake.add("x", "X", kind="feature")
    fake.list_entries("k-short", "k-long")
    assert fake.load("graph").main(["verify"]) == 0
    assert capsys.readouterr().out.splitlines()[0] == 'graph of k-short (matched "verify")'


def test_two_entries_with_the_same_whole_title_are_still_ambiguous(fake, capsys):
    fake.add("k-one", "Verify")
    fake.add("k-two", "Verify")
    fake.list_entries("k-one", "k-two")
    assert fake.load("graph").main(["verify"]) == 2
    out = capsys.readouterr().out
    assert out.startswith("NOT DONE — ") and "matches 2 entries" in out


def test_graph_without_a_key_reads_the_live_entries_in_parallel(fake, capsys):
    keys = [fake.add(f"f{i}", f"F{i}") for i in range(12)]
    fake.list_entries(*keys)
    fake.doc.delay = 0.05
    assert fake.load("graph").main([]) == 0
    assert fake.doc.max_inflight >= 2
    assert len({g["id"] for g in fake.gets}) == len(fake.gets)
