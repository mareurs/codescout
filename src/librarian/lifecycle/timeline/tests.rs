//! The timeline judgements over in-memory document sets: no checkout, no git, no clock.

use std::collections::BTreeMap;

use super::load::{AnchorState, DocSet};
use super::*;
use crate::librarian::lifecycle::anchor::AnchorTarget;
use crate::librarian::lifecycle::testkit::{d, k};

/// The path of the decision `key` in the box `s`.
fn p(key: &str) -> String {
    pb("s", key)
}

/// The path of the decision `key` in the box `boxname`.
fn pb(boxname: &str, key: &str) -> String {
    format!("docs/boxes/{boxname}/{boxname}/{key}.md")
}

/// A decision's file text created on `created`: `extra` is more frontmatter lines
/// (newline-terminated), `body` the text after the block.
fn dec_on(created: &str, status: &str, since: &str, extra: &str, body: &str) -> String {
    format!(
        "---\nentry_kind: decision\ntitle: t\nstatus: {status}\nstatus_since: {since}\n\
         created: {created}\n{extra}---\n{body}\n"
    )
}

/// A decision created on 2026-11-01.
fn dec(status: &str, since: &str, extra: &str, body: &str) -> String {
    dec_on("2026-11-01", status, since, extra, body)
}

/// A `DocSet` over `(rel_path, text)` pairs, parsed as the loader parses them.
fn set(docs: &[(&str, &str)]) -> DocSet {
    DocSet::from_texts(docs.iter().map(|(p, t)| (p.to_string(), t.to_string())))
}

/// A frontmatter `log` block of the given lines.
fn log(lines: &[&str]) -> String {
    let mut out = String::from("log:\n");
    for l in lines {
        out.push_str(&format!("  - \"{l}\"\n"));
    }
    out
}

/// A frontmatter `anchors` block: `(target, the hash digit repeated 64 times)`.
fn anchors(items: &[(&str, char)]) -> String {
    let mut out = String::from("anchors:\n");
    for (target, digit) in items {
        out.push_str(&format!(
            "  - \"{target} sha256:{}\"\n",
            digit.to_string().repeat(64)
        ));
    }
    out
}

fn hash_of(digit: char) -> AnchorState {
    AnchorState::Hash(digit.to_string().repeat(64))
}

/// What the working tree holds for each anchor target, by the target's text. A target not in the
/// table is a test bug: the closure panics.
fn tree(fixed: &[(&str, AnchorState)]) -> impl Fn(&AnchorTarget) -> AnchorState {
    let table: BTreeMap<String, AnchorState> = fixed
        .iter()
        .map(|(t, s)| (t.to_string(), s.clone()))
        .collect();
    move |t| {
        table
            .get(&t.to_string())
            .unwrap_or_else(|| panic!("no state fixed for the anchor {t}"))
            .clone()
    }
}

/// The document the key `key` names, which must name exactly one.
fn doc_of<'a>(set: &'a DocSet, key: &str) -> &'a Doc {
    set.doc_of(&k(key)).expect("one document in the set")
}

fn meta_of<'a>(set: &'a DocSet, key: &str) -> &'a EntryMeta {
    set.doc_of(&k(key))
        .expect("document in the set")
        .meta
        .as_ref()
        .expect("an entry")
}

const SUPERSEDED_LOG: [&str; 2] = [
    "2026-11-01 open created me",
    "2026-11-20 open -> superseded me",
];

/// The frontmatter lines of a decision superseded on 2026-11-20.
fn superseded_extra() -> String {
    format!("closed: 2026-11-20\n{}", log(&SUPERSEDED_LOG))
}

#[test]
fn a_done_decision_is_in_force_and_one_cited_after_its_close_does_not_make_the_citer_suspect() {
    let docs = set(&[
        (
            &p("2026-11-01-d"),
            &dec("done", "2026-11-12", "closed: 2026-11-20\n", ""),
        ),
        (
            &p("2026-11-02-a"),
            &dec("open", "2026-11-10", "", "**Rests on:** [[2026-11-01-d]]"),
        ),
    ]);
    assert!(in_force(meta_of(&docs, "2026-11-01-d")));
    // `closed` of a done decision is not the date it left force.
    assert_eq!(left_force_on(meta_of(&docs, "2026-11-01-d")), None);
    assert_eq!(
        assess(&docs, doc_of(&docs, "2026-11-02-a"), &tree(&[])),
        State::Unanchored
    );
}

#[test]
fn a_cited_decision_superseded_after_status_since_makes_the_citer_suspect_and_names_the_successor()
{
    let docs = set(&[
        (
            &p("2026-11-01-b"),
            &dec(
                "superseded",
                "2026-11-20",
                &superseded_extra(),
                "**Superseded by:** [[2026-11-15-n]]",
            ),
        ),
        (
            &p("2026-11-15-n"),
            &dec("open", "2026-11-15", "", "**Supersedes:** [[2026-11-01-b]]"),
        ),
        (
            &p("2026-11-02-a"),
            &dec("open", "2026-11-10", "", "**Rests on:** [[2026-11-01-b]]"),
        ),
    ]);
    let b = meta_of(&docs, "2026-11-01-b");
    assert!(!in_force(b));
    assert_eq!(left_force_on(b), Some(d("2026-11-20")));
    let state = assess(&docs, doc_of(&docs, "2026-11-02-a"), &tree(&[]));
    assert_eq!(
        state,
        State::Suspect(vec![Reason::RestsOnEnded {
            key: k("2026-11-01-b"),
            how: Ended::SupersededBy(Some(k("2026-11-15-n"))),
        }])
    );
    let State::Suspect(reasons) = state else {
        unreachable!()
    };
    assert_eq!(
        reasons[0].to_string(),
        "rests on [[2026-11-01-b]], which was superseded by [[2026-11-15-n]]"
    );
}

