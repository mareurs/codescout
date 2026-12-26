//! The timeline judgements over in-memory document sets: no checkout, no git, no clock.

use std::collections::BTreeMap;

use super::load::{AnchorState, DocSet};
use super::*;
use crate::librarian::kg::repo_graph::RepoGraph;
use crate::librarian::lifecycle::address::CollectionPath;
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
fn suspicion_propagates_multi_hop_across_rests_on_and_implements_into_all_downstream_kinds() {
    // D (task) implements C (spec), C rests on L (law), L rests on A, A rests on B, B's anchor changed.
    let law_doc =
        "---\nentry_kind: law\ntitle: law l\nstatus: in-force\nstatus_since: 2026-11-10\ncreated: 2026-11-01\n---\n**Rests on:** [[2026-11-02-a]]\n";
    let spec_doc =
        "---\nkind: spec\nstatus: active\ntitle: spec c\n---\n**Rests on:** [[2026-11-03-l]]\n";
    let task_doc = "---\nentry_kind: task\ntitle: task d\nstatus: open\nstatus_since: 2026-11-10\ncreated: 2026-11-01\n---\n**Implements:** [[2026-11-04-spec]]\n";
    let docs = set(&[
        (
            &p("2026-11-01-b"),
            &dec("open", "2026-11-10", &anchors(&[("src/b.rs#g", 'b')]), ""),
        ),
        (
            &p("2026-11-02-a"),
            &dec("open", "2026-11-10", "", "**Rests on:** [[2026-11-01-b]]"),
        ),
        ("docs/boxes/laws/laws/2026-11-03-l.md", law_doc),
        ("docs/superpowers/specs/2026-11-04-spec.md", spec_doc),
        ("docs/boxes/work/tasks/2026-11-05-task.md", task_doc),
    ]);
    let t = tree(&[("src/b.rs#g", hash_of('x'))]);
    assert_eq!(
        assess(&docs, doc_of(&docs, "2026-11-01-b"), &t),
        State::Suspect(vec![Reason::AnchorChanged {
            target: "src/b.rs#g".into(),
            uncommitted: false,
        }])
    );
    let State::Suspect(reasons_a) = assess(&docs, doc_of(&docs, "2026-11-02-a"), &t) else {
        panic!("A rests on a suspect decision")
    };
    assert_eq!(
        reasons_a,
        vec![Reason::RestsOnSuspect {
            rel: SuspectEdge::RestsOn,
            key: k("2026-11-01-b"),
            via: Vec::new(),
            cause: "anchor src/b.rs#g changed".into(),
        }]
    );
    assert_eq!(
        reasons_a[0].to_string(),
        "rests on [[2026-11-01-b]], which is suspect (anchor src/b.rs#g changed)"
    );

    let State::Suspect(reasons_l) = assess(&docs, doc_of(&docs, "2026-11-03-l"), &t) else {
        panic!("2-hop law L must become suspect")
    };
    assert_eq!(
        reasons_l[0].to_string(),
        "rests on [[2026-11-02-a]] -> [[2026-11-01-b]]: anchor src/b.rs#g changed"
    );

    let State::Suspect(reasons_spec) = assess(&docs, doc_of(&docs, "2026-11-04-spec"), &t) else {
        panic!("3-hop spec C must become suspect")
    };
    assert_eq!(
        reasons_spec[0].to_string(),
        "rests on [[2026-11-03-l]] -> [[2026-11-02-a]] -> [[2026-11-01-b]]: anchor src/b.rs#g changed"
    );

    let State::Suspect(reasons_task) = assess(&docs, doc_of(&docs, "2026-11-05-task"), &t) else {
        panic!("4-hop open task D implementing spec C must become suspect")
    };
    assert_eq!(
        reasons_task[0].to_string(),
        "implements [[2026-11-04-spec]] -> [[2026-11-03-l]] -> [[2026-11-02-a]] -> [[2026-11-01-b]]: anchor src/b.rs#g changed"
    );
}

/// An entry of the kind `design`, which no verb reaffirms, in force since 2026-11-10.
fn design(extra: &str, body: &str) -> String {
    format!(
        "---\nentry_kind: design\ntitle: t\nstatus: adopted\nstatus_since: 2026-11-10\n\
         created: 2026-11-01\n{extra}---\n{body}\n"
    )
}

