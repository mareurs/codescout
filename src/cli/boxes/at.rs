//! `codescout box at <path>`: what rests on a file, once per principal, for a harness hook that
//! runs after a native `Read`, `Edit` or `Write`.
//!
//! It runs the path-delivery chokepoint ([`crate::engines::path_delivery`]) in a fresh process:
//! the live box entries and specs anchored at the file, a spec's drift, and a write's missing
//! anchors. The stamps go to the principal's anchored ledger, which the MCP server shares, so what
//! one path showed the other does not show again. The root is the file's own repository (a linked
//! worktree reads its main checkout's boxes), never the current directory's. Each call leaves one
//! `native:<Tool>` usage row, and never creates `usage.db`: a file in no repository, or in one
//! with no `usage.db`, yields nothing and leaves no row. Design:
//! `docs/superpowers/specs/2026-12-08-native-tools-deliver-the-box-design.md` § D3, D5, D5a.

use std::path::Path;

use serde_json::json;

use super::read::without_json;
use super::{not_done, BoxArgs, Outcome};

/// The usage of `codescout box at`.
pub const AT_USAGE: &str = concat!(
    "codescout box [--json] at <path> --kind read|write --tool Read|Edit|Write --principal <p> [--agent <id>]\n",
    "  what rests on a file, once per principal: the box entries and specs anchored at it, a spec's\n",
    "  drift, and for a write a spec's missing anchors (for harness hooks, after a native call)\n",
    "  the root is the file's git root; a linked worktree reads its main checkout's boxes\n",
    "  --json prints {\"blocks\": [...]}; text prints the blocks apart by a blank line\n",
    "  leaves one native:<Tool> usage row when the repository has a usage.db, and never creates one\n",
    "  exit 0 also when nothing is due; 2 NOT DONE for a malformed call\n",
);

/// Whether the call is `codescout box at`.
pub(super) fn is_at(args: &BoxArgs) -> bool {
    args.key.as_deref() == Some("at")
}

/// One `codescout box at` call, as its words ask for it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct AtCall {
    /// The file, absolute or relative to the current directory.
    pub path: String,
    /// `--kind write`.
    pub write: bool,
    /// `--tool`: `Read`, `Edit` or `Write`.
    pub tool: &'static str,
    /// `--principal`: the session id, or `<session>/<agent>` for a subagent.
    pub principal: String,
    /// `--agent`: the agent id of a subagent.
    pub agent: Option<String>,
}

/// What the words after `at` ask for.
#[derive(Debug, PartialEq, Eq)]
enum Ask {
    Help,
    At(AtCall),
}

/// The words after `at`: the path, then `--kind`, `--tool`, `--principal` and `--agent`, each with
/// its value after it or after `=`. Anything else is an error text, one line.
fn parse_words(words: &[String]) -> Result<Ask, String> {
    if words.iter().any(|w| w == "--help" || w == "-h") {
        return Ok(Ask::Help);
    }
    let mut path = None;
    let (mut kind, mut tool, mut principal, mut agent) = (None, None, None, None);
    let mut it = words.iter();
    while let Some(word) = it.next() {
        let (flag, inline) = match word.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v.to_string())),
            _ => (word.as_str(), None),
        };
        let slot = match flag {
            "--kind" => &mut kind,
            "--tool" => &mut tool,
            "--principal" => &mut principal,
            "--agent" => &mut agent,
            _ if !word.starts_with('-') && path.is_none() => {
                path = Some(word.clone());
                continue;
            }
            _ => return Err(format!("unknown word {word:?} (codescout box at --help)")),
        };
        let value = match inline {
            Some(v) => v,
            None => it
                .next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))?,
        };
        *slot = Some(value);
    }
    let path = path.ok_or("no path: codescout box at <path> --kind read|write ...")?;
    let write = match kind.as_deref() {
        Some("read") => false,
        Some("write") => true,
        _ => return Err("--kind is read or write".to_string()),
    };
    let tool = match tool.as_deref() {
        Some("Read") => "Read",
        Some("Edit") => "Edit",
        Some("Write") => "Write",
        _ => return Err("--tool is Read, Edit or Write".to_string()),
    };
    let principal = principal
        .filter(|p| !p.is_empty())
        .ok_or("--principal <session or session/agent> is needed")?;
    Ok(Ask::At(AtCall {
        path,
        write,
        tool,
        principal,
        agent: agent.filter(|a| !a.is_empty()),
    }))
}