#[test]
fn a_reconfirmed_status_since_after_the_supersession_clears_reason_2() {
    let b = dec(
        "superseded",
        "2026-11-20",
        &superseded_extra(),
        "**Superseded by:** [[2026-11-15-n]]",
    );
    // A later status_since clears it; so does the same day, because only a strictly later end
    // counts.
    for since in ["2026-11-21", "2026-11-20"] {
        let docs = set(&[
            (&p("2026-11-01-b"), &b),
            (
                &p("2026-11-02-a"),
                &dec("open", since, "", "**Rests on:** [[2026-11-01-b]]"),
            ),
        ]);
        assert_eq!(
            assess(&docs, doc_of(&docs, "2026-11-02-a"), &tree(&[])),
            State::Unanchored,
            "status_since {since}"
        );
    }
}

#[test]
fn a_dropped_decision_names_how_it_ended() {
    let docs = set(&[
        (
            &p("2026-11-01-b"),
            &dec(
                "dropped",
                "2026-11-20",
                &format!(
                    "closed: 2026-11-20\n{}",
                    log(&[
                        "2026-11-01 open created me",
                        "2026-11-20 open -> dropped me"
                    ])
                ),
                "",
            ),
        ),
        (
            &p("2026-11-02-a"),
            &dec("open", "2026-11-10", "", "**Rests on:** [[2026-11-01-b]]"),
        ),
    ]);
    let State::Suspect(reasons) = assess(&docs, doc_of(&docs, "2026-11-02-a"), &tree(&[])) else {
        panic!("a dropped decision under a citer makes it suspect")
    };
    assert_eq!(
        reasons,
        vec![Reason::RestsOnEnded {
            key: k("2026-11-01-b"),
            how: Ended::Dropped
        }]
    );
    assert_eq!(
        reasons[0].to_string(),
        "rests on [[2026-11-01-b]], which was dropped"
    );
}

/// Bug 2026-12-07-box-decisions-lists-a-promoted-decision-as-in-force-so-a: a sprint box ends a
/// decision as `promoted` when its content moves to a box that lasts. The decision then lives in
/// the target, so it leaves force in the source, and a citer is told where it went.
#[test]
fn a_promoted_decision_leaves_force_and_names_where_it_went() {
    let promoted = |body: &str| {
        dec(
            "promoted",
            "2026-11-20",
            &format!(
                "closed: 2026-11-20\n{}",
                log(&[
                    "2026-11-01 open created me",
                    "2026-11-20 open -> promoted me"
                ])
            ),
            body,
        )
    };
    let citer = dec("open", "2026-11-10", "", "**Rests on:** [[2026-11-01-b]]");
    let to_entry = set(&[
        (
            &p("2026-11-01-b"),
            &promoted("## Closed\n\n**Promoted to:** [[2026-11-20-adr]]"),
        ),
        (&p("2026-11-02-a"), &citer),
    ]);
    let b = meta_of(&to_entry, "2026-11-01-b");
    assert!(!in_force(b));
    assert_eq!(left_force_on(b), Some(d("2026-11-20")));
    let State::Suspect(reasons) = assess(&to_entry, doc_of(&to_entry, "2026-11-02-a"), &tree(&[]))
    else {
        panic!("a decision promoted after the citer's status_since makes it suspect")
    };
    assert_eq!(
        reasons,
        vec![Reason::RestsOnEnded {
            key: k("2026-11-01-b"),
            how: Ended::PromotedTo(Some(k("2026-11-20-adr"))),
        }]
    );
    assert_eq!(
        reasons[0].to_string(),
        "rests on [[2026-11-01-b]], which was promoted to [[2026-11-20-adr]]"
    );

    // A `**Promoted to:**` line may name a file, which is no key.
    let to_file = set(&[
        (
            &p("2026-11-01-b"),
            &promoted("## Closed\n\n**Promoted to:** docs/x.md"),
        ),
        (&p("2026-11-02-a"), &citer),
    ]);
    let State::Suspect(reasons) = assess(&to_file, doc_of(&to_file, "2026-11-02-a"), &tree(&[]))
    else {
        panic!("a decision promoted to a file also makes its citer suspect")
    };
    assert_eq!(
        reasons[0].to_string(),
        "rests on [[2026-11-01-b]], which was promoted"
    );
}

#[test]
fn a_non_decision_target_counts_by_its_closed_date() {
    let bug = "---\ntitle: bug\nclosed: 2026-11-20\n---\nbody\n";
    let early = "---\ntitle: bug\nclosed: 2026-11-09\n---\nbody\n";
    let docs = set(&[
        ("docs/issues/2026-11-05-bug.md", bug),
        ("docs/issues/2026-11-04-early.md", early),
        (
            &p("2026-11-02-a"),
            &dec("open", "2026-11-10", "", "**Rests on:** [[2026-11-05-bug]]"),
        ),
        (
            &p("2026-11-03-c"),
            &dec(
                "open",
                "2026-11-10",
                "",
                "**Rests on:** [[2026-11-04-early]]",
            ),
        ),
    ]);
    let State::Suspect(reasons) = assess(&docs, doc_of(&docs, "2026-11-02-a"), &tree(&[])) else {
        panic!("a bug closed after status_since makes the citer suspect")
    };
    assert_eq!(
        reasons,
        vec![Reason::RestsOnEnded {
            key: k("2026-11-05-bug"),
            how: Ended::Closed(d("2026-11-20"))
        }]
    );
    assert_eq!(
        reasons[0].to_string(),
        "rests on [[2026-11-05-bug]], which closed 2026-11-20"
    );
    // Closed before status_since: not a reason.
    assert_eq!(
        assess(&docs, doc_of(&docs, "2026-11-03-c"), &tree(&[])),
        State::Unanchored
    );
}

#[test]
fn only_a_forward_label_naming_this_repository_counts() {
    let bug = "---\ntitle: bug\nclosed: 2026-11-20\n---\nbody\n";
    let docs = set(&[
        ("docs/issues/2026-11-05-bug.md", bug),
        (
            &p("2026-11-02-a"),
            &dec(
                "open",
                "2026-11-10",
                "",
                "**Promoted from:** [[2026-11-05-bug]]\n\n**Supersedes:** [[2026-11-05-bug]]",
            ),
        ),
        (
            &p("2026-11-03-c"),
            &dec(
                "open",
                "2026-11-10",
                "",
                "**Rests on:** [[otherrepo/2026-11-05-bug]]",
            ),
        ),
    ]);
    assert_eq!(
        assess(&docs, doc_of(&docs, "2026-11-02-a"), &tree(&[])),
        State::Unanchored
    );
    assert_eq!(
        assess(&docs, doc_of(&docs, "2026-11-03-c"), &tree(&[])),
        State::Unanchored
    );
}

