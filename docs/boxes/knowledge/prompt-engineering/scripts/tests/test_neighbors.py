"""Tests for `neighbors.py`: the entries within N hops of one entry, in one direction or both."""


def chain(fake, rel, *keys):
    for a, b in zip(keys, keys[1:]):
        fake.link(a, rel, b)


def test_neighbors_walks_out_by_depth(fake, capsys):
    chain(fake, "requires", "a", "b", "c", "d")
    assert fake.load("neighbors").main(["a", "--out", "--depth", "2"]) == 0
    lines = capsys.readouterr().out.splitlines()
    assert lines[:2] == ["a --requires--> b", "b --requires--> c"]
    assert "c --requires--> d" not in lines


def test_neighbors_in_follows_incoming_edges(fake, capsys):
    chain(fake, "requires", "a", "b", "c", "d")
    assert fake.load("neighbors").main(["d", "--in", "--depth", "3"]) == 0
    assert capsys.readouterr().out.splitlines()[:3] == ["c --requires--> d", "b --requires--> c", "a --requires--> b"]


def test_neighbors_default_is_both_directions_depth_1(fake, capsys):
    chain(fake, "requires", "a", "b", "c", "d")
    assert fake.load("neighbors").main(["b"]) == 0
    lines = capsys.readouterr().out.splitlines()
    assert lines[:2] == ["b --requires--> c", "a --requires--> b"]
    assert "c --requires--> d" not in lines


def test_a_cycle_is_walked_once(fake, capsys):
    fake.link("a", "requires", "b")
    fake.link("b", "requires", "a")
    assert fake.load("neighbors").main(["a", "--depth", "5"]) == 0
    lines = [l for l in capsys.readouterr().out.splitlines() if "--requires-->" in l]
    assert sorted(lines) == ["a --requires--> b", "b --requires--> a"]


def test_rel_filters_the_walk(fake, capsys):
    fake.link("a", "provides", "x")
    fake.link("a", "requires", "y")
    assert fake.load("neighbors").main(["a", "--rel", "provides"]) == 0
    out = capsys.readouterr().out
    assert "a --provides--> x" in out and "--requires-->" not in out


def test_a_walk_stops_at_the_entry_budget_and_says_so(fake, capsys):
    def grow(parent, level):
        if level == 3:
            return
        for i in range(10):
            child = f"{parent}{i}"
            fake.link(parent, "requires", child)
            grow(child, level + 1)

    grow("n", 0)
    assert fake.load("neighbors").main(["n", "--out", "--rel", "any", "--depth", "3"]) == 0
    assert capsys.readouterr().out.splitlines()[-1] == "stopped after reading 200 entries; narrow --rel or --depth"
    assert len(fake.gets) == 200


def test_the_default_rels_leave_a_citation_out(fake, capsys):
    fake.link("a", "cites", "b")
    assert fake.load("neighbors").main(["a"]) == 0
    assert capsys.readouterr().out.strip() == (
        "no edges of a (direction both, rels conflicts_with,part_of,provides,requires, depth 1)"
    )


def test_depth_outside_1_to_5_is_refused(fake, capsys):
    fake.add("a", "A")
    assert fake.load("neighbors").main(["a", "--depth", "0"]) == 2
    assert capsys.readouterr().out.startswith("NOT DONE — ")
    assert fake.load("neighbors").main(["a", "--depth", "6"]) == 2
