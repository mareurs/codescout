"""Tests for `path.py`: the shortest chain of edges between two entries, read in either direction."""


def test_path_prints_each_hop_with_its_direction(fake, capsys):
    fake.link("f1", "provides", "X")
    fake.link("f2", "provides", "X")
    assert fake.load("path").main(["f1", "f2"]) == 0
    assert capsys.readouterr().out.splitlines()[:2] == ["f1 --provides--> X", "X <--provides-- f2"]


def test_path_is_shortest(fake, capsys):
    fake.link("a", "requires", "b")
    fake.link("b", "requires", "z")
    fake.link("a", "requires", "c")
    fake.link("c", "requires", "d")
    fake.link("d", "requires", "z")
    assert fake.load("path").main(["a", "z"]) == 0
    assert capsys.readouterr().out.splitlines()[:2] == ["a --requires--> b", "b --requires--> z"]


def test_same_key_is_a_zero_hop_path(fake, capsys):
    fake.add("f1", "F1")
    assert fake.load("path").main(["f1", "f1"]) == 0
    assert capsys.readouterr().out.strip() == "f1 is f1 (0 hops)"


def test_no_path_names_what_was_searched(fake, capsys):
    fake.add("a", "A")
    fake.add("z", "Z")
    assert fake.load("path").main(["a", "z"]) == 0
    assert capsys.readouterr().out.strip() == (
        "no path between a and z within 6 hops (rels conflicts_with,part_of,provides,requires, both directions)"
    )


def test_a_path_longer_than_depth_is_not_found(fake, capsys):
    fake.link("a", "requires", "b")
    fake.link("b", "requires", "c")
    assert fake.load("path").main(["a", "c", "--depth", "1"]) == 0
    assert "no path between a and c within 1 hops" in capsys.readouterr().out


def test_depth_outside_1_to_10_is_refused(fake, capsys):
    fake.add("a", "A")
    fake.add("b", "B")
    assert fake.load("path").main(["a", "b", "--depth", "0"]) == 2
    assert capsys.readouterr().out.startswith("NOT DONE — ")
    assert fake.load("path").main(["a", "b", "--depth", "11"]) == 2


def test_a_search_that_hits_the_budget_does_not_claim_there_is_no_path(fake, capsys):
    def grow(parent, level):
        if level == 3:
            return
        for i in range(10):
            child = f"{parent}{i}"
            fake.link(parent, "requires", child)
            grow(child, level + 1)

    grow("n", 0)
    fake.add("far", "Far")
    assert fake.load("path").main(["n", "far", "--rel", "any"]) == 0
    out = capsys.readouterr().out
    assert "stopped after reading 200 entries" in out and "no path between" not in out


def test_a_route_through_an_unreadable_node_is_skipped(fake, capsys):
    fake.link("a", "requires", "bad")
    fake.link("a", "requires", "b")
    fake.link("b", "requires", "z")
    fake.broken["bad"] = "`id` `bad` does not name one document: two files share it"
    assert fake.load("path").main(["a", "z"]) == 0
    assert capsys.readouterr().out.splitlines()[:2] == ["a --requires--> b", "b --requires--> z"]


def test_path_says_which_entry_a_word_was_resolved_to(fake, capsys):
    fake.link("f1", "provides", "X")
    fake.add("one-key", "Verify at the bytes")
    fake.list_entries("one-key", "f1")
    fake.link("one-key", "provides", "X")
    assert fake.load("path").main(["verify", "f1"]) == 0
    assert capsys.readouterr().out.splitlines()[0] == 'path from one-key (matched "verify")'