#[test]
fn an_anchor_change_and_a_gone_anchor_are_reasons_and_a_match_is_fresh() {
    let docs = set(&[(
        &p("2026-11-02-a"),
        &dec(
            "open",
            "2026-11-10",
            &anchors(&[("src/a.rs#f", 'a'), ("src/b.rs#g", 'b'), ("src/c.rs", 'c')]),
            "",
        ),
    )]);
    assert_eq!(
        assess(
            &docs,
            doc_of(&docs, "2026-11-02-a"),
            &tree(&[
                ("src/a.rs#f", hash_of('a')),
                ("src/b.rs#g", hash_of('b')),
                ("src/c.rs", hash_of('c')),
            ])
        ),
        State::Fresh
    );
    let State::Suspect(reasons) = assess(
        &docs,
        doc_of(&docs, "2026-11-02-a"),
        &tree(&[
            ("src/a.rs#f", hash_of('a')),
            ("src/b.rs#g", hash_of('d')),
            ("src/c.rs", AnchorState::Gone("file is missing".into())),
        ]),
    ) else {
        panic!("a changed and a gone anchor make the decision suspect")
    };
    assert_eq!(
        reasons,
        vec![
            Reason::AnchorChanged {
                target: "src/b.rs#g".into(),
                uncommitted: false,
            },
            Reason::AnchorGone {
                target: "src/c.rs".into(),
                why: "file is missing".into()
            },
        ]
    );
    assert_eq!(reasons[0].to_string(), "anchor src/b.rs#g changed");
    assert_eq!(
        reasons[1].to_string(),
        "anchor src/c.rs is gone: file is missing"
    );
}

#[test]
fn suspicion_goes_one_level() {
    // C rests on A, A rests on B, B's anchor changed.
    let docs = set(&[
        (
            &p("2026-11-01-b"),
            &dec("open", "2026-11-10", &anchors(&[("src/b.rs#g", 'b')]), ""),
        ),
        (
            &p("2026-11-02-a"),
            &dec("open", "2026-11-10", "", "**Rests on:** [[2026-11-01-b]]"),
        ),
        (
            &p("2026-11-03-c"),
            &dec("open", "2026-11-10", "", "**Rests on:** [[2026-11-02-a]]"),
        ),
    ]);
    let t = tree(&[("src/b.rs#g", hash_of('x'))]);
    assert_eq!(
        assess(&docs, doc_of(&docs, "2026-11-01-b"), &t),
        State::Suspect(vec![Reason::AnchorChanged {
            target: "src/b.rs#g".into(),
            uncommitted: false,
        }])
    );
    let State::Suspect(reasons) = assess(&docs, doc_of(&docs, "2026-11-02-a"), &t) else {
        panic!("A rests on a suspect decision")
    };
    assert_eq!(
        reasons,
        vec![Reason::RestsOnSuspect {
            key: k("2026-11-01-b")
        }]
    );
    assert_eq!(
        reasons[0].to_string(),
        "rests on [[2026-11-01-b]], which is suspect"
    );
    assert_eq!(
        assess(&docs, doc_of(&docs, "2026-11-03-c"), &t),
        State::Unanchored
    );
}

#[test]
fn an_ambiguous_and_a_missing_citation_are_reasons() {
    let docs = set(&[
        (
            &pb("one", "2026-11-01-dup"),
            &dec("open", "2026-11-01", "", ""),
        ),
        (
            &pb("two", "2026-11-01-dup"),
            &dec("open", "2026-11-01", "", ""),
        ),
        (
            &p("2026-11-02-a"),
            &dec(
                "open",
                "2026-11-10",
                "",
                "**Rests on:** [[2026-11-01-dup]] and [[2026-11-01-gone]]",
            ),
        ),
    ]);
    let State::Suspect(reasons) = assess(&docs, doc_of(&docs, "2026-11-02-a"), &tree(&[])) else {
        panic!("an ambiguous and a missing citation make the decision suspect")
    };
    assert_eq!(
        reasons,
        vec![
            Reason::RestsOnAmbiguous {
                key: k("2026-11-01-dup"),
                count: 2
            },
            Reason::RestsOnMissing {
                key: k("2026-11-01-gone")
            },
        ]
    );
    assert_eq!(
        reasons[0].to_string(),
        "rests on [[2026-11-01-dup]], which names 2 documents"
    );
    assert_eq!(
        reasons[1].to_string(),
        "rests on [[2026-11-01-gone]], which names no document"
    );
}

#[test]
fn an_unreadable_or_unloaded_citation_is_a_reason() {
    let mut docs = set(&[
        (
            "docs/specs/2026-11-01-spec.md",
            "---\ntitle: spec\n---\nbody\n",
        ),
        (
            "docs/specs/2026-11-01-deep.md",
            "---\ntitle: deep\n---\nbody\n",
        ),
        (
            &p("2026-11-02-a"),
            &dec(
                "open",
                "2026-11-10",
                "",
                "**Rests on:** [[2026-11-01-spec]] and [[2026-11-01-deep]]",
            ),
        ),
    ]);
    // `DocSet`'s fields are public, so no test constructor is needed: the loader's outcome for
    // the spec is a failed read, and for the deep one no read at all (beyond the load depth).
    docs.docs.remove("docs/specs/2026-11-01-spec.md");
    docs.docs.remove("docs/specs/2026-11-01-deep.md");
    docs.unreadable.insert(
        "docs/specs/2026-11-01-spec.md".to_string(),
        "file is not valid UTF-8".to_string(),
    );
    let State::Suspect(reasons) = assess(&docs, doc_of(&docs, "2026-11-02-a"), &tree(&[])) else {
        panic!("a citation that cannot be read makes the decision suspect")
    };
    assert_eq!(
        reasons,
        vec![
            Reason::RestsOnUnreadable {
                key: k("2026-11-01-spec"),
                why: "file is not valid UTF-8".into()
            },
            Reason::RestsOnUnreadable {
                key: k("2026-11-01-deep"),
                why: "not loaded".into()
            },
        ]
    );
    assert_eq!(
        reasons[0].to_string(),
        "rests on [[2026-11-01-spec]], which cannot be read: file is not valid UTF-8"
    );
}

