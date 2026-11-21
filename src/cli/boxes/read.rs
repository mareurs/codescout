//! The read verbs of a box: `list` here; `show` and `find` join it. They read the folder of the
//! collection through `load_collection` and the entry files in it, so they need no catalog, no
//! server and no Python.

use std::path::Path;

use anyhow::Result;
use serde_json::json;

use super::core::CORE;
use super::not_done;
use crate::cli::hot_view::Outcome;
use crate::librarian::lifecycle::collection::{load_collection, LoadedCollection};
use crate::librarian::lifecycle::schema::StatusClass;
use crate::librarian::lifecycle::tree::EntryNode;
use crate::memory::intent::boxes::normalise;

/// The longest title a `list` line shows, in characters, the `…` that marks a cut included.
const TITLE_CLIP: usize = 100;
/// The most entries a refusal to choose lists.
const TIE_LIST: usize = 8;

/// One entry of a box and whether it is live.
pub struct Row<'a> {
    pub node: &'a EntryNode,
    /// Not archived, and its status class is not `terminal`.
    pub live: bool,
}

/// The entries of the collection folder, live and archived, newest `created` first and the key as
/// the tie-break. An entry file that does not parse is not here: `CollectionNode::unparsed`
/// names it.
pub fn rows(loaded: &LoadedCollection) -> Vec<Row<'_>> {
    let node = loaded.node();
    let mut rows: Vec<Row<'_>> = node
        .entries
        .iter()
        .map(|entry| Row {
            node: entry,
            live: !entry.archived
                && node.schema.statuses.get(&entry.meta.status) != Some(&StatusClass::Terminal),
        })
        .collect();
    rows.sort_by(|a, b| {
        b.node
            .meta
            .created
            .cmp(&a.node.meta.created)
            .then_with(|| a.node.key.cmp(&b.node.key))
    });
    rows
}

/// The usage line of the core verb `verb`, from the table that the card and `help` are built on.
fn usage(verb: &str) -> &'static str {
    CORE.iter().find(|v| v.name == verb).map_or("", |v| v.usage)
}

/// `text` on one line (every control character, newline and tab included, becomes a space) and cut
/// to [`TITLE_CLIP`] characters with `…`.
fn clipped(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if flat.chars().count() <= TITLE_CLIP {
        return flat;
    }
    let mut cut: String = flat.chars().take(TITLE_CLIP - 1).collect();
    cut.push('…');
    cut
}

/// The entry that `wanted` names. The first of four rules with a match decides: the key equal to
/// it; the key holding it; the normalised title equal to it normalised; the normalised title
/// holding it normalised. Under the deciding rule one live match wins over archived and terminal
/// ones, and two matches of the same liveness are a refusal that lists up to [`TIE_LIST`] of them.
/// Every refusal is one line.
pub fn resolve<'a>(rows: &'a [Row<'a>], wanted: &str) -> Result<&'a Row<'a>, String> {
    // A key is lowercase letters, digits and dashes, so a fragment of one is read in lowercase.
    let fragment = wanted.trim().to_lowercase();
    let title = normalise(wanted);
    if fragment.is_empty() {
        return Err(format!(
            "name an entry: a key, or a fragment of a key or a title; the box has {} entries, \
             list them with `codescout box <key> list --all`",
            rows.len()
        ));
    }
    let fits = |rule: usize, row: &Row<'_>| -> bool {
        let key = row.node.key.as_str();
        match rule {
            0 => key == fragment,
            1 => key.contains(&fragment),
            // A text with no letter or digit normalises to nothing, which every title holds.
            2 => !title.is_empty() && normalise(&row.node.meta.title) == title,
            _ => !title.is_empty() && normalise(&row.node.meta.title).contains(&title),
        }
    };
    for rule in 0..4 {
        let hits: Vec<&'a Row<'a>> = rows.iter().filter(|row| fits(rule, row)).collect();
        if hits.is_empty() {
            continue;
        }
        let live: Vec<&'a Row<'a>> = hits.iter().copied().filter(|row| row.live).collect();
        let pool = if live.is_empty() { hits } else { live };
        return match pool.as_slice() {
            [one] => Ok(one),
            many => Err(tie(wanted, many)),
        };
    }
    Err(format!(
        "no entry matches {wanted:?} among the {} searched (live, terminal and archived); \
         list them with `codescout box <key> list --all`",
        rows.len()
    ))
}