/// A decision of 2026-11-01 that `reaffirm` confirmed on `on`.
fn confirmed(on: &str, body: &str) -> String {
    let lines = [
        "2026-11-01 open created me".to_string(),
        format!("{on} open confirmed me"),
    ];
    dec("open", on, &log(&[&lines[0], &lines[1]]), body)
}

/// The reasons that make the entry `key` suspect, as the views print them.
fn reasons_of(docs: &DocSet, key: &str, states: &[(&str, AnchorState)]) -> Vec<String> {
    match assess(docs, doc_of(docs, key), &tree(states)) {
        State::Suspect(reasons) => reasons.iter().map(ToString::to_string).collect(),
        _ => Vec::new(),
    }
}

#[test]
fn a_confirmation_after_an_upstream_ending_clears_the_chain_and_an_earlier_one_does_not() {
    // D rests on the design P, and P rests on F, superseded on 2026-11-20 after P's status_since.
    let judged = |d: String| {
        let docs = set(&[
            (
                &p("2026-11-01-f"),
                &dec("superseded", "2026-11-20", &superseded_extra(), ""),
            ),
            (
                &p("2026-11-02-p"),
                &design("", "**Rests on:** [[2026-11-01-f]]"),
            ),
            (&p("2026-11-03-d"), &d),
        ]);
        reasons_of(&docs, "2026-11-03-d", &[])
    };
    let rests = "**Rests on:** [[2026-11-02-p]]";
    let suspect =
        ["rests on [[2026-11-02-p]], which is suspect (rests on [[2026-11-01-f]], which was superseded)"];
    assert_eq!(judged(confirmed("2026-11-19", rests)), suspect);
    // Dates are days: a confirmation on the day of the ending counts as later, as for a direct citation.
    assert!(judged(confirmed("2026-11-20", rests)).is_empty());
    assert!(judged(confirmed("2026-11-25", rests)).is_empty());
    // A decision that was only written or accepted after the ending may not know of it.
    assert_eq!(
        judged(dec_on("2026-11-25", "open", "2026-11-25", "", rests)),
        suspect
    );
    let accepted = log(&[
        "2026-11-01 proposed created me",
        "2026-11-25 proposed -> accepted me",
    ]);
    assert_eq!(
        judged(dec("accepted", "2026-11-25", &accepted, rests)),
        suspect
    );
}

#[test]
fn a_confirmation_clears_only_the_upstream_endings_before_it() {
    let ended = |on: &str| dec("dropped", on, &format!("closed: {on}\n"), "");
    let docs = set(&[
        (&p("2026-11-01-f"), &ended("2026-11-20")),
        (&p("2026-11-01-g"), &ended("2026-11-28")),
        (
            &p("2026-11-02-p"),
            &design(
                "",
                "**Rests on:** [[2026-11-01-f]]\n**Rests on:** [[2026-11-01-g]]",
            ),
        ),
        (
            &p("2026-11-03-d"),
            &confirmed("2026-11-25", "**Rests on:** [[2026-11-02-p]]"),
        ),
    ]);
    assert_eq!(
        reasons_of(&docs, "2026-11-03-d", &[]),
        ["rests on [[2026-11-02-p]], which is suspect (rests on [[2026-11-01-g]], which was dropped)"]
    );
}

#[test]
fn a_confirmation_does_not_clear_an_upstream_cause_that_has_no_date() {
    let docs = set(&[
        (
            &p("2026-11-02-p"),
            &design(
                &anchors(&[("src/b.rs#g", 'b')]),
                "**Rests on:** [[2026-11-01-gone]]",
            ),
        ),
        (
            &p("2026-11-03-d"),
            &confirmed("2026-12-30", "**Rests on:** [[2026-11-02-p]]"),
        ),
    ]);
    assert_eq!(
        reasons_of(&docs, "2026-11-03-d", &[("src/b.rs#g", hash_of('x'))]),
        ["rests on [[2026-11-02-p]], which is suspect (anchor src/b.rs#g changed)"]
    );
    assert_eq!(
        reasons_of(&docs, "2026-11-03-d", &[("src/b.rs#g", hash_of('b'))]),
        ["rests on [[2026-11-02-p]], which is suspect (rests on [[2026-11-01-gone]], which names no document)"]
    );
}