#[test]
fn a_supersession_cycle_and_a_self_citation_terminate() {
    // A supersedes B and B supersedes A.
    let docs = set(&[
        (
            &p("2026-11-01-a"),
            &dec("open", "2026-11-10", "", "**Supersedes:** [[2026-11-02-b]]"),
        ),
        (
            &p("2026-11-02-b"),
            &dec("open", "2026-11-10", "", "**Supersedes:** [[2026-11-01-a]]"),
        ),
    ]);
    assert_eq!(
        chain(&docs, &k("2026-11-01-a")),
        vec![k("2026-11-02-b"), k("2026-11-01-a")]
    );
    assert_eq!(
        assess(&docs, doc_of(&docs, "2026-11-01-a"), &tree(&[])),
        State::Unanchored
    );

    // S cites itself and has a changed anchor; X and Y rest on each other and Y has a changed
    // anchor.
    let docs = set(&[
        (
            &p("2026-11-03-s"),
            &dec(
                "open",
                "2026-11-10",
                &anchors(&[("src/s.rs#f", 'e')]),
                "**Rests on:** [[2026-11-03-s]]",
            ),
        ),
        (
            &p("2026-11-04-x"),
            &dec("open", "2026-11-10", "", "**Rests on:** [[2026-11-05-y]]"),
        ),
        (
            &p("2026-11-05-y"),
            &dec(
                "open",
                "2026-11-10",
                &anchors(&[("src/y.rs#f", 'f')]),
                "**Rests on:** [[2026-11-04-x]]",
            ),
        ),
    ]);
    let t = tree(&[("src/s.rs#f", hash_of('z')), ("src/y.rs#f", hash_of('z'))]);
    assert_eq!(
        assess(&docs, doc_of(&docs, "2026-11-03-s"), &t),
        State::Suspect(vec![Reason::AnchorChanged {
            target: "src/s.rs#f".into(),
            uncommitted: false,
        }])
    );
    // X is suspect through Y. Y is not suspect through X: X has no reason of its own.
    assert_eq!(
        assess(&docs, doc_of(&docs, "2026-11-04-x"), &t),
        State::Suspect(vec![Reason::RestsOnSuspect {
            key: k("2026-11-05-y")
        }])
    );
    assert_eq!(
        assess(&docs, doc_of(&docs, "2026-11-05-y"), &t),
        State::Suspect(vec![Reason::AnchorChanged {
            target: "src/y.rs#f".into(),
            uncommitted: false,
        }])
    );
}

#[test]
fn chain_runs_oldest_first_through_both_labels() {
    // m supersedes o1; n supersedes m.
    let docs = set(&[
        (
            &p("2026-11-01-o1"),
            &dec(
                "superseded",
                "2026-11-05",
                "closed: 2026-11-05\n",
                "**Superseded by:** [[2026-11-05-m]]",
            ),
        ),
        (
            &p("2026-11-05-m"),
            &dec(
                "superseded",
                "2026-11-09",
                "closed: 2026-11-09\n",
                "**Supersedes:** [[2026-11-01-o1]]\n\n**Superseded by:** [[2026-11-09-n]]",
            ),
        ),
        (
            &p("2026-11-09-n"),
            &dec("open", "2026-11-09", "", "**Supersedes:** [[2026-11-05-m]]"),
        ),
    ]);
    let want = vec![k("2026-11-01-o1"), k("2026-11-05-m"), k("2026-11-09-n")];
    for from in ["2026-11-01-o1", "2026-11-05-m", "2026-11-09-n"] {
        assert_eq!(chain(&docs, &k(from)), want, "from {from}");
    }
    assert_eq!(
        successor(docs.doc_of(&k("2026-11-05-m")).unwrap()),
        Some(k("2026-11-09-n"))
    );
    assert_eq!(successor(docs.doc_of(&k("2026-11-09-n")).unwrap()), None);
}

// mutation: follow only the `**Superseded by:**` line forward (a replacement written by hand, whose
// `**Supersedes:**` line the old decision never answers, then ends the chain at the old decision).
#[test]
fn chain_reaches_a_replacement_that_names_the_old_decision_but_is_not_named_back() {
    // n supersedes o by hand: o was not closed with a successor, and says nothing of n.
    let docs = set(&[
        (&p("2026-11-01-o"), &dec("open", "2026-11-01", "", "")),
        (
            &p("2026-11-05-n"),
            &dec("open", "2026-11-05", "", "**Supersedes:** [[2026-11-01-o]]"),
        ),
    ]);
    let want = vec![k("2026-11-01-o"), k("2026-11-05-n")];
    for from in ["2026-11-01-o", "2026-11-05-n"] {
        assert_eq!(chain(&docs, &k(from)), want, "from {from}");
    }
    // Two decisions that both name o are no single successor: the walk ends at o.
    let docs = set(&[
        (&p("2026-11-01-o"), &dec("open", "2026-11-01", "", "")),
        (
            &p("2026-11-05-n"),
            &dec("open", "2026-11-05", "", "**Supersedes:** [[2026-11-01-o]]"),
        ),
        (
            &p("2026-11-06-m"),
            &dec("open", "2026-11-06", "", "**Supersedes:** [[2026-11-01-o]]"),
        ),
    ]);
    assert_eq!(chain(&docs, &k("2026-11-01-o")), vec![k("2026-11-01-o")]);
}