/// The refusal for `wanted` fitting `many` entries equally well.
fn tie(wanted: &str, many: &[&Row<'_>]) -> String {
    let shown: Vec<String> = many
        .iter()
        .take(TIE_LIST)
        .map(|row| format!("{}  {}", row.node.key, clipped(&row.node.meta.title)))
        .collect();
    let more = match many.len().saturating_sub(TIE_LIST) {
        0 => String::new(),
        n => format!("; and {n} more"),
    };
    format!(
        "{wanted:?} fits {} entries equally well: {}{more}; name one by its whole key",
        many.len(),
        shown.join("; ")
    )
}

/// What `list` was asked for.
struct ListArgs {
    status: Option<String>,
    all: bool,
}

/// The arguments after `list`, or the reason one is refused.
fn list_args(args: &[String]) -> Result<ListArgs, String> {
    let mut out = ListArgs {
        status: None,
        all: false,
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--all" => out.all = true,
            "--status" => match rest.next() {
                Some(word) => out.status = Some(word.clone()),
                None => {
                    return Err(format!(
                        "`--status` needs a status word; usage: {}",
                        usage("list")
                    ))
                }
            },
            other => match other.strip_prefix("--status=") {
                Some(word) => out.status = Some(word.to_string()),
                None => {
                    return Err(format!(
                        "`list` takes no argument {other:?}; usage: {}",
                        usage("list")
                    ))
                }
            },
        }
    }
    Ok(out)
}