/// The blocks due for `call`, stamped in the anchored ledger of its principal under `hints_dir`,
/// and the one usage row of the call. Never fails: what cannot be resolved yields no blocks.
///
/// The root is the git root at or above the file. With no git root, or no `usage.db` for it,
/// nothing is delivered and no row is written. A path that is not a file there (a directory, a
/// missing file) delivers nothing and still leaves its row, with no deliveries. The boxes are read
/// from the git root, a linked worktree's from its main checkout (`worktree_main_root`, then
/// `boxes_root_of` for the root that holds the boxes), and the file
/// is matched by its path relative to its own checkout, the form anchors use. A spec's drift and
/// missing anchors are read from the file's own checkout, the copy the call touched.
pub(super) fn deliver(call: &AtCall, cwd: &Path, hints_dir: Option<&Path>) -> Vec<String> {
    use crate::engines::path_delivery::{deliver_path_for, path_facts_in};
    use crate::librarian::current_project::{
        is_linked_worktree, lookup_git_root, worktree_main_root,
    };
    use crate::tools::{anchored_rel_path, boxes_root_of};

    let started_at = crate::usage::db::now_timestamp();
    let timer = std::time::Instant::now();
    let abs = cwd.join(&call.path);
    let Some(git_root) = lookup_git_root(&abs) else {
        return Vec::new();
    };
    if !crate::usage::door::has_usage_db(&git_root) {
        return Vec::new();
    }
    let main_root = is_linked_worktree(&git_root)
        .then(|| worktree_main_root(&git_root))
        .flatten();
    let boxes_root = boxes_root_of(main_root.as_deref().unwrap_or(&git_root));
    let abs_text = abs.to_string_lossy().into_owned();
    let rel = anchored_rel_path(&abs_text, &git_root);
    let emission = rel.as_deref().filter(|_| abs.is_file()).map(|rel| {
        let facts = path_facts_in(&boxes_root, &git_root, rel, call.write, false);
        let mut fallback = crate::tools::guide_ledger::GuideLedger::anonymous(None);
        deliver_path_for(hints_dir, Some(&call.principal), &facts, &mut fallback)
    });
    let (blocks, deliveries) = match emission {
        Some(e) => (
            e.blocks
                .iter()
                .filter_map(|c| c.as_text().map(|t| t.text.clone()))
                .collect(),
            e.deliveries,
        ),
        None => (Vec::new(), Vec::new()),
    };
    // The agent half of a composed principal, as the MCP server splits it, when no `--agent` names
    // it.
    let agent = call
        .agent
        .as_deref()
        .or_else(|| call.principal.split_once('/').map(|(_, agent)| agent));
    let latency_ms = i64::try_from(timer.elapsed().as_millis()).unwrap_or(i64::MAX);
    if let Err(e) = crate::usage::door::record_native(
        &git_root,
        call.tool,
        rel.as_deref().unwrap_or(&abs_text),
        &started_at,
        latency_ms,
        &call.principal,
        agent,
        &deliveries,
    ) {
        tracing::warn!("the usage record of this native call was not written: {e:#}");
    }
    blocks
}