/// m supersedes o1; n supersedes m. A plan file shares the stem of each of the three decisions, so
/// each key names two documents.
fn plan_stem_chain_set() -> DocSet {
    set(&[
        (
            &p("2026-11-01-o1"),
            &dec(
                "superseded",
                "2026-11-05",
                "closed: 2026-11-05\n",
                "**Superseded by:** [[2026-11-05-m]]",
            ),
        ),
        (
            &p("2026-11-05-m"),
            &dec(
                "superseded",
                "2026-11-09",
                "closed: 2026-11-09\n",
                "**Supersedes:** [[2026-11-01-o1]]\n\n**Superseded by:** [[2026-11-09-n]]",
            ),
        ),
        (
            &p("2026-11-09-n"),
            &dec("open", "2026-11-09", "", "**Supersedes:** [[2026-11-05-m]]"),
        ),
        (
            "docs/plans/2026-11-01-o1.md",
            "---\ntitle: plan\n---\nthe plan\n",
        ),
        (
            "docs/plans/2026-11-05-m.md",
            "---\ntitle: plan\n---\nthe plan\n",
        ),
        (
            "docs/plans/2026-11-09-n.md",
            "---\ntitle: plan\n---\nthe plan\n",
        ),
    ])
}

// mutation: `chain` resolves a key with `doc_of`, which refuses a key that other files share; or
// `decision_of` picks a document that is not a decision (the plan loaded here is one).
#[test]
fn chain_follows_decisions_whose_keys_are_also_a_plan_files_stem() {
    let docs = plan_stem_chain_set();
    for key in ["2026-11-01-o1", "2026-11-05-m", "2026-11-09-n"] {
        assert!(
            matches!(docs.index.resolve(&k(key)), Resolution::Many(_)),
            "the setup: {key} is ambiguous"
        );
    }
    let want = vec![k("2026-11-01-o1"), k("2026-11-05-m"), k("2026-11-09-n")];
    for from in ["2026-11-01-o1", "2026-11-05-m", "2026-11-09-n"] {
        assert_eq!(chain(&docs, &k(from)), want, "from {from}");
    }
}

// mutation: `decision_of` requires every path a key names to be loaded (the `filter_map` drop of
// unloaded paths becomes a collect into `Option<Vec<_>>`). In a real `timeline --entry` the plan
// files are in the index and never loaded.
#[test]
fn chain_follows_decisions_whose_plan_stem_files_are_indexed_but_not_loaded() {
    let mut docs = plan_stem_chain_set();
    docs.docs.retain(|path, _| !path.starts_with("docs/plans/"));
    for key in ["2026-11-01-o1", "2026-11-05-m", "2026-11-09-n"] {
        assert!(
            matches!(docs.index.resolve(&k(key)), Resolution::Many(_)),
            "the setup: {key} is ambiguous"
        );
        assert!(
            matches!(docs.doc_of(&k(key)), Err(Resolution::Many(_))),
            "the setup: {key} is refused by doc_of"
        );
    }
    assert_eq!(
        docs.docs.len(),
        3,
        "the setup: only the decisions are loaded"
    );
    let want = vec![k("2026-11-01-o1"), k("2026-11-05-m"), k("2026-11-09-n")];
    for from in ["2026-11-01-o1", "2026-11-05-m", "2026-11-09-n"] {
        assert_eq!(chain(&docs, &k(from)), want, "from {from}");
    }
}

// mutation: the uniqueness check of `decision_of` is removed (it takes the first decision of a key
// that names two).
#[test]
fn chain_stops_at_a_key_that_names_two_decisions() {
    // `2026-11-05-m` exists in two boxes: the walk cannot tell which one n replaced.
    let docs = set(&[
        (
            "docs/boxes/a/a/2026-11-05-m.md",
            &dec("open", "2026-11-05", "", ""),
        ),
        (
            "docs/boxes/b/b/2026-11-05-m.md",
            &dec("open", "2026-11-05", "", ""),
        ),
        (
            &p("2026-11-09-n"),
            &dec("open", "2026-11-09", "", "**Supersedes:** [[2026-11-05-m]]"),
        ),
    ]);
    assert_eq!(chain(&docs, &k("2026-11-09-n")), vec![k("2026-11-09-n")]);
}

fn history_docs() -> DocSet {
    let bug = "---\ntitle: bug\nclosed: 2026-11-20\n---\nbody\n";
    set(&[
        (
            &pb("s1", "2026-11-02-x"),
            &dec_on(
                "2026-11-02",
                "superseded",
                "2026-11-20",
                &format!(
                    "closed: 2026-11-20\n{}",
                    log(&[
                        "2026-11-02 open created me",
                        "2026-11-20 open -> superseded me"
                    ])
                ),
                "**Superseded by:** [[2026-11-18-y]]",
            ),
        ),
        (
            &pb("s2", "2026-11-18-y"),
            &dec_on(
                "2026-11-18",
                "open",
                "2026-11-19",
                &log(&["2026-11-18 open created me", "2026-11-19 open confirmed me"]),
                "**Supersedes:** [[2026-11-02-x]]",
            ),
        ),
        // No log: the entry's `created` date and status give its one item.
        (
            &pb("s1", "2026-11-02-z"),
            &dec_on("2026-11-02", "open", "2026-11-02", "", ""),
        ),
        ("docs/issues/2026-11-05-bug.md", bug),
    ])
}

fn item(date: &str, key: &str, collection: &str, kind: ItemKind) -> Item {
    Item {
        date: d(date),
        key: k(key),
        collection: CollectionPath::single(k(collection)),
        kind,
    }
}