/// `list`: the live entries of the box `key`, one line each, newest first, then a footer that
/// counts what is not shown and names the flag that shows it. `--status S` keeps one status (a
/// terminal one is shown when asked for by name; archived entries still need `--all`). An entry
/// file that does not parse is counted in the footer, which names `check`.
pub fn list(root: &Path, key: &str, args: &[String], json: bool) -> Result<Outcome> {
    let opts = match list_args(args) {
        Ok(opts) => opts,
        Err(why) => return Ok(not_done(json, &why)),
    };
    let loaded = load_collection(root, key)?;
    let node = loaded.node();
    if let Some(word) = &opts.status {
        if !node.schema.statuses.contains_key(word) {
            let declared: Vec<&str> = node.schema.statuses.keys().map(String::as_str).collect();
            return Ok(not_done(
                json,
                &format!(
                    "{word:?} is not a status of `{key}`; its statuses are {}",
                    declared.join(", ")
                ),
            ));
        }
    }
    let all = rows(&loaded);
    // What the box shows unless asked for more: live entries; by status, every entry not archived.
    let searched = |row: &Row<'_>| {
        opts.all
            || if opts.status.is_some() {
                !row.node.archived
            } else {
                row.live
            }
    };
    // The status asked for, when there is one: the rows of other statuses are not what `--all`
    // would add, so they are counted in neither hidden number.
    let of_status = |row: &Row<'_>| {
        opts.status
            .as_deref()
            .is_none_or(|word| row.node.meta.status == word)
    };
    let shown: Vec<&Row<'_>> = all
        .iter()
        .filter(|row| searched(row))
        .filter(|row| of_status(row))
        .collect();
    let live = all.iter().filter(|row| row.live).count();
    // A row that is not live and not archived is terminal.
    let hidden_terminal = all
        .iter()
        .filter(|row| of_status(row) && !searched(row) && !row.node.archived)
        .count();
    let hidden_archived = all
        .iter()
        .filter(|row| of_status(row) && !searched(row) && row.node.archived)
        .count();

    let stdout = if json {
        let entries: Vec<_> = shown
            .iter()
            .map(|row| {
                json!({
                    "key": row.node.key.as_str(),
                    "status": row.node.meta.status,
                    "title": row.node.meta.title,
                    "kind": row.node.meta.entry_kind,
                    "path": row.node.rel_path,
                    "archived": row.node.archived,
                })
            })
            .collect();
        let value = json!({
            "shown": true,
            "key": key,
            "entries": entries,
            "hidden": {"terminal": hidden_terminal, "archived": hidden_archived},
            "unparsed": node.unparsed,
        });
        format!("{value}\n")
    } else {
        let mut text = String::new();
        for row in &shown {
            text.push_str(&format!(
                "{}  {}  {}\n",
                row.node.key,
                row.node.meta.status,
                clipped(&row.node.meta.title)
            ));
        }
        if let (true, Some(word)) = (shown.is_empty(), &opts.status) {
            let searched_count = all.iter().filter(|row| searched(row)).count();
            text.push_str(&format!(
                "no entry has the status {word} among the {searched_count} entries searched"
            ));
            if hidden_archived > 0 {
                text.push_str(&format!(
                    "; --all searches the {hidden_archived} archived ones too"
                ));
            }
            text.push('\n');
        }
        let tail = if opts.all {
            "all shown".to_string()
        } else {
            format!(
                "{hidden_terminal} terminal and {hidden_archived} archived are not shown (--all)"
            )
        };
        text.push_str(&format!("{live} live of {} entries; {tail}\n", all.len()));
        if !node.unparsed.is_empty() {
            text.push_str(&format!(
                "{} files do not parse: codescout box {key} check\n",
                node.unparsed.len()
            ));
        }
        text
    };
    Ok(Outcome { code: 0, stdout })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{call, parse, Repo};
    use super::*;
    use crate::librarian::lifecycle::collection::load_collection;

    /// A ledger `k` with four entries: two live (`new`, `old`), one terminal (`done`) and one
    /// archived (`gone`).
    fn box_of_four() -> Repo {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with(
            "k",
            "2026-11-01-old",
            "Old one",
            "open",
            "2026-11-01",
            false,
        );
        r.entry_with(
            "k",
            "2026-11-05-new",
            "New one",
            "open",
            "2026-11-05",
            false,
        );
        r.entry_with(
            "k",
            "2026-11-03-done",
            "Done one",
            "fixed",
            "2026-11-03",
            false,
        );
        r.entry_with(
            "k",
            "2026-10-01-gone",
            "Gone one",
            "open",
            "2026-10-01",
            true,
        );
        r
    }

    fn list_of(r: &Repo, rest: &[&str]) -> Outcome {
        call(r, Some("k"), Some("list"), rest, false, false)
    }

    /// The key `resolve` takes for `wanted` in the box `k`, or its refusal.
    fn resolved(r: &Repo, wanted: &str) -> Result<String, String> {
        let loaded = load_collection(r.path(), "k").unwrap();
        let rows = rows(&loaded);
        resolve(&rows, wanted).map(|row| row.node.key.as_str().to_string())
    }

    #[test]
    fn list_shows_live_entries_newest_first_and_counts_the_rest() {
        let r = box_of_four();
        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "2026-11-05-new  open  New one\n\
             2026-11-01-old  open  Old one\n\
             2 live of 4 entries; 1 terminal and 1 archived are not shown (--all)\n"
        );
    }

    #[test]
    fn rows_run_newest_created_first_and_key_breaks_a_tie() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "b-same", "B", "open", "2026-11-05", false);
        r.entry_with("k", "a-same", "A", "open", "2026-11-05", false);
        r.entry_with("k", "z-newer", "Z", "open", "2026-11-06", false);
        let loaded = load_collection(r.path(), "k").unwrap();
        let keys: Vec<&str> = rows(&loaded)
            .iter()
            .map(|row| row.node.key.as_str())
            .collect();
        assert_eq!(keys, ["z-newer", "a-same", "b-same"]);
    }

    #[test]
    fn list_all_shows_terminal_and_archived() {
        let r = box_of_four();
        let out = list_of(&r, &["--all"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "2026-11-05-new  open  New one\n\
             2026-11-03-done  fixed  Done one\n\
             2026-11-01-old  open  Old one\n\
             2026-10-01-gone  open  Gone one\n\
             2 live of 4 entries; all shown\n"
        );
    }

    #[test]
    fn list_status_filters_and_an_undeclared_status_lists_the_declared_ones() {
        let r = box_of_four();
        // A status asked for by name is shown, even a terminal one; an archived entry needs --all.
        let out = list_of(&r, &["--status", "fixed"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "2026-11-03-done  fixed  Done one\n\
             2 live of 4 entries; 0 terminal and 0 archived are not shown (--all)\n"
        );
        let out = list_of(&r, &["--status", "open"]);
        assert!(out
            .stdout
            .starts_with("2026-11-05-new  open  New one\n2026-11-01-old"));
        assert!(!out.stdout.contains("gone"), "{out:?}");
        let out = list_of(&r, &["--status", "open", "--all"]);
        assert!(out.stdout.contains("2026-10-01-gone"), "{out:?}");
        assert!(!out.stdout.contains("done"), "{out:?}");

        let out = list_of(&r, &["--status", "bogus"]);
        assert_eq!(out.code, 2, "{out:?}");
        assert_eq!(
            out.stdout,
            "NOT DONE — \"bogus\" is not a status of `k`; its statuses are fixed, open\n"
        );
        let out = list_of(&r, &["--status"]);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        let out = list_of(&r, &["--nonsense"]);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("--nonsense"), "{out:?}");
    }

    #[test]
    fn a_status_with_no_entry_names_what_was_searched() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "2026-11-01-a", "A", "open", "2026-11-01", false);
        let out = list_of(&r, &["--status", "fixed"]);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout
                .starts_with("no entry has the status fixed among the 1 entries searched"),
            "{out:?}"
        );
    }
    /// Under `--status S` the footer and `hidden` count only what `--all` would add: the archived
    /// entries of status `S`.
    #[test]
    fn a_status_footer_counts_only_the_archived_entries_of_that_status() {
        let r = box_of_four();
        r.entry_with(
            "k",
            "2026-09-01-old-fixed",
            "Old fixed",
            "fixed",
            "2026-09-01",
            true,
        );

        let out = list_of(&r, &["--status", "fixed"]);
        assert_eq!(
            out.stdout,
            "2026-11-03-done  fixed  Done one\n\
             2 live of 5 entries; 0 terminal and 1 archived are not shown (--all)\n"
        );
        let out = call(
            &r,
            Some("k"),
            Some("list"),
            &["--status", "fixed"],
            false,
            true,
        );
        assert_eq!(
            parse(&out)["hidden"],
            serde_json::json!({"terminal": 0, "archived": 1})
        );
        // The count is what `--all` adds: one more row.
        let out = list_of(&r, &["--status", "fixed", "--all"]);
        assert_eq!(
            out.stdout
                .lines()
                .filter(|l| l.contains("  fixed  "))
                .count(),
            2
        );

        // `gone` is the one archived entry with status `open`.
        let out = list_of(&r, &["--status", "open"]);
        assert!(
            out.stdout.ends_with(
                "2 live of 5 entries; 0 terminal and 1 archived are not shown (--all)\n"
            ),
            "{out:?}"
        );
    }

    #[test]
    fn resolve_tries_the_normalised_title_equal_before_the_title_holding_it() {
        let r = Repo::new();
        r.ledger("k");
        // No key holds `cache`; one title is `cache`, another only holds it.
        r.entry_with(
            "k",
            "2026-11-01-aaa",
            "Cache policy",
            "open",
            "2026-11-01",
            false,
        );
        r.entry_with("k", "2026-11-02-bbb", "Cache", "open", "2026-11-02", false);
        assert_eq!(resolved(&r, "cache").unwrap(), "2026-11-02-bbb");
    }

    #[test]
    fn an_unparsed_file_is_counted_in_the_footer_and_names_check() {
        let r = box_of_four();
        // No `title` and no `created`: the file is no entry.
        r.write(
            "docs/trackers/ledgers/k/2026-11-06-bad.md",
            "---\nentry_kind: f\nstatus: open\n---\n",
        );
        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        let last = out.stdout.lines().last().unwrap();
        assert_eq!(
            last, "1 files do not parse: codescout box k check",
            "{out:?}"
        );
        assert!(!out.stdout.contains("2026-11-06-bad"), "{out:?}");
        assert!(
            out.stdout.contains("2 live of 4 entries;"),
            "an unparsed file is not an entry: {out:?}"
        );

        let out = call(&r, Some("k"), Some("list"), &[], false, true);
        let v = parse(&out);
        assert_eq!(
            v["unparsed"],
            serde_json::json!(["docs/trackers/ledgers/k/2026-11-06-bad.md"])
        );
    }

    #[test]
    fn a_title_with_a_newline_a_pipe_and_300_characters_is_one_clipped_line_and_whole_in_json() {
        let r = Repo::new();
        r.ledger("k");
        let title = format!("first line\nsecond | line\tthird {}", "x".repeat(300));
        r.entry_with("k", "2026-11-05-t", &title, "open", "2026-11-05", false);

        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout.lines().count(),
            2,
            "one row and the footer: {out:?}"
        );
        let row = out.stdout.lines().next().unwrap();
        let shown = row.strip_prefix("2026-11-05-t  open  ").unwrap();
        assert_eq!(shown.chars().count(), 100, "{shown:?}");
        assert!(shown.ends_with('…'), "{shown:?}");
        assert!(
            shown.starts_with("first line second | line third xxx"),
            "newline and tab become spaces: {shown:?}"
        );

        let out = call(&r, Some("k"), Some("list"), &[], false, true);
        let v = parse(&out);
        assert_eq!(v["entries"][0]["title"], title.as_str());
    }

    #[test]
    fn list_json_is_one_object_with_the_shape() {
        let r = box_of_four();
        let out = call(&r, Some("k"), Some("list"), &[], false, true);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.ends_with("}\n") && out.stdout.matches('\n').count() == 1);
        let v = parse(&out);
        assert_eq!(v["shown"], true);
        assert_eq!(v["key"], "k");
        assert_eq!(v["entries"].as_array().unwrap().len(), 2);
        assert_eq!(
            v["entries"][0],
            serde_json::json!({
                "key": "2026-11-05-new",
                "status": "open",
                "title": "New one",
                "kind": "f",
                "path": "docs/trackers/ledgers/k/2026-11-05-new.md",
                "archived": false,
            })
        );
        assert_eq!(
            v["hidden"],
            serde_json::json!({"terminal": 1, "archived": 1})
        );
        assert_eq!(v["unparsed"], serde_json::json!([]));

        let out = call(&r, Some("k"), Some("list"), &["--all"], false, true);
        let v = parse(&out);
        assert_eq!(v["entries"].as_array().unwrap().len(), 4);
        assert_eq!(v["entries"][3]["archived"], true);
        assert_eq!(
            v["hidden"],
            serde_json::json!({"terminal": 0, "archived": 0})
        );

        let out = call(
            &r,
            Some("k"),
            Some("list"),
            &["--status", "bogus"],
            false,
            true,
        );
        assert_eq!(out.code, 2);
        let v = parse(&out);
        assert_eq!(v["done"], false);
        assert!(v["not_done"].as_str().unwrap().contains("bogus"));
    }

    #[test]
    fn an_empty_box_lists_nothing_and_says_so() {
        let r = Repo::new();
        r.ledger("k");
        let out = list_of(&r, &[]);
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            out.stdout,
            "0 live of 0 entries; 0 terminal and 0 archived are not shown (--all)\n"
        );
    }

    #[test]
    fn list_of_an_unknown_box_is_not_shown() {
        let r = Repo::new();
        let out = call(&r, Some("nope"), Some("list"), &[], false, false);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT SHOWN — "), "{out:?}");
    }

    #[test]
    fn resolve_takes_the_live_entry_over_an_archived_one() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with(
            "k",
            "2026-11-05-cache-policy",
            "Cache policy",
            "open",
            "2026-11-05",
            false,
        );
        r.entry_with(
            "k",
            "2026-10-01-cache-old",
            "Old cache",
            "open",
            "2026-10-01",
            true,
        );
        r.entry_with(
            "k",
            "2026-10-02-cache-done",
            "Done cache",
            "fixed",
            "2026-10-02",
            false,
        );
        // The fragment fits three keys; one is live, two are not.
        assert_eq!(resolved(&r, "cache").unwrap(), "2026-11-05-cache-policy");
        // Only an archived entry fits: it is taken.
        assert_eq!(resolved(&r, "cache-old").unwrap(), "2026-10-01-cache-old");
    }

    #[test]
    fn resolve_refuses_two_live_matches_and_lists_both() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with(
            "k",
            "2026-11-05-cache-a",
            "Cache a",
            "open",
            "2026-11-05",
            false,
        );
        r.entry_with(
            "k",
            "2026-11-04-cache-b",
            "Cache b",
            "open",
            "2026-11-04",
            false,
        );
        r.entry_with(
            "k",
            "2026-10-01-cache-old",
            "Old cache",
            "open",
            "2026-10-01",
            true,
        );
        let err = resolved(&r, "cache").unwrap_err();
        assert!(!err.contains('\n'), "one line: {err:?}");
        assert!(err.contains("2026-11-05-cache-a  Cache a"), "{err}");
        assert!(err.contains("2026-11-04-cache-b  Cache b"), "{err}");
        assert!(
            !err.contains("cache-old"),
            "the archived one is not a tie: {err}"
        );
        // Two archived matches and no live one tie as well.
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "2026-10-01-x-a", "Xa", "open", "2026-10-01", true);
        r.entry_with("k", "2026-10-02-x-b", "Xb", "open", "2026-10-02", true);
        assert!(resolved(&r, "x-").is_err());
    }

    #[test]
    fn a_tie_lists_at_most_eight() {
        let r = Repo::new();
        r.ledger("k");
        for i in 1..=10 {
            let day = format!("2026-11-{i:02}");
            r.entry_with("k", &format!("{day}-tie-{i}"), "T", "open", &day, false);
        }
        let err = resolved(&r, "tie").unwrap_err();
        assert_eq!(err.matches("  T").count(), 8, "{err}");
        assert!(err.contains("10 entries"), "{err}");
    }

    #[test]
    fn resolve_tries_the_key_before_the_title() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with("k", "2026-11-01-alpha", "beta", "open", "2026-11-01", false);
        r.entry_with("k", "2026-11-02-beta", "Alpha", "open", "2026-11-02", false);
        // `beta` fits the key of one entry and the title of the other: the key decides.
        assert_eq!(resolved(&r, "beta").unwrap(), "2026-11-02-beta");
        // An equal key beats a key that merely holds the fragment.
        r.entry_with("k", "a", "One", "open", "2026-11-03", false);
        r.entry_with("k", "ab", "Two", "open", "2026-11-04", false);
        assert_eq!(resolved(&r, "a").unwrap(), "a");
    }

    #[test]
    fn resolve_matches_a_title_by_its_normalised_form() {
        let r = Repo::new();
        r.ledger("k");
        r.entry_with(
            "k",
            "2026-11-01-aaa",
            "Cache policy!",
            "open",
            "2026-11-01",
            false,
        );
        r.entry_with(
            "k",
            "2026-11-02-bbb",
            "Other thing",
            "open",
            "2026-11-02",
            false,
        );
        assert_eq!(resolved(&r, "  cache   POLICY").unwrap(), "2026-11-01-aaa");
        assert_eq!(resolved(&r, "policy").unwrap(), "2026-11-01-aaa");
    }

    #[test]
    fn resolve_refuses_an_empty_or_punctuation_only_fragment() {
        let r = box_of_four();
        for wanted in ["", "   ", "!!!"] {
            let err = resolved(&r, wanted).unwrap_err();
            assert!(!err.contains('\n'), "{wanted:?}: {err:?}");
            assert!(
                err.contains("codescout box <key> list"),
                "{wanted:?}: {err}"
            );
        }
    }

    #[test]
    fn resolve_with_no_match_says_how_many_entries_were_searched() {
        let r = box_of_four();
        let err = resolved(&r, "zzz").unwrap_err();
        assert!(err.contains("among the 4 searched"), "{err}");
        assert!(err.contains("codescout box <key> list"), "{err}");
    }
}