#[test]
fn a_confirmed_entry_between_stops_the_chain_and_an_unconfirmed_longer_path_still_carries_it() {
    let f = dec("superseded", "2026-11-20", &superseded_extra(), "");
    let ending = design("", "**Rests on:** [[2026-11-01-f]]");
    let rests = |since: &str, on: &str| dec("open", since, "", &format!("**Rests on:** [[{on}]]"));
    let m = confirmed("2026-11-25", "**Rests on:** [[2026-11-02-p]]");
    let mut docs = vec![
        (p("2026-11-01-f"), f),
        (p("2026-11-02-p"), ending),
        (p("2026-11-03-m"), m),
        (p("2026-11-06-r"), rests("2026-11-10", "2026-11-03-m")),
        (p("2026-11-07-d"), rests("2026-11-10", "2026-11-06-r")),
    ];
    let judged = |docs: &[(String, String)]| {
        let docs = DocSet::from_texts(docs.iter().cloned());
        reasons_of(&docs, "2026-11-07-d", &[])
    };
    assert!(judged(&docs).is_empty());
    // R also reaches P by two entries that nobody confirmed. The search meets P first through M.
    docs[3].1 = dec(
        "open",
        "2026-11-10",
        "",
        "**Rests on:** [[2026-11-03-m]]\n**Rests on:** [[2026-11-04-x]]",
    );
    docs.push((p("2026-11-04-x"), rests("2026-11-10", "2026-11-05-y")));
    docs.push((p("2026-11-05-y"), rests("2026-11-10", "2026-11-02-p")));
    assert_eq!(
        judged(&docs),
        ["rests on [[2026-11-06-r]] -> [[2026-11-04-x]] -> [[2026-11-05-y]] -> [[2026-11-02-p]]: rests on [[2026-11-01-f]], which was superseded"]
    );
}

#[test]
fn proposed_is_not_in_force_and_enters_force_only_when_accepted() {
    let still_proposed = dec_on(
        "2026-11-01",
        "proposed",
        "2026-11-01",
        &log(&["2026-11-01 proposed created me"]),
        "",
    );
    let accepted_later = dec_on(
        "2026-11-01",
        "accepted",
        "2026-11-10",
        &log(&[
            "2026-11-01 proposed created me",
            "2026-11-10 proposed -> accepted me",
        ]),
        "",
    );
    let dropped_proposal = dec_on(
        "2026-11-01",
        "dropped",
        "2026-11-08",
        &format!(
            "closed: 2026-11-08\n{}",
            log(&[
                "2026-11-01 proposed created me",
                "2026-11-08 proposed -> dropped me"
            ])
        ),
        "",
    );
    let docs = set(&[
        (&p("2026-11-01-prop"), &still_proposed),
        (&p("2026-11-01-acc"), &accepted_later),
        (&p("2026-11-01-drop"), &dropped_proposal),
    ]);
    assert!(is_proposed(meta_of(&docs, "2026-11-01-prop")));
    assert!(!in_force(meta_of(&docs, "2026-11-01-prop")));
    assert!(!has_left_force(meta_of(&docs, "2026-11-01-prop")));
    assert!(in_force(meta_of(&docs, "2026-11-01-acc")));
    assert!(!in_force(meta_of(&docs, "2026-11-01-drop")));
    assert!(has_left_force(meta_of(&docs, "2026-11-01-drop")));

    // On 2026-11-05 none of the three was in force yet.
    assert!(in_force_at(&docs, None, d("2026-11-05")).is_empty());
    // On 2026-11-10 only `acc` entered force.
    assert_eq!(
        in_force_at(&docs, None, d("2026-11-10")),
        vec![k("2026-11-01-acc")]
    );
}