#[test]
fn items_are_ordered_by_date_then_key_and_include_the_supersession() {
    let docs = history_docs();
    let open = || "open".to_string();
    assert_eq!(
        items(&docs, None, None),
        vec![
            item(
                "2026-11-02",
                "2026-11-02-x",
                "s1",
                ItemKind::Created { status: open() }
            ),
            item(
                "2026-11-02",
                "2026-11-02-z",
                "s1",
                ItemKind::Created { status: open() }
            ),
            item(
                "2026-11-18",
                "2026-11-18-y",
                "s2",
                ItemKind::Created { status: open() }
            ),
            item(
                "2026-11-19",
                "2026-11-18-y",
                "s2",
                ItemKind::Confirmed { status: open() }
            ),
            item(
                "2026-11-20",
                "2026-11-02-x",
                "s1",
                ItemKind::Changed {
                    from: open(),
                    to: "superseded".into()
                }
            ),
            item(
                "2026-11-20",
                "2026-11-02-x",
                "s1",
                ItemKind::SupersededBy {
                    by: k("2026-11-18-y")
                }
            ),
        ]
    );
    // One box, by folder.
    let only_s2 = items(&docs, Some(&["docs/boxes/s2/s2".to_string()]), None);
    assert_eq!(only_s2.len(), 2);
    assert!(only_s2.iter().all(|i| i.key == k("2026-11-18-y")));
    // `since` keeps an item on that date and every later one.
    let since = items(&docs, None, Some(d("2026-11-19")));
    assert_eq!(since.len(), 3);
    assert_eq!(since[0].date, d("2026-11-19"));
}

#[test]
fn an_edit_is_an_item_and_does_not_move_the_status_or_the_ending() {
    let docs = set(&[(
        &p("2026-11-02-x"),
        &dec_on(
            "2026-11-02",
            "superseded",
            "2026-11-05",
            &log(&[
                "2026-11-03 edited:confidence me",
                "2026-11-05 open -> superseded me",
                "2026-11-06 edited:title me",
            ]),
            "",
        ),
    )]);
    let all = items(&docs, None, None);
    let kinds: Vec<&ItemKind> = all.iter().map(|i| &i.kind).collect();
    // The log shows no creation item, so one is read from `created` and the first status that an
    // item shows: an edit shows none, so it is the `from` of the first change.
    assert_eq!(
        kinds,
        [
            &ItemKind::Created {
                status: "open".into()
            },
            &ItemKind::Edited {
                field: "confidence".into()
            },
            &ItemKind::Changed {
                from: "open".into(),
                to: "superseded".into()
            },
            &ItemKind::Edited {
                field: "title".into()
            },
        ]
    );
    // An edit after the ending does not move the date the decision left force.
    let meta = docs.docs.values().next().unwrap().meta.as_ref().unwrap();
    assert_eq!(left_force_on(meta), Some(d("2026-11-05")));
}

#[test]
fn in_force_at_counts_creation_and_leaving_force() {
    let docs = set(&[
        (
            &p("2026-11-10-x"),
            &dec_on(
                "2026-11-10",
                "superseded",
                "2026-11-20",
                &superseded_extra(),
                "**Superseded by:** [[2026-11-12-y]]",
            ),
        ),
        (
            &p("2026-11-12-y"),
            &dec_on("2026-11-12", "open", "2026-11-12", "", ""),
        ),
        (
            &p("2026-11-01-w"),
            &dec("done", "2026-11-05", "closed: 2026-11-12\n", ""),
        ),
    ]);
    let at = |date: &str| in_force_at(&docs, None, d(date));
    assert_eq!(at("2026-11-09"), vec![k("2026-11-01-w")]);
    assert_eq!(
        at("2026-11-15"),
        vec![k("2026-11-01-w"), k("2026-11-10-x"), k("2026-11-12-y")]
    );
    // Created on the date: in force that day. Left force on the date: out that day.
    assert_eq!(at("2026-11-10"), vec![k("2026-11-01-w"), k("2026-11-10-x")]);
    assert_eq!(at("2026-11-20"), vec![k("2026-11-01-w"), k("2026-11-12-y")]);
    assert_eq!(at("2026-11-25"), vec![k("2026-11-01-w"), k("2026-11-12-y")]);
    // The box filter, by folder.
    let dir = |name: &str| [format!("docs/boxes/{name}/{name}")];
    assert!(in_force_at(&docs, Some(&dir("other")), d("2026-11-15")).is_empty());
    assert_eq!(
        in_force_at(&docs, Some(&dir("s")), d("2026-11-15")).len(),
        3
    );
}

#[test]
fn an_archived_decision_in_force_stays_in_force() {
    let docs = set(&[
        (
            "docs/boxes/s/s/2026-11-01-old.md",
            &dec("done", "2026-11-01", "closed: 2026-11-05\n", ""),
        ),
        (
            &p("2026-11-02-a"),
            &dec("open", "2026-11-01", "", "**Rests on:** [[2026-11-01-old]]"),
        ),
    ]);
    assert_eq!(
        in_force_at(&docs, None, d("2026-11-25")),
        vec![k("2026-11-01-old"), k("2026-11-02-a")]
    );
    assert_eq!(
        assess(&docs, doc_of(&docs, "2026-11-02-a"), &tree(&[])),
        State::Unanchored
    );
}

#[test]
fn supersedes_target_live_names_a_target_still_in_force() {
    let docs = set(&[
        (
            &p("2026-11-01-old1"),
            &dec(
                "superseded",
                "2026-11-20",
                &superseded_extra(),
                "**Superseded by:** [[2026-11-15-n]]",
            ),
        ),
        (&p("2026-11-02-old2"), &dec("open", "2026-11-02", "", "")),
        (
            &p("2026-11-15-n"),
            &dec(
                "open",
                "2026-11-15",
                "",
                "**Supersedes:** [[2026-11-01-old1]]\n\n**Supersedes:** [[2026-11-02-old2]]\n\n**Supersedes:** [[2026-11-03-nowhere]]",
            ),
        ),
    ]);
    assert_eq!(
        supersedes_target_live(&docs, doc_of(&docs, "2026-11-15-n")),
        vec![k("2026-11-02-old2")]
    );
    assert!(supersedes_target_live(&docs, doc_of(&docs, "2026-11-02-old2")).is_empty());
}