/// The outcome of `codescout box at …` run from `cwd`, with the ledgers under `hints_dir`.
pub(super) fn outcome(args: &BoxArgs, cwd: &Path, hints_dir: Option<&Path>) -> Outcome {
    let words: Vec<String> = args.verb.iter().chain(&args.args).cloned().collect();
    let (words, json) = without_json(&words, args.json);
    let ask = if args.help {
        Ok(Ask::Help)
    } else {
        parse_words(&words)
    };
    let call = match ask {
        Ok(Ask::At(call)) => call,
        Ok(Ask::Help) => {
            return Outcome {
                code: 0,
                stdout: AT_USAGE.to_string(),
            }
        }
        Err(reason) => return not_done(json, &reason),
    };
    let blocks = deliver(&call, cwd, hints_dir);
    let stdout = if json {
        format!("{}\n", json!({ "blocks": blocks }))
    } else if blocks.is_empty() {
        String::new()
    } else {
        format!("{}\n", blocks.join("\n\n"))
    };
    Outcome { code: 0, stdout }
}

/// Run `codescout box at …` from `cwd`, with the ledgers where the MCP server keeps them.
pub(super) fn at_run(args: &BoxArgs, cwd: &Path) -> Outcome {
    let hints_dir = crate::cli::call::guide_hints_dir();
    outcome(args, cwd, hints_dir.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::{Connection, OpenFlags};
    use std::path::PathBuf;

    const SPEC: &str = "docs/superpowers/specs/s.md";

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// A box `notes` in `root` whose one live entry `e1`, titled `title`, anchors `src/a.rs`.
    fn anchored_box(root: &Path, title: &str) {
        write(
            root,
            "docs/boxes/notes/notes/readme.md",
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [note]\n\
             statuses: {open: open, done: terminal}\ninitial_status: open\n---\n",
        );
        write(
            root,
            "docs/boxes/notes/notes/e1.md",
            &format!(
                "---\nentry_kind: note\ntitle: {title}\nstatus: open\nstatus_since: 2026-11-05\n\
                 created: 2026-11-05\nanchors:\n  - \"src/a.rs sha256:{}\"\n---\n",
                "c".repeat(64)
            ),
        );
    }

    /// A repository at `root` (a `.git` folder) with the file `src/a.rs`, the box entry `e1`
    /// titled `title` anchored at it, and a `usage.db` made as a server makes it.
    fn repo_at(root: &Path, title: &str) {
        std::fs::create_dir_all(root.join(".git")).unwrap();
        write(root, "src/a.rs", "fn f() { 1 }\n");
        anchored_box(root, title);
        seed_db(root);
    }

    fn seed_db(root: &Path) {
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        drop(crate::usage::db::open_db(root).unwrap());
    }

    /// A repository in a fresh temp directory, entry title `T`.
    fn repo() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        repo_at(tmp.path(), "T");
        tmp
    }

    /// `codescout box --json at <argv…>` parsed as the binary parses it, run from `cwd` with the
    /// ledgers in `hints`.
    fn at(cwd: &Path, hints: &Path, argv: &[&str]) -> Outcome {
        use clap::{Args, FromArgMatches};
        let mut full = vec!["box", "--json", "at"];
        full.extend_from_slice(argv);
        let matches = BoxArgs::augment_args(clap::Command::new("box"))
            .try_get_matches_from(&full)
            .unwrap_or_else(|e| panic!("{full:?}: {e}"));
        let args = BoxArgs::from_arg_matches(&matches).unwrap();
        outcome(&args, cwd, Some(hints))
    }

    /// A native `Read` of `path` by principal `p`.
    fn read_by(cwd: &Path, hints: &Path, path: &Path, p: &str) -> Outcome {
        let path = path.to_str().unwrap();
        at(
            cwd,
            hints,
            &[path, "--kind", "read", "--tool", "Read", "--principal", p],
        )
    }

    /// The blocks of a `--json` outcome that exited 0.
    fn blocks(out: &Outcome) -> Vec<String> {
        assert_eq!(out.code, 0, "{out:?}");
        let v: serde_json::Value = serde_json::from_str(&out.stdout).expect(&out.stdout);
        v["blocks"]
            .as_array()
            .unwrap_or_else(|| panic!("no blocks array: {}", out.stdout))
            .iter()
            .map(|b| b.as_str().unwrap().to_string())
            .collect()
    }

    /// `(tool_name, input_json, cc_session_id, agent_id, deliveries_json)` of every row of the
    /// `usage.db` under `root`.
    #[allow(clippy::type_complexity)]
    fn rows(
        root: &Path,
    ) -> Vec<(
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    )> {
        let conn = Connection::open_with_flags(
            root.join(".codescout").join("usage.db"),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT tool_name, input_json, cc_session_id, agent_id, deliveries_json \
                 FROM tool_calls ORDER BY id",
            )
            .unwrap();
        stmt.query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .unwrap()
        .map(|r| r.unwrap())
        .collect()
    }

    // mutation: stamp a ledger that is not the principal's anchored ledger (a fresh in-memory one),
    // so the second call delivers again.
    #[test]
    fn at_delivers_an_anchored_entry_once_per_principal() {
        let repo = repo();
        let hints = tempfile::tempdir().unwrap();
        let file = repo.path().join("src/a.rs");
        let first = blocks(&read_by(repo.path(), hints.path(), &file, "s1"));
        assert_eq!(first.len(), 1, "{first:?}");
        assert!(first[0].contains("- notes/notes e1: T"), "{first:?}");
        let second = read_by(repo.path(), hints.path(), &file, "s1");
        assert_eq!(second.stdout, "{\"blocks\":[]}\n");
        // Another principal has seen nothing yet.
        let other = blocks(&read_by(repo.path(), hints.path(), &file, "s1/agentA"));
        assert_eq!(other.len(), 1, "{other:?}");
    }

    // mutation: resolve the root from `cwd` instead of from the file.
    #[test]
    fn at_reads_the_boxes_of_the_files_own_repository() {
        let repo = repo();
        let elsewhere = tempfile::tempdir().unwrap();
        repo_at(elsewhere.path(), "O");
        let hints = tempfile::tempdir().unwrap();
        let file = repo.path().join("src/a.rs");
        let got = blocks(&read_by(elsewhere.path(), hints.path(), &file, "s1"));
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].contains("- notes/notes e1: T"), "{got:?}");
        assert!(!got[0].contains("e1: O"), "{got:?}");
        let here = rows(repo.path());
        assert_eq!(here.len(), 1, "{here:?}");
        assert_eq!(here[0].0, "native:Read");
        assert!(
            rows(elsewhere.path()).is_empty(),
            "the cwd's database gets no row"
        );
    }

    // mutation: read the worktree's own boxes, or write the row into the worktree's folder.
    #[test]
    fn at_maps_a_worktree_file_to_the_main_checkout() {
        let base = tempfile::tempdir().unwrap();
        let main = base.path().join("main");
        let wt = base.path().join("wt");
        repo_at(&main, "T");
        std::fs::create_dir_all(main.join(".git/worktrees/wt")).unwrap();
        // The worktree's own copy of the box says `W`: the main checkout's `T` must win.
        write(&wt, "src/a.rs", "fn f() { 1 }\n");
        anchored_box(&wt, "W");
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}\n", main.join(".git/worktrees/wt").display()),
        )
        .unwrap();
        let hints = tempfile::tempdir().unwrap();
        let got = blocks(&read_by(&wt, hints.path(), &wt.join("src/a.rs"), "s1"));
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].contains("- notes/notes e1: T"), "{got:?}");
        let in_main = rows(&main);
        assert_eq!(in_main.len(), 1, "{in_main:?}");
        assert_eq!(in_main[0].0, "native:Read");
        assert_eq!(
            in_main[0].1.as_deref(),
            Some("{\"path\":\"src/a.rs\"}"),
            "the path relative to the file's checkout"
        );
        assert!(
            !wt.join(".codescout").exists(),
            "nothing is written in the worktree"
        );
    }

    /// A temp directory with no `.git` in it or above it. The system temp directory may sit below
    /// a stray `.git`, so the first of its ancestors that is outside every repository holds it.
    fn outside_any_repository() -> tempfile::TempDir {
        use crate::librarian::current_project::lookup_git_root;
        let tmp = std::env::temp_dir();
        tmp.ancestors()
            .filter(|dir| lookup_git_root(dir).is_none())
            .find_map(|dir| tempfile::tempdir_in(dir).ok())
            .unwrap_or_else(|| {
                panic!("precondition: no writable directory outside a repository above {tmp:?}")
            })
    }

    // mutation: fall back to the cwd's repository, or write a row for a path in no repository; for
    // a directory or a missing file, skip the row.
    #[test]
    fn at_outside_any_repository_writes_nothing() {
        let outside = outside_any_repository();
        write(outside.path(), "src/a.rs", "fn f() { 1 }\n");
        let repo = repo();
        let hints = tempfile::tempdir().unwrap();
        // The cwd is a repository with a database: the file's lack of one still wins.
        let out = read_by(
            repo.path(),
            hints.path(),
            &outside.path().join("src/a.rs"),
            "s1",
        );
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, "{\"blocks\":[]}\n");
        assert!(rows(repo.path()).is_empty(), "no row in the cwd's database");
        assert!(
            !outside.path().join(".codescout").exists(),
            "nothing is created beside the file"
        );
        // A directory and a missing file inside a repository: no blocks, one row each, `[]`.
        for path in [repo.path().join("src"), repo.path().join("src/gone.rs")] {
            let out = read_by(repo.path(), hints.path(), &path, "s1");
            assert_eq!(out.stdout, "{\"blocks\":[]}\n", "{path:?}");
        }
        let rows = rows(repo.path());
        assert_eq!(rows.len(), 2, "{rows:?}");
        for row in &rows {
            assert_eq!(row.0, "native:Read");
            assert_eq!(row.4.as_deref(), Some("[]"), "{row:?}");
        }
        assert_eq!(rows[0].1.as_deref(), Some("{\"path\":\"src\"}"));
        assert_eq!(rows[1].1.as_deref(), Some("{\"path\":\"src/gone.rs\"}"));
    }

    // mutation: deliver before asking for the database, or open it with `open_db` (which creates it).
    #[test]
    fn at_in_a_repository_without_a_usage_db_delivers_nothing_and_creates_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        write(root, "src/a.rs", "fn f() { 1 }\n");
        anchored_box(root, "T");
        let hints = tempfile::tempdir().unwrap();
        let out = read_by(root, hints.path(), &root.join("src/a.rs"), "s1");
        assert_eq!(out.stdout, "{\"blocks\":[]}\n");
        assert!(!root.join(".codescout").exists(), "no usage.db is created");
        // Nothing was stamped: once a server has made the database, the entry arrives.
        seed_db(root);
        let got = blocks(&read_by(root, hints.path(), &root.join("src/a.rs"), "s1"));
        assert_eq!(got.len(), 1, "{got:?}");
    }

    /// A spec anchored at `src/a.rs#f` as it was written, then `f` rewritten.
    fn drifted_spec(root: &Path) {
        use crate::librarian::lifecycle::anchor::{hash_text, parse_target, target_text};
        let written = "fn f() { 1 }\n";
        let hash = hash_text(&target_text(written, &parse_target("src/a.rs#f").unwrap()).unwrap());
        write(
            root,
            SPEC,
            &format!("---\nstatus: draft\nanchors:\n- src/a.rs#f sha256:{hash}\n---\n# Spec\n"),
        );
        write(root, "src/a.rs", "fn f() { 2 }\n");
    }

    // mutation: leave the document lookups out of the verb's facts.
    #[test]
    fn at_on_a_spec_with_drift_delivers_the_drift_block() {
        let repo = repo();
        drifted_spec(repo.path());
        let hints = tempfile::tempdir().unwrap();
        let got = blocks(&read_by(
            repo.path(),
            hints.path(),
            &repo.path().join(SPEC),
            "s1",
        ));
        let text = got.join("\n");
        assert!(
            text.contains("1 of 1 anchors changed since written: src/a.rs#f changed"),
            "{got:?}"
        );
        let rows = rows(repo.path());
        assert!(
            rows[0].4.as_deref().unwrap().contains("\"stale-anchors\""),
            "{rows:?}"
        );
    }

    // mutation: read `--kind write` as a read, or pass the write as held.
    #[test]
    fn at_write_of_an_unanchored_spec_teaches_anchors() {
        let repo = repo();
        write(repo.path(), SPEC, "---\nstatus: draft\n---\n# S\n");
        let hints = tempfile::tempdir().unwrap();
        let spec = repo.path().join(SPEC);
        let spec = spec.to_str().unwrap();
        let read = at(
            repo.path(),
            hints.path(),
            &[
                spec,
                "--kind",
                "read",
                "--tool",
                "Read",
                "--principal",
                "s1",
            ],
        );
        assert_eq!(read.stdout, "{\"blocks\":[]}\n", "a read teaches nothing");
        let wrote = blocks(&at(
            repo.path(),
            hints.path(),
            &[
                spec,
                "--kind",
                "write",
                "--tool",
                "Write",
                "--principal",
                "s1",
            ],
        ));
        let text = wrote.join("\n");
        assert!(
            text.contains("this document has no anchors, once per agent."),
            "{wrote:?}"
        );
        assert!(
            text.contains(&format!(
                "codescout anchors {SPEC} --anchor path#symbol (or path:line)"
            )),
            "{wrote:?}"
        );
        assert_eq!(rows(repo.path())[1].0, "native:Write");
    }

    /// A main checkout `main` (a repository as [`repo_at`] makes it, entry title `T`) and its linked
    /// worktree `wt` under `base`, the worktree holding only `src/a.rs` (`fn f() { 1 }`).
    fn linked_worktree(base: &Path) -> (PathBuf, PathBuf) {
        let main = base.join("main");
        let wt = base.join("wt");
        repo_at(&main, "T");
        std::fs::create_dir_all(main.join(".git/worktrees/wt")).unwrap();
        write(&wt, "src/a.rs", "fn f() { 1 }\n");
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}\n", main.join(".git/worktrees/wt").display()),
        )
        .unwrap();
        (main, wt)
    }

    // mutation: compute `doc_unanchored` from the main checkout, which has no copy of the spec.
    #[test]
    fn a_write_of_a_spec_that_only_the_worktree_holds_teaches_anchors() {
        let base = tempfile::tempdir().unwrap();
        let (main, wt) = linked_worktree(base.path());
        write(&wt, SPEC, "---\nstatus: draft\n---\n# S\n");
        assert!(!main.join(SPEC).exists(), "precondition: main has no copy");
        let hints = tempfile::tempdir().unwrap();
        let spec = wt.join(SPEC);
        let wrote = blocks(&at(
            &wt,
            hints.path(),
            &[
                spec.to_str().unwrap(),
                "--kind",
                "write",
                "--tool",
                "Write",
                "--principal",
                "s1",
            ],
        ));
        let text = wrote.join("\n");
        assert!(
            text.contains("this document has no anchors, once per agent."),
            "{wrote:?}"
        );
        assert_eq!(rows(&main)[0].0, "native:Write", "the row is main's");
    }

    // mutation: compute `doc_drift` from the main checkout, whose copy and targets are clean.
    #[test]
    fn a_read_of_a_spec_drifted_in_the_worktree_delivers_the_drift_block() {
        let base = tempfile::tempdir().unwrap();
        let (main, wt) = linked_worktree(base.path());
        // The same spec in both checkouts; only the worktree's target changed.
        drifted_spec(&wt);
        write(
            &main,
            SPEC,
            &std::fs::read_to_string(wt.join(SPEC)).unwrap(),
        );
        let hints = tempfile::tempdir().unwrap();
        let got = blocks(&read_by(&wt, hints.path(), &wt.join(SPEC), "s1"));
        let text = got.join("\n");
        assert!(
            text.contains("1 of 1 anchors changed since written: src/a.rs#f changed"),
            "{got:?}"
        );
        // The control: main's copy is clean, so a read of it in main has no drift.
        let in_main = read_by(&main, hints.path(), &main.join(SPEC), "s2");
        assert_eq!(in_main.stdout, "{\"blocks\":[]}\n");
    }

    // mutation: give `at` a `call:box` row (a `usage_input`), or write two rows for one call.
    #[test]
    fn at_leaves_exactly_one_row() {
        let repo = repo();
        let hints = tempfile::tempdir().unwrap();
        let file = repo.path().join("src/a.rs");
        let file = file.to_str().unwrap();
        let out = at(
            repo.path(),
            hints.path(),
            &[
                file,
                "--kind",
                "read",
                "--tool",
                "Read",
                "--principal",
                "s1/agentA",
                "--agent",
                "agentA",
            ],
        );
        assert_eq!(blocks(&out).len(), 1, "{out:?}");
        let rows = rows(repo.path());
        assert_eq!(rows.len(), 1, "{rows:?}");
        let (tool, input, session, agent, deliveries) = &rows[0];
        assert_eq!(tool, "native:Read");
        assert_eq!(input.as_deref(), Some("{\"path\":\"src/a.rs\"}"));
        assert_eq!(session.as_deref(), Some("s1/agentA"));
        assert_eq!(agent.as_deref(), Some("agentA"));
        assert!(
            deliveries
                .as_deref()
                .unwrap()
                .contains("\"anchored-entries\""),
            "{deliveries:?}"
        );
        // The generic row of a `codescout box` run is never written for `at`.
        let args = BoxArgs {
            key: Some("at".into()),
            verb: Some(file.into()),
            args: vec!["--kind".into(), "read".into()],
            project: None,
            json: true,
            help: false,
            root_form: false,
        };
        assert_eq!(super::super::usage_input(&args), None);
    }

    #[test]
    fn a_subagents_principal_without_agent_still_names_its_agent() {
        let repo = repo();
        let hints = tempfile::tempdir().unwrap();
        read_by(
            repo.path(),
            hints.path(),
            &repo.path().join("src/a.rs"),
            "s1/agentA",
        );
        let rows = rows(repo.path());
        assert_eq!(rows[0].2.as_deref(), Some("s1/agentA"));
        assert_eq!(
            rows[0].3.as_deref(),
            Some("agentA"),
            "the agent half of the principal, as the MCP server records it"
        );
    }

    #[test]
    fn a_relative_path_is_taken_from_the_current_directory() {
        let repo = repo();
        let hints = tempfile::tempdir().unwrap();
        let got = blocks(&read_by(
            repo.path(),
            hints.path(),
            Path::new("src/a.rs"),
            "s1",
        ));
        assert_eq!(got.len(), 1, "{got:?}");
        // Without `--json`, the text of the blocks, and nothing once they were shown.
        let args = |p: &str| BoxArgs {
            key: Some("at".into()),
            verb: Some("src/a.rs".into()),
            args: ["--kind", "read", "--tool", "Read", "--principal", p]
                .map(String::from)
                .to_vec(),
            project: None,
            json: false,
            help: false,
            root_form: false,
        };
        let text = outcome(&args("s2"), repo.path(), Some(hints.path()));
        assert_eq!(
            (text.code, text.stdout.clone()),
            (0, format!("{}\n", got[0]))
        );
        let again = outcome(&args("s2"), repo.path(), Some(hints.path()));
        assert_eq!((again.code, again.stdout.as_str()), (0, ""));
    }

    /// `--help` and `-h` each ask for the usage of `at`, wherever they stand among its words.
    // mutation: drop `-h` from `parse_words`.
    #[test]
    fn both_help_words_ask_for_the_usage_of_at() {
        let words = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        for word in ["--help", "-h"] {
            assert_eq!(parse_words(&words(&[word])), Ok(Ask::Help), "{word}");
            assert_eq!(
                parse_words(&words(&["src/a.rs", "--kind", "Read", word])),
                Ok(Ask::Help),
                "{word}"
            );
        }
    }

    #[test]
    fn a_malformed_call_is_not_done_and_writes_nothing() {
        let repo = repo();
        let hints = tempfile::tempdir().unwrap();
        let file = repo.path().join("src/a.rs");
        let file = file.to_str().unwrap();
        for argv in [
            &[file, "--kind", "read", "--tool", "Read"][..],
            &[
                file,
                "--kind",
                "look",
                "--tool",
                "Read",
                "--principal",
                "s1",
            ][..],
            &[
                file,
                "--kind",
                "read",
                "--tool",
                "Bash",
                "--principal",
                "s1",
            ][..],
            &["--kind", "read", "--tool", "Read", "--principal", "s1"][..],
            &[
                file,
                "--kind",
                "read",
                "--tool",
                "Read",
                "--principal",
                "s1",
                "--x",
            ][..],
        ] {
            let out = at(repo.path(), hints.path(), argv);
            assert_eq!(out.code, 2, "{argv:?}: {out:?}");
            assert!(out.stdout.contains("\"not_done\""), "{argv:?}: {out:?}");
        }
        assert!(rows(repo.path()).is_empty());
        let help = at(repo.path(), hints.path(), &["--help"]);
        assert_eq!((help.code, help.stdout.as_str()), (0, AT_USAGE));
        assert_eq!(
            super::super::core::help_text(repo.path(), None, Some("at")).unwrap(),
            AT_USAGE,
            "codescout box help at"
        );
        assert!(
            super::super::root::is_reserved_key("at"),
            "no box is named at"
        );
    }

    /// The argv the companion hook runs, flags in its order, `=` spellings and a late `--json`.
    #[test]
    fn the_hooks_argv_parses_as_the_binary_parses_it() {
        let words = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let want = Ask::At(AtCall {
            path: "/r/src/a.rs".into(),
            write: true,
            tool: "Edit",
            principal: "s1/a1".into(),
            agent: Some("a1".into()),
        });
        assert_eq!(
            parse_words(&words(&[
                "/r/src/a.rs",
                "--kind",
                "write",
                "--tool",
                "Edit",
                "--principal",
                "s1/a1",
                "--agent",
                "a1",
            ])),
            Ok(want)
        );
        let flags = parse_words(&words(&[
            "--kind=read",
            "--tool=Read",
            "--principal=s1",
            "/r/a.rs",
        ]));
        assert!(
            matches!(&flags, Ok(Ask::At(c)) if c.path == "/r/a.rs" && !c.write && c.agent.is_none()),
            "{flags:?}"
        );
        // Through clap: the verb slot holds the path, the rest follow it.
        let repo = repo();
        let hints = tempfile::tempdir().unwrap();
        let file = repo.path().join("src/a.rs");
        let out = at(
            repo.path(),
            hints.path(),
            &[
                file.to_str().unwrap(),
                "--kind",
                "write",
                "--tool",
                "Edit",
                "--principal",
                "s1/a1",
                "--agent",
                "a1",
                "--json",
            ],
        );
        assert_eq!(blocks(&out).len(), 1, "{out:?}");
    }
}