#[test]
fn three_node_cycle_with_no_root_cause_is_not_suspect_and_shortest_path_wins_in_diamond() {
    // 3-node cycle p -> q -> r -> p with no anchors/ended targets: terminates cleanly, not suspect.
    let cycle_docs = set(&[
        (
            &p("p"),
            &dec("open", "2026-11-10", "", "**Rests on:** [[q]]"),
        ),
        (
            &p("q"),
            &dec("open", "2026-11-10", "", "**Rests on:** [[r]]"),
        ),
        (
            &p("r"),
            &dec("open", "2026-11-10", "", "**Rests on:** [[p]]"),
        ),
    ]);
    assert_eq!(
        assess(&cycle_docs, doc_of(&cycle_docs, "p"), &tree(&[])),
        State::Unanchored
    );

    // Diamond: top -> mid -> root (1 intermediate) and top -> mid -> detour -> root (2 intermediates).
    let diamond = set(&[
        (
            &p("root"),
            &dec("open", "2026-11-10", &anchors(&[("src/r.rs", '1')]), ""),
        ),
        (
            &p("detour"),
            &dec("open", "2026-11-10", "", "**Rests on:** [[root]]"),
        ),
        (
            &p("mid"),
            &dec(
                "open",
                "2026-11-10",
                "",
                "**Rests on:** [[detour]]\n\n**Rests on:** [[root]]",
            ),
        ),
        (
            &p("top"),
            &dec("open", "2026-11-10", "", "**Rests on:** [[mid]]"),
        ),
    ]);
    let State::Suspect(rs) = assess(
        &diamond,
        doc_of(&diamond, "top"),
        &tree(&[("src/r.rs", hash_of('9'))]),
    ) else {
        panic!("expected suspect");
    };
    assert_eq!(
        rs[0].to_string(),
        "rests on [[mid]] -> [[root]]: anchor src/r.rs changed"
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
            rel: SuspectEdge::RestsOn,
            key: k("2026-11-05-y"),
            via: Vec::new(),
            cause: "anchor src/y.rs#f changed".into(),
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
        address: Address {
            box_key: k(collection),
            collection: CollectionPath::single(k(collection)),
        },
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

#[test]
fn in_force_at_tracks_demotion_to_proposed_and_subsequent_reacceptance() {
    let demoted_then_reaccepted = dec_on(
        "2026-11-01",
        "accepted",
        "2026-11-10",
        &log(&[
            "2026-11-01 accepted created me",
            "2026-11-05 accepted -> proposed me",
            "2026-11-10 proposed -> accepted me",
        ]),
        "",
    );
    let currently_demoted = dec_on(
        "2026-11-01",
        "proposed",
        "2026-11-06",
        &log(&[
            "2026-11-01 accepted created me",
            "2026-11-06 accepted -> proposed me",
        ]),
        "",
    );
    let docs = set(&[
        (&p("2026-11-01-flip"), &demoted_then_reaccepted),
        (&p("2026-11-01-now-prop"), &currently_demoted),
    ]);
    assert!(!in_force(meta_of(&docs, "2026-11-01-now-prop")));

    // Before demotions: both in force on 2026-11-03.
    assert_eq!(
        in_force_at(&docs, None, d("2026-11-03")),
        vec![k("2026-11-01-flip"), k("2026-11-01-now-prop")]
    );
    // On 2026-11-05 `flip` demoted to `proposed`, `now-prop` still `accepted`.
    assert_eq!(
        in_force_at(&docs, None, d("2026-11-05")),
        vec![k("2026-11-01-now-prop")]
    );
    // During window 2026-11-08: both are `proposed`, neither is in force!
    assert!(in_force_at(&docs, None, d("2026-11-08")).is_empty());
    // On and after 2026-11-10: `flip` re-entered `accepted`, `now-prop` remains `proposed` (out of force).
    assert_eq!(
        in_force_at(&docs, None, d("2026-11-10")),
        vec![k("2026-11-01-flip")]
    );
    assert_eq!(
        in_force_at(&docs, None, d("2026-11-15")),
        vec![k("2026-11-01-flip")]
    );
}

#[test]
fn conflicts_with_excludes_dropped_superseded_and_promoted_counterparts() {
    let live_a = dec(
        "accepted",
        "2026-11-01",
        "",
        "**Conflicts with:** [[2026-11-02-dropped]]\n\n**Conflicts with:** [[2026-11-04-prop]]\n",
    );
    let dropped_b = dec("dropped", "2026-11-05", "closed: 2026-11-05\n", "");
    let superseded_c = dec(
        "superseded",
        "2026-11-06",
        "closed: 2026-11-06\n",
        "**Conflicts with:** [[2026-11-01-live]]\n",
    );
    let live_prop = dec("proposed", "2026-11-04", "", "");

    let docs = set(&[
        (&p("2026-11-01-live"), &live_a),
        (&p("2026-11-02-dropped"), &dropped_b),
        (&p("2026-11-03-superseded"), &superseded_c),
        (&p("2026-11-04-prop"), &live_prop),
    ]);
    // Only the live/pending `2026-11-04-prop` remains; ended counterparts are filtered out.
    assert_eq!(
        conflicts_with(&docs, doc_of(&docs, "2026-11-01-live")),
        vec![k("2026-11-04-prop")]
    );
    assert_eq!(
        conflicts_with(&docs, doc_of(&docs, "2026-11-04-prop")),
        vec![k("2026-11-01-live")]
    );
    assert!(conflicts_with(&docs, doc_of(&docs, "2026-11-02-dropped")).is_empty());
    assert!(conflicts_with(&docs, doc_of(&docs, "2026-11-03-superseded")).is_empty());
}

#[test]
fn three_node_cycle_with_direct_anchor_drift_on_one_node_propagates_without_self_loop() {
    // p -> q -> r -> p, where `r` has a direct `AnchorChanged` root cause on `src/r.rs#f`.
    let docs = set(&[
        (
            &p("p"),
            &dec("open", "2026-11-10", "", "**Rests on:** [[q]]"),
        ),
        (
            &p("q"),
            &dec("open", "2026-11-10", "", "**Rests on:** [[r]]"),
        ),
        (
            &p("r"),
            &dec(
                "open",
                "2026-11-10",
                &anchors(&[("src/r.rs#f", '1')]),
                "**Rests on:** [[p]]",
            ),
        ),
    ]);
    let t = tree(&[("src/r.rs#f", hash_of('9'))]);

    // `r` reports ONLY its direct `AnchorChanged` (no 3-hop `r -> p -> q -> r` self-loop!).
    assert_eq!(
        assess(&docs, doc_of(&docs, "r"), &t),
        State::Suspect(vec![Reason::AnchorChanged {
            target: "src/r.rs#f".into(),
            uncommitted: false,
        }])
    );

    // `q` reports 1-hop `rests on [[r]], which is suspect (...)`.
    let State::Suspect(q_reasons) = assess(&docs, doc_of(&docs, "q"), &t) else {
        panic!("q must be suspect")
    };
    assert_eq!(q_reasons.len(), 1);
    assert_eq!(
        q_reasons[0].to_string(),
        "rests on [[r]], which is suspect (anchor src/r.rs#f changed)"
    );

    // `p` reports 2-hop `rests on [[q]] -> [[r]]: anchor src/r.rs#f changed`.
    let State::Suspect(p_reasons) = assess(&docs, doc_of(&docs, "p"), &t) else {
        panic!("p must be suspect")
    };
    assert_eq!(p_reasons.len(), 1);
    assert_eq!(
        p_reasons[0].to_string(),
        "rests on [[q]] -> [[r]]: anchor src/r.rs#f changed"
    );
}

#[test]
fn load_for_box_propagates_three_hop_inverse_labels_identically_under_derived_db_and_read_door_fallback(
) {
    use crate::librarian::derived::reader::open_fresh;
    use crate::librarian::derived::testkit::{committed_checkout, opted_in};
    use crate::librarian::lifecycle::anchor::hash_text;
    use crate::librarian::lifecycle::timeline::load::load_for_box;

    let h1 = hash_text("pub fn core_fn() -> u32 { 1 }\n");
    // 3 boxes:
    // - `b1` holds `root-adr` (anchored on `src/core.rs#core_fn`) which writes `**Supports:** [[mid-spec]]`
    //   -> canonical `mid-spec --rests_on--> root-adr`
    // - `b2` holds `mid-spec` which writes `**Implemented by:** [[top-law]]`
    //   -> canonical `top-law --implements--> mid-spec`
    // - `b3` holds `top-law` (writes NO outgoing citations itself!).
    let readme = "---\nkind: collection\ntitle: C\nlifetime: ledger\nentry_kinds: [decision, law]\n\
        anchored_kinds: [decision, law]\njudged_kinds: [decision, law]\n\
        statuses: {accepted: open, superseded: terminal, dropped: terminal}\ninitial_status: accepted\n---\nC.\n";
    let root_adr = format!(
        "---\nentry_kind: decision\ntitle: Root ADR\nstatus: accepted\nstatus_since: 2026-12-01\n\
         created: 2026-12-01\nanchors:\n- src/core.rs#core_fn sha256:{h1}\n---\n\
         ## Relations\n\n**Supports:** [[mid-spec]]\n"
    );
    let mid_spec =
        "---\nentry_kind: decision\ntitle: Mid Spec\nstatus: accepted\nstatus_since: 2026-12-01\n\
        created: 2026-12-01\n---\n## Relations\n\n**Implemented by:** [[top-law]]\n";
    let top_law =
        "---\nentry_kind: law\ntitle: Top Law\nstatus: accepted\nstatus_since: 2026-12-01\n\
        created: 2026-12-01\n---\nTop law with zero outgoing links of its own.\n";

    let files = [
        ("src/core.rs", "pub fn core_fn() -> u32 { 1 }\n"),
        ("docs/boxes/b1/b1/readme.md", readme),
        ("docs/boxes/b1/b1/root-adr.md", root_adr.as_str()),
        ("docs/boxes/b2/b2/readme.md", readme),
        ("docs/boxes/b2/b2/mid-spec.md", mid_spec),
        ("docs/boxes/b3/b3/readme.md", readme),
        ("docs/boxes/b3/b3/top-law.md", top_law),
    ];

    // 1. `derived.db` fast path (`opted_in`).
    let (_tmp_opt, opt_root) = opted_in(&files);
    let _ = open_fresh(&opt_root).unwrap();
    // 2. `ReadDoor` fallback (`!opted_in`).
    let tmp_fb = tempfile::tempdir().unwrap();
    committed_checkout(tmp_fb.path(), &files);

    let drifted_tree = tree(&[("src/core.rs#core_fn", hash_of('z'))]);
    let mut rendered = Vec::new();
    for root in [&opt_root, tmp_fb.path()] {
        let loaded =
            load_for_box(&RepoGraph::new(root), &[String::from("docs/boxes/b3/b3")]).unwrap();
        let top_doc = loaded.doc_of(&k("top-law")).expect("top-law loaded");
        assert!(
            loaded.doc_of(&k("mid-spec")).is_ok(),
            "mid-spec loaded via inverse Implemented by"
        );
        assert!(
            loaded.doc_of(&k("root-adr")).is_ok(),
            "root-adr loaded via 2nd-hop inverse Supports"
        );
        let State::Suspect(reasons) = assess(&loaded, top_doc, &drifted_tree) else {
            panic!(
                "top-law must be suspect via 2-hop inverse edges in {:?}",
                root
            );
        };
        assert_eq!(
            reasons[0].to_string(),
            "implements [[mid-spec]] -> [[root-adr]]: anchor src/core.rs#core_fn changed"
        );
        rendered.push(reasons);
    }
    assert_eq!(
        rendered[0], rendered[1],
        "derived.db and ReadDoor fallback must match identically"
    );
}

#[test]
fn design_closed_as_adopted_or_done_does_not_end_what_rests_on_it_while_dropped_or_superseded_does()
{
    let design_adopted = "---\nkind: entry\nentry_kind: design\nstatus: adopted\ncreated: 2026-01-01\nstatus_since: 2026-01-20\nclosed: 2026-01-20\ntitle: Design A\n---\nBuilt.\n";
    let design_done = "---\nkind: entry\nentry_kind: design\nstatus: done\ncreated: 2026-01-01\nstatus_since: 2026-01-20\nclosed: 2026-01-20\ntitle: Design B\n---\nDone.\n";
    let design_dropped = "---\nkind: entry\nentry_kind: design\nstatus: dropped\ncreated: 2026-01-01\nstatus_since: 2026-01-20\nclosed: 2026-01-20\ntitle: Design Dropped\n---\nDropped.\n";
    let design_wontfix = "---\nkind: entry\nentry_kind: design\nstatus: wontfix\ncreated: 2026-01-01\nstatus_since: 2026-01-20\nclosed: 2026-01-20\ntitle: Design Wontfix\n---\nRejected.\n";
    let plan_adopted = "---\nkind: entry\nentry_kind: plan\nstatus: approved\ncreated: 2026-01-05\nstatus_since: 2026-01-05\ntitle: Plan A\n---\n**Rests on:** [[2026-01-01-design-a]]\n";
    let plan_done = "---\nkind: entry\nentry_kind: plan\nstatus: approved\ncreated: 2026-01-05\nstatus_since: 2026-01-05\ntitle: Plan B\n---\n**Rests on:** [[2026-01-01-design-b]]\n";
    let plan_dropped = "---\nkind: entry\nentry_kind: plan\nstatus: approved\ncreated: 2026-01-05\nstatus_since: 2026-01-05\ntitle: Plan Dropped\n---\n**Rests on:** [[2026-01-01-design-dropped]]\n";
    let plan_wontfix = "---\nkind: entry\nentry_kind: plan\nstatus: approved\ncreated: 2026-01-05\nstatus_since: 2026-01-05\ntitle: Plan Wontfix\n---\n**Rests on:** [[2026-01-01-design-wontfix]]\n";

    let docs = set(&[
        (
            "docs/boxes/design/design/2026-01-01-design-a.md",
            design_adopted,
        ),
        (
            "docs/boxes/design/design/2026-01-01-design-b.md",
            design_done,
        ),
        (
            "docs/boxes/design/design/2026-01-01-design-dropped.md",
            design_dropped,
        ),
        (
            "docs/boxes/design/design/2026-01-01-design-wontfix.md",
            design_wontfix,
        ),
        (
            "docs/boxes/design/design/2026-01-05-plan-a.md",
            plan_adopted,
        ),
        ("docs/boxes/design/design/2026-01-05-plan-b.md", plan_done),
        (
            "docs/boxes/design/design/2026-01-05-plan-dropped.md",
            plan_dropped,
        ),
        (
            "docs/boxes/design/design/2026-01-05-plan-wontfix.md",
            plan_wontfix,
        ),
        (
            &p("2026-01-25-decision-a"),
            &dec(
                "adopted",
                "2026-01-25",
                "",
                "**Rests on:** [[2026-01-05-plan-a]]",
            ),
        ),
        (
            &p("2026-01-25-decision-b"),
            &dec(
                "adopted",
                "2026-01-25",
                "",
                "**Rests on:** [[2026-01-05-plan-b]]",
            ),
        ),
        (
            &p("2026-01-25-decision-dropped"),
            &dec(
                "adopted",
                "2026-01-25",
                "",
                "**Rests on:** [[2026-01-05-plan-dropped]]",
            ),
        ),
        (
            &p("2026-01-25-decision-wontfix"),
            &dec(
                "adopted",
                "2026-01-25",
                "",
                "**Rests on:** [[2026-01-05-plan-wontfix]]",
            ),
        ),
    ]);

    // Designs closed because they were built (`adopted`, `done`) do NOT make downstream
    // plans or decisions SUSPECT.
    assert_eq!(
        assess(&docs, doc_of(&docs, "2026-01-25-decision-a"), &tree(&[])),
        State::Unanchored,
        "design closed as adopted must not make downstream decisions suspect"
    );
    assert_eq!(
        assess(&docs, doc_of(&docs, "2026-01-25-decision-b"), &tree(&[])),
        State::Unanchored,
        "design closed as done must not make downstream decisions suspect"
    );
    // Designs closed in invalidating statuses (`dropped`, `wontfix`) DO propagate SUSPECT.
    assert!(
        matches!(
            assess(
                &docs,
                doc_of(&docs, "2026-01-25-decision-dropped"),
                &tree(&[])
            ),
            State::Suspect(_)
        ),
        "design closed as dropped must propagate suspect"
    );
    assert!(
        matches!(
            assess(
                &docs,
                doc_of(&docs, "2026-01-25-decision-wontfix"),
                &tree(&[])
            ),
            State::Suspect(_)
        ),
        "design closed as wontfix must propagate suspect"
    );
}