#[test]
fn a_decision_whose_key_is_also_another_files_stem_is_still_judged() {
    // The decision `2026-11-02-a` and a plan share the stem, so the key names two documents.
    let docs = set(&[
        (
            &p("2026-11-02-a"),
            &dec("open", "2026-11-10", &anchors(&[("src/a.rs#f", 'a')]), ""),
        ),
        (
            "docs/plans/2026-11-02-a.md",
            "---\ntitle: plan\n---\nthe plan\n",
        ),
    ]);
    assert!(
        matches!(docs.index.resolve(&k("2026-11-02-a")), Resolution::Many(_)),
        "the setup: the key is ambiguous"
    );
    let doc = docs.docs.get(&p("2026-11-02-a")).expect("the decision");
    assert_eq!(
        assess(&docs, doc, &tree(&[("src/a.rs#f", hash_of('z'))])),
        State::Suspect(vec![Reason::AnchorChanged {
            target: "src/a.rs#f".into(),
            uncommitted: false,
        }])
    );

    // The same decision supersedes a decision still in force: the live target is named.
    let docs = set(&[
        (&p("2026-11-02-old"), &dec("open", "2026-11-02", "", "")),
        (
            &p("2026-11-15-n"),
            &dec(
                "open",
                "2026-11-15",
                "",
                "**Supersedes:** [[2026-11-02-old]]",
            ),
        ),
        (
            "docs/plans/2026-11-15-n.md",
            "---\ntitle: plan\n---\nplan\n",
        ),
    ]);
    assert_eq!(
        supersedes_target_live(
            &docs,
            docs.docs.get(&p("2026-11-15-n")).expect("the decision")
        ),
        vec![k("2026-11-02-old")]
    );
}
#[test]
fn supersedes_target_live_names_a_target_whose_key_is_also_a_plan_stem() {
    // The old decision is still in force and a plan shares its stem: the key names two documents.
    let docs = set(&[
        (&p("2026-11-02-old"), &dec("open", "2026-11-02", "", "")),
        (
            "docs/plans/2026-11-02-old.md",
            "---\ntitle: plan\n---\nplan\n",
        ),
        (
            &p("2026-11-15-n"),
            &dec(
                "open",
                "2026-11-15",
                "",
                "**Supersedes:** [[2026-11-02-old]]",
            ),
        ),
    ]);
    assert!(
        matches!(
            docs.index.resolve(&k("2026-11-02-old")),
            Resolution::Many(_)
        ),
        "the setup: the old key is ambiguous"
    );
    assert_eq!(
        supersedes_target_live(&docs, doc_of(&docs, "2026-11-15-n")),
        vec![k("2026-11-02-old")]
    );
}

#[test]
fn supersedes_target_live_does_not_name_a_shared_key_that_is_no_single_decision() {
    // Two decisions share the target's key, or the only decision is closed: none is named.
    let new = dec(
        "open",
        "2026-11-15",
        "",
        "**Supersedes:** [[2026-11-02-old]]",
    );
    let two = set(&[
        (
            &pb("a", "2026-11-02-old"),
            &dec("open", "2026-11-02", "", ""),
        ),
        (
            &pb("b", "2026-11-02-old"),
            &dec("open", "2026-11-02", "", ""),
        ),
        (&p("2026-11-15-n"), &new),
    ]);
    assert!(supersedes_target_live(&two, doc_of(&two, "2026-11-15-n")).is_empty());
    let closed = set(&[
        (
            &p("2026-11-02-old"),
            &dec("superseded", "2026-11-20", &superseded_extra(), ""),
        ),
        (
            "docs/plans/2026-11-02-old.md",
            "---\ntitle: plan\n---\nplan\n",
        ),
        (&p("2026-11-15-n"), &new),
    ]);
    assert!(supersedes_target_live(&closed, doc_of(&closed, "2026-11-15-n")).is_empty());
}

#[test]
fn a_decision_ended_with_no_log_and_no_closed_date_ends_on_its_status_since() {
    // Superseded, with no log item and no `closed`: `status_since` stands in for the ending.
    let docs = set(&[
        (
            &p("2026-11-05-x"),
            &dec_on("2026-11-05", "superseded", "2026-11-20", "", ""),
        ),
        (
            &p("2026-11-06-c"),
            &dec_on(
                "2026-11-06",
                "open",
                "2026-11-10",
                "",
                "**Rests on:** [[2026-11-05-x]]",
            ),
        ),
    ]);
    let x = meta_of(&docs, "2026-11-05-x");
    assert_eq!(left_force_on(x), None, "no dated ending of its own");
    let State::Suspect(reasons) = assess(&docs, doc_of(&docs, "2026-11-06-c"), &tree(&[])) else {
        panic!("a citation that ended after `status_since` makes the citer suspect")
    };
    assert_eq!(
        reasons,
        vec![Reason::RestsOnEnded {
            key: k("2026-11-05-x"),
            how: Ended::SupersededBy(None)
        }]
    );
    let at = |date: &str| in_force_at(&docs, None, d(date));
    assert_eq!(at("2026-11-19"), vec![k("2026-11-05-x"), k("2026-11-06-c")]);
    assert_eq!(at("2026-11-20"), vec![k("2026-11-06-c")]);
}

#[test]
fn a_log_with_no_creation_item_still_gives_the_created_item_first() {
    // Two decisions from a box that writes no `created` log line: one reaffirmed, one superseded.
    let docs = set(&[
        (
            &pb("s1", "2026-11-02-r"),
            &dec_on(
                "2026-11-02",
                "open",
                "2026-11-10",
                &log(&["2026-11-10 open confirmed me"]),
                "",
            ),
        ),
        (
            &pb("s1", "2026-11-03-q"),
            &dec_on(
                "2026-11-03",
                "superseded",
                "2026-11-20",
                &format!(
                    "closed: 2026-11-20\n{}",
                    log(&["2026-11-20 open -> superseded me"])
                ),
                "",
            ),
        ),
    ]);
    let open = || "open".to_string();
    assert_eq!(
        items(&docs, None, None),
        vec![
            item(
                "2026-11-02",
                "2026-11-02-r",
                "s1",
                ItemKind::Created { status: open() }
            ),
            item(
                "2026-11-03",
                "2026-11-03-q",
                "s1",
                ItemKind::Created { status: open() }
            ),
            item(
                "2026-11-10",
                "2026-11-02-r",
                "s1",
                ItemKind::Confirmed { status: open() }
            ),
            item(
                "2026-11-20",
                "2026-11-03-q",
                "s1",
                ItemKind::Changed {
                    from: open(),
                    to: "superseded".into()
                }
            ),
        ]
    );
}

