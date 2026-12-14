"""Tests for `check.py`: the findings of the graph itself, one line each as `<key>: <what is wrong>`."""


def feature(fake, key):
    fake.add(key, f"Feature {key}", kind="feature")


def run(fake, capsys, *keys):
    fake.list_entries(*keys)
    code = fake.load("check").main([])
    return code, capsys.readouterr().out.splitlines()


def test_a_fragment_without_provides_is_no_finding(fake, capsys):
    fake.add("f", "F")
    code, lines = run(fake, capsys, "f")
    assert code == 0
    assert lines == []


def test_a_drifted_fragment_names_its_surfaces(fake, capsys):
    fake.add("k", "K")
    fake.link("k", "part_of", "s2")
    fake.link("k", "part_of", "s1")
    fake.drift("k")
    code, lines = run(fake, capsys, "k")
    assert code == 1
    assert lines == ["k: drifted; re-read it and the surfaces it is part of: s1, s2"]


def test_a_drifted_fragment_with_no_surface_is_still_a_finding(fake, capsys):
    fake.add("k", "K")
    fake.drift("k", kind="anchor_gone")
    code, lines = run(fake, capsys, "k")
    assert code == 1
    assert lines == ["k: drifted; re-read it"]


def test_a_drifted_entry_that_is_not_live_is_no_finding(fake, capsys):
    fake.add("k", "K")
    fake.add("d", "D", status="dropped")
    fake.drift("d")
    code, lines = run(fake, capsys, "k")
    assert code == 0
    assert lines == []


def test_a_feature_no_live_fragment_provides_is_a_finding(fake, capsys):
    feature(fake, "F")
    fake.add("d", "D", status="dropped")
    fake.link("d", "provides", "F")
    code, lines = run(fake, capsys, "F")
    assert code == 1
    assert lines == ["F: no live fragment provides it"]


def test_a_requires_cycle_is_one_finding(fake, capsys):
    feature(fake, "F")
    fake.add("a", "A")
    fake.add("b", "B")
    fake.link("a", "provides", "F")
    fake.link("b", "provides", "F")
    fake.link("a", "requires", "b")
    fake.link("b", "requires", "a")
    code, lines = run(fake, capsys, "F", "a", "b")
    assert code == 1
    assert lines == ["a: requires cycle a -> b -> a"]


def test_a_requires_or_conflicts_target_that_is_not_a_fragment_is_a_finding(fake, capsys):
    feature(fake, "F")
    fake.add("a", "A")
    fake.link("a", "provides", "F")
    fake.link("a", "requires", "F")
    fake.link("a", "conflicts_with", "F")
    code, lines = run(fake, capsys, "F", "a")
    assert code == 1
    assert lines == [
        "a: conflicts with F, which is a feature, not a fragment",
        "a: requires F, which is a feature, not a fragment",
    ]


def test_a_target_that_is_not_live_is_a_finding(fake, capsys):
    feature(fake, "F")
    fake.add("a", "A")
    fake.add("d", "D", status="dropped")
    fake.link("a", "provides", "F")
    fake.link("a", "requires", "d")
    code, lines = run(fake, capsys, "F", "a")
    assert code == 1
    assert lines == ["a: requires d, which is dropped, not a live fragment"]


def test_a_clean_collection_has_no_findings(fake, capsys):
    feature(fake, "F")
    fake.add("a", "A")
    fake.add("b", "B")
    fake.link("a", "provides", "F")
    fake.link("b", "provides", "F")
    fake.link("a", "requires", "b")
    code, lines = run(fake, capsys, "F", "a", "b")
    assert code == 0
    assert lines == []


def test_check_takes_no_arguments(fake, capsys):
    assert fake.load("check").main(["x"]) == 2
    assert capsys.readouterr().out.startswith("NOT DONE — ")


def test_check_writes_nothing(fake, capsys):
    feature(fake, "F")
    fake.list_entries("F")
    fake.load("check").main([])
    assert set(fake.runs) <= {
        ("box", "context-engineering/composition", "list", "--json"),
        ("box", "context-engineering/composition", "decisions", "--json"),
    }


def test_check_reads_the_live_entries_in_parallel(fake, capsys):
    keys = [fake.add(f"f{i}", f"F{i}") for i in range(12)]
    fake.doc.delay = 0.05
    code, lines = run(fake, capsys, *keys)
    assert code == 0
    assert fake.doc.max_inflight >= 2
    assert sorted(g["id"] for g in fake.gets) == sorted(keys)