#[test]
fn a_changed_anchor_in_a_file_with_uncommitted_edits_says_so_and_an_unchanged_one_stays_fresh() {
    let a = p("a");
    let docs = set(&[(
        a.as_str(),
        &dec(
            "accepted",
            "2026-11-01",
            &anchors(&[("src/a.rs", '1'), ("src/b.rs", '2'), ("src/c.rs", '3')]),
            "body",
        ),
    )]);
    let edited = |digit| match hash_of(digit) {
        AnchorState::Hash(h) => AnchorState::Edited(h),
        other => other,
    };
    // a.rs: the file has uncommitted edits, but the anchored text is as written: fresh.
    // b.rs: the anchored text changed, and the file has uncommitted edits.
    // c.rs: the anchored text changed, and the file equals HEAD.
    let hash = tree(&[
        ("src/a.rs", edited('1')),
        ("src/b.rs", edited('9')),
        ("src/c.rs", hash_of('8')),
    ]);

    let reasons = anchor_reasons(meta_of(&docs, "a"), &hash);
    assert_eq!(
        reasons,
        vec![
            Reason::AnchorChanged {
                target: "src/b.rs".to_string(),
                uncommitted: true
            },
            Reason::AnchorChanged {
                target: "src/c.rs".to_string(),
                uncommitted: false
            },
        ]
    );
    assert_eq!(
        reasons[0].to_string(),
        "anchor src/b.rs changed (the file has uncommitted edits)"
    );
    assert_eq!(reasons[1].to_string(), "anchor src/c.rs changed");
}

#[test]
fn anchor_reasons_names_a_changed_and_a_gone_anchor_and_nothing_for_a_fresh_one() {
    let a = p("a");
    let docs = set(&[(
        a.as_str(),
        &dec(
            "accepted",
            "2026-11-01",
            &anchors(&[("src/a.rs", '1'), ("src/b.rs", '2'), ("src/c.rs", '3')]),
            "body",
        ),
    )]);
    let hash = tree(&[
        ("src/a.rs", hash_of('1')),
        ("src/b.rs", hash_of('9')),
        ("src/c.rs", AnchorState::Gone("x".to_string())),
    ]);

    assert_eq!(
        anchor_reasons(meta_of(&docs, "a"), &hash),
        vec![
            Reason::AnchorChanged {
                target: "src/b.rs".to_string(),
                uncommitted: false,
            },
            Reason::AnchorGone {
                target: "src/c.rs".to_string(),
                why: "x".to_string()
            },
        ]
    );
}

#[test]
fn anchor_list_reasons_matches_anchor_reasons_on_an_entry() {
    let a = p("a");
    let docs = set(&[(
        a.as_str(),
        &dec(
            "accepted",
            "2026-11-01",
            &anchors(&[("src/a.rs", '1'), ("src/b.rs", '2'), ("src/c.rs", '3')]),
            "body",
        ),
    )]);
    let hash = tree(&[
        ("src/a.rs", hash_of('1')),
        ("src/b.rs", hash_of('9')),
        ("src/c.rs", AnchorState::Gone("x".to_string())),
    ]);
    let meta = meta_of(&docs, "a");
    let via_list = anchor_list_reasons(&meta.anchors, &hash);
    assert_eq!(via_list.len(), 2, "one changed and one gone");
    assert_eq!(via_list, anchor_reasons(meta, &hash));
}

#[test]
fn assess_anchors_is_suspect_for_a_stale_anchor_fresh_for_a_match_and_unanchored_for_none() {
    let a = p("a");
    let b = p("b");
    let docs = set(&[
        (
            a.as_str(),
            &dec(
                "accepted",
                "2026-11-01",
                &anchors(&[("src/a.rs", '1'), ("src/b.rs", '2')]),
                "body",
            ),
        ),
        (b.as_str(), &dec("accepted", "2026-11-01", "", "body")),
    ]);
    let stale = tree(&[("src/a.rs", hash_of('1')), ("src/b.rs", hash_of('9'))]);
    assert_eq!(
        assess_anchors(meta_of(&docs, "a"), &stale),
        State::Suspect(vec![Reason::AnchorChanged {
            target: "src/b.rs".to_string(),
            uncommitted: false,
        }])
    );
    let matching = tree(&[("src/a.rs", hash_of('1')), ("src/b.rs", hash_of('2'))]);
    assert_eq!(assess_anchors(meta_of(&docs, "a"), &matching), State::Fresh);
    assert_eq!(
        assess_anchors(meta_of(&docs, "b"), &|_| panic!("no anchor, no hash")),
        State::Unanchored
    );
}

#[test]
fn rests_on_and_supersedes_return_local_keys_in_order_without_duplicates_or_self_and_ignore_other_labels(
) {
    let body = "\
**Rests on:** [[2026-11-01-second]] and [[2026-11-01-first|alias]]\n\
and continuation [[2026-11-01-second]] [[2026-11-10-cur]] [[other:2026-11-01-ext]]\n\
\n\
**Rests On:** [[2026-11-01-third]]\n\
\n\
**Supersedes:** [[2026-11-01-old-b]], [[2026-11-01-old-a]], [[2026-11-01-old-b]], [[2026-11-10-cur]]\n\
\n\
**Context:** [[2026-11-01-context-only]]\n\
\n\
**Superseded by:** [[2026-11-20-next]]\n";
    let docs = set(&[(&p("2026-11-10-cur"), &dec("open", "2026-11-10", "", body))]);
    let doc = doc_of(&docs, "2026-11-10-cur");
    assert_eq!(
        rests_on(doc),
        vec![
            k("2026-11-01-second"),
            k("2026-11-01-first"),
            k("2026-11-01-third"),
        ]
    );
    assert_eq!(
        supersedes(doc),
        vec![k("2026-11-01-old-b"), k("2026-11-01-old-a")]
    );
}
