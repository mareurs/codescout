//! The move map: `docs/boxes/moves.toml`, where `codescout box mv --apply` appends one record per
//! move, in move order, and the limit that keeps those moves on the target branch.
//!
//! ```toml
//! [[move]]
//! id = "ba8573e38eae"        # the first 12 hex chars of SHA-256("{index}\n{from}\n{to}\n{date}"),
//!                            # index: the record's 0-based place in the file
//! from = "runtime/recon"     # full addresses, as `Address` displays them (groups included)
//! to = "codescout/recon"
//! date = "2026-12-18"
//! ```
//!
//! The file is not a collection: `check`, the box lists and the readme folders skip it (see
//! [`MOVES_FILE`] in `layout`).

use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use chrono::NaiveDate;
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};

use super::commit::Git;
use super::target::resolve_target;
use crate::cli::hot_view::one_line;

pub(crate) use crate::librarian::lifecycle::layout::MOVES_FILE;

/// The folders a box commit touches: the boxes and the configuration of `codescout` itself.
const INSIDE: [&str; 2] = ["docs/boxes/", ".codescout/"];

/// What git said on stderr, on one line.
fn said(stderr: &[u8]) -> String {
    one_line(&anyhow!("{}", String::from_utf8_lossy(stderr)))
}

/// One move of a collection: where it was, where it went and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct MoveRecord {
    pub id: String,
    /// The address the collection had, `<box>/<collection>`, groups included.
    pub from: String,
    /// The address it has now.
    pub to: String,
    /// Read from a quoted string or a TOML date (`date = 2026-12-01`); written as a quoted string.
    #[serde(deserialize_with = "date_of_toml")]
    pub date: NaiveDate,
}

/// A date as the map holds it: `"2026-12-01"`, or the TOML date `2026-12-01` (a time of day or an
/// offset is no date here).
fn date_of_toml<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<NaiveDate, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Text(String),
        Native(toml::value::Datetime),
    }
    let text = match Raw::deserialize(d)? {
        Raw::Text(text) => text,
        Raw::Native(dt) if dt.time.is_none() && dt.offset.is_none() => dt.to_string(),
        Raw::Native(dt) => {
            return Err(serde::de::Error::custom(format!(
                "{dt} is not a date: write year-month-day"
            )))
        }
    };
    text.parse::<NaiveDate>()
        .map_err(|e| serde::de::Error::custom(format!("{text:?} is not a date: {e}")))
}

/// The file as TOML sees it: the array of tables `[[move]]`.
#[derive(Deserialize)]
struct MapFile {
    #[serde(default, rename = "move")]
    moves: Vec<MoveRecord>,
}

/// [`MapFile`] to write, borrowing its records.
#[derive(Serialize)]
struct MapOut<'a> {
    #[serde(rename = "move")]
    moves: &'a [MoveRecord],
}

/// The text of `recs` as `[[move]]` tables; empty for no record.
fn render(recs: &[MoveRecord]) -> Result<String> {
    if recs.is_empty() {
        return Ok(String::new());
    }
    toml::to_string(&MapOut { moves: recs }).with_context(|| format!("cannot write {MOVES_FILE}"))
}

/// The records of the map text `text`, in file order. No text is no record; any other failure to
/// parse is an error that names [`MOVES_FILE`] (a map that does not parse is never an empty one).
pub(crate) fn parse_moves(text: &str) -> Result<Vec<MoveRecord>> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    toml::from_str::<MapFile>(text)
        .map(|f| f.moves)
        .map_err(|e| anyhow!("{MOVES_FILE} does not parse: {}", e.message()))
}

/// The records of the map at the git revision `rev`, read with `git show`, not from the working
/// tree. A revision without the file holds no record; a revision git cannot resolve is an error.
pub(crate) fn moves_at(root: &Path, rev: &str) -> Result<Vec<MoveRecord>> {
    Ok(map_at(root, rev)?.1)
}

/// The text of the map at the git revision `rev` and its records, from one `git show`: no text and
/// no record when the revision has no map. A text that does not parse is an error that names the
/// file and `rev`; a revision git cannot resolve is an error.
pub(crate) fn map_at(root: &Path, rev: &str) -> Result<(Option<String>, Vec<MoveRecord>)> {
    map_at_as(root, rev, rev)
}

/// [`map_at`] at the revision `rev`, whose errors name it `name`: the branch a commit id was
/// read from.
pub(crate) fn map_at_as(
    root: &Path,
    rev: &str,
    name: &str,
) -> Result<(Option<String>, Vec<MoveRecord>)> {
    let Some(text) = map_text_at(root, rev, name)? else {
        return Ok((None, Vec::new()));
    };
    let recs = parse_moves(&text).with_context(|| format!("{MOVES_FILE} at {name}"))?;
    Ok((Some(text), recs))
}

/// The text of the map at the git revision `rev`, as `git show` gives it; `None` when the tree of
/// the revision has no map. A revision git cannot resolve, and a map it cannot read, are errors
/// that name the revision `name`.
/// The `./` reads the path from `root`, which can be a folder below the top of the repository.
fn map_text_at(root: &Path, rev: &str, name: &str) -> Result<Option<String>> {
    let git = Git::new(root);
    let out = git.run(&["show", &format!("{rev}:./{MOVES_FILE}")], None)?;
    if out.status.success() {
        let text = String::from_utf8(out.stdout)
            .map_err(|_| anyhow!("{MOVES_FILE} at {name} is not UTF-8"))?;
        return Ok(Some(text));
    }
    let listed = git.run(&["ls-tree", rev, "--", MOVES_FILE], None)?;
    if listed.status.success() && listed.stdout.is_empty() {
        return Ok(None);
    }
    bail!("cannot read {MOVES_FILE} at {name}: {}", said(&out.stderr))
}

/// The text of the map in the working tree; none when the file is missing.
fn read_text(root: &Path) -> Result<String> {
    match std::fs::read_to_string(root.join(MOVES_FILE)) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => bail!("cannot read {MOVES_FILE}: {e}"),
    }
}

/// The records of the map in the working tree, in file order; none when the file is missing. A
/// file that does not parse is an error that names it.
pub(crate) fn read_map(root: &Path) -> Result<Vec<MoveRecord>> {
    parse_moves(&read_text(root)?)
}

/// Append `rec` to the map in the working tree, after the records it holds, making the file when
/// it is missing. A file that holds text which does not parse is left as it is: an error.
pub(crate) fn append_move(root: &Path, rec: &MoveRecord) -> Result<()> {
    let path = root.join(MOVES_FILE);
    let mut text = read_text(root)?;
    parse_moves(&text)?;
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    if !text.trim().is_empty() {
        text.push('\n');
    }
    text.push_str(&render(std::slice::from_ref(rec))?);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot make the folder of {MOVES_FILE}"))?;
    }
    std::fs::write(&path, text).with_context(|| format!("cannot write {MOVES_FILE}"))
}

/// The id of a move: the first 12 hex chars of SHA-256 over `"{index}\n{from}\n{to}\n{date}"`,
/// where `index` is the record's 0-based place in the map. The index keeps the id of each record
/// unique, also for a move there and back on one day.
pub(crate) fn move_id(index: usize, from: &str, to: &str, date: NaiveDate) -> String {
    let digest = Sha256::digest(format!("{index}\n{from}\n{to}\n{date}").as_bytes());
    hex::encode(digest)[..12].to_string()
}

/// Whether `box mv --apply` may run in the checkout `root`: `Ok(Err(reason))` when it may not.
/// With no target branch there is no limit. With one, `HEAD` must hold the target and every
/// commit of `<target>..HEAD` must be a box commit ([`is_box_commit`]), so a move is made from the
/// tip of the target. A target that cannot be told (an unreadable roles file) refuses,
/// with that reason: an unknown target is not "no target".
pub(crate) fn move_allowed(root: &Path) -> Result<std::result::Result<(), String>> {
    let target = match resolve_target(root) {
        Ok(None) => return Ok(Ok(())),
        Ok(Some(t)) => t.branch,
        Err(e) => {
            return Ok(Err(format!(
                "the target branch is unknown: {e:#}; box mv runs only from its tip"
            )))
        }
    };
    let git = Git::new(root);
    let lead = format!("box mv runs only from the tip of {target}");
    let held = git.run(&["merge-base", "--is-ancestor", &target, "HEAD"], None)?;
    match held.status.code() {
        Some(0) => {}
        Some(1) => {
            return Ok(Err(format!(
                "{lead}: this branch does not contain it; move the collection on a branch cut \
                 from {target}"
            )))
        }
        _ => {
            return Ok(Err(format!(
                "{lead}: cannot compare this branch with it ({})",
                said(&held.stderr)
            )))
        }
    }
    // One NUL line opens each commit, then the paths it touches; no rename detection, so a code
    // file renamed into `docs/boxes/` still shows its old path.
    let log = git.run(
        &[
            "-c",
            "core.quotePath=false",
            "log",
            "--no-renames",
            "--name-only",
            "--format=%x00",
            &format!("{target}..HEAD"),
            "--",
        ],
        None,
    )?;
    if !log.status.success() {
        return Ok(Err(format!(
            "{lead}: cannot list the commits of this branch ({})",
            said(&log.stderr)
        )));
    }
    // git names each path from the top of the repository; `None` is a path outside `root`, which
    // no box commit of this project holds.
    let prefix = git.prefix()?;
    let text = String::from_utf8_lossy(&log.stdout);
    let mut commits: Vec<Option<Vec<&str>>> = Vec::new();
    for line in text.lines() {
        if line.starts_with('\0') {
            commits.push(Some(Vec::new()));
        } else if let (false, Some(commit)) = (line.is_empty(), commits.last_mut()) {
            match (line.strip_prefix(&prefix), commit.as_mut()) {
                (Some(path), Some(paths)) => paths.push(path),
                _ => *commit = None,
            }
        }
    }
    let refused = commits
        .iter()
        .filter(|paths| !paths.as_ref().is_some_and(|p| is_box_commit(p)))
        .count();
    if refused > 0 {
        return Ok(Err(format!(
            "{lead}: this branch holds {refused} commit(s) that are not box commits (a box commit \
             holds paths under docs/boxes and .codescout, and .md files elsewhere when it changes \
             {MOVES_FILE}); move the collection on a branch cut from {target}"
        )));
    }
    Ok(Ok(()))
}

/// Whether a commit that touches `paths` is one a branch may hold and still run `box mv`: every
/// path lies under `docs/boxes/` or `.codescout/`; or the commit changes [`MOVES_FILE`] and every
/// path outside those folders is a markdown file (the citations a move rewrites).
fn is_box_commit(paths: &[&str]) -> bool {
    let inside = |p: &str| INSIDE.iter().any(|dir| p.starts_with(dir));
    let moves = paths.contains(&MOVES_FILE);
    paths
        .iter()
        .all(|p| inside(p) || (moves && p.to_ascii_lowercase().ends_with(".md")))
}

#[cfg(test)]
mod tests {
    use super::super::commit::tests::T;
    use super::super::target::tests::fixture;
    use super::*;
    use std::path::PathBuf;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn rec(id: &str, from: &str, to: &str, date: &str) -> MoveRecord {
        MoveRecord {
            id: id.into(),
            from: from.into(),
            to: to.into(),
            date: d(date),
        }
    }

    fn commit(t: &T, rel: &str) {
        t.write(rel, "x\n");
        t.g(&["add", "-A"]);
        t.g(&["commit", "-q", "-m", rel]);
    }

    // mutation: the writer and the reader disagree on a field name, or the order of records changes.
    #[test]
    fn parse_and_render_round_trip() {
        let recs = vec![
            rec(
                "aaaaaaaaaaaa",
                "runtime/recon",
                "codescout/recon",
                "2026-12-18",
            ),
            rec(
                "bbbbbbbbbbbb",
                "codescout/recon",
                "quality/g/recon",
                "2026-12-19",
            ),
        ];
        let text = render(&recs).unwrap();
        assert!(text.starts_with("[[move]]\n"), "{text}");
        assert!(text.contains("date = \"2026-12-18\""), "{text}");
        assert_eq!(parse_moves(&text).unwrap(), recs);
        assert_eq!(parse_moves("").unwrap(), vec![]);
        assert_eq!(parse_moves("\n  \n").unwrap(), vec![]);
    }

    // mutation: a map that does not parse is read as an empty one.
    #[test]
    fn an_unparsable_map_is_an_error_that_names_the_file() {
        for bad in ["[[move]\nid = 1\n", "[[move]]\nid = \"x\"\n", "move = 3\n"] {
            let err = parse_moves(bad).unwrap_err().to_string();
            assert!(err.contains("docs/boxes/moves.toml"), "{bad:?}: {err}");
        }
    }

    // mutation: a rev without the file is an error, or the working tree is read in its place.
    #[test]
    fn a_missing_map_at_a_rev_is_empty() {
        let f = fixture(true, true, None);
        let root = f.t.repo.path();
        assert_eq!(moves_at(root, "HEAD").unwrap(), vec![]);
        // A file in the working tree only is not at the rev.
        f.t.write(
            MOVES_FILE,
            &render(&[rec("a", "x/y", "z/y", "2026-12-18")]).unwrap(),
        );
        assert_eq!(moves_at(root, "HEAD").unwrap(), vec![]);
        f.t.g(&["add", "-A"]);
        f.t.g(&["commit", "-q", "-m", "map"]);
        assert_eq!(moves_at(root, "HEAD").unwrap().len(), 1);
        assert_eq!(moves_at(root, "HEAD~1").unwrap(), vec![]);
        // A rev that does not exist is an error, not an empty map.
        assert!(moves_at(root, "no-such-branch").is_err());
    }

    // mutation: a date written as a TOML date (a backfill script writes that) is refused, or a
    // time of day is read as a date.
    #[test]
    fn a_date_may_be_a_string_or_a_toml_date_and_is_written_as_a_string() {
        let text = |date: &str| {
            format!("[[move]]\nid = \"a\"\nfrom = \"x/y\"\nto = \"z/y\"\ndate = {date}\n")
        };
        for date in ["\"2026-12-01\"", "2026-12-01"] {
            let recs = parse_moves(&text(date)).unwrap();
            assert_eq!(recs[0].date, d("2026-12-01"), "{date}");
        }
        for bad in [
            "2026-12-01T10:00:00",
            "2026-12-01T10:00:00Z",
            "\"soon\"",
            "12",
        ] {
            let err = parse_moves(&text(bad)).unwrap_err().to_string();
            assert!(err.contains(MOVES_FILE), "{bad}: {err}");
        }
        let written = render(&parse_moves(&text("2026-12-01")).unwrap()).unwrap();
        assert!(written.contains("date = \"2026-12-01\""), "{written}");
    }

    /// A project in the folder `sub` of the repository of `fixture`, with the map of `recs`
    /// committed there.
    fn in_a_subdirectory(recs: &[MoveRecord]) -> (super::super::target::tests::Fixture, PathBuf) {
        let f = fixture(true, true, None);
        f.t.write(&format!("sub/{MOVES_FILE}"), &render(recs).unwrap());
        f.t.g(&["add", "-A"]);
        f.t.g(&["commit", "-q", "-m", "map of sub"]);
        let root = f.t.repo.path().join("sub");
        (f, root)
    }

    // mutation: the map is asked for as `<rev>:docs/...`, which git reads from the top of the
    // repository, so the map of a project in a subdirectory reads as absent.
    #[test]
    fn a_map_of_a_project_in_a_subdirectory_is_read() {
        let recs = [rec("a", "x/y", "z/y", "2026-12-18")];
        let (f, root) = in_a_subdirectory(&recs);
        assert_eq!(moves_at(&root, "HEAD").unwrap(), recs);
        assert_eq!(moves_at(&root, "HEAD~1").unwrap(), vec![]);
        assert_eq!(moves_at(f.t.repo.path(), "HEAD").unwrap(), vec![]);
    }

    // mutation: a map whose object git cannot read is taken for a revision with no map.
    #[test]
    fn a_map_git_cannot_read_is_not_an_absent_one() {
        let f = fixture(true, true, None);
        let map = render(&[rec("a", "x/y", "z/y", "2026-12-18")]).unwrap();
        f.t.write(MOVES_FILE, &map);
        f.t.g(&["add", "-A"]);
        f.t.g(&["commit", "-q", "-m", "map"]);
        let oid = f.t.g(&["rev-parse", &format!("HEAD:{MOVES_FILE}")]);
        let object = format!(".git/objects/{}/{}", &oid[..2], &oid[2..]);
        std::fs::remove_file(f.t.repo.path().join(object)).unwrap();
        let err = moves_at(f.t.repo.path(), "HEAD").unwrap_err().to_string();
        assert!(err.contains(MOVES_FILE) && err.contains("HEAD"), "{err}");
    }

    // mutation: the paths of a commit are read from the top of the repository, so a box commit of
    // a project in a subdirectory is no box commit, or the boxes of another project pass for ours.
    #[test]
    fn a_box_commit_of_a_project_in_a_subdirectory_allows_a_move() {
        let (f, root) = in_a_subdirectory(&[]);
        f.t.g(&["branch", "-f", "dev", "HEAD"]);
        commit(&f.t, "sub/docs/boxes/l/l/e.md");
        assert_eq!(move_allowed(&root).unwrap(), Ok(()));
        commit(&f.t, "docs/boxes/l/l/e.md");
        assert!(move_allowed(&root).unwrap().is_err());
    }

    // mutation: the context of an unparsable map at a rev drops the file name.
    #[test]
    fn an_unparsable_map_at_a_rev_names_the_file_and_the_rev() {
        let f = fixture(true, true, None);
        f.t.write(MOVES_FILE, "[[move]\n");
        f.t.g(&["add", "-A"]);
        f.t.g(&["commit", "-q", "-m", "broken map"]);
        let err = moves_at(f.t.repo.path(), "HEAD").unwrap_err();
        let plain = err.to_string();
        assert!(
            plain.contains(MOVES_FILE) && plain.contains("HEAD"),
            "{plain}"
        );
    }

    // mutation: a multi-line stderr of git breaks the one-line refusal.
    #[test]
    fn what_git_said_is_one_line() {
        assert_eq!(
            said(b"fatal: a\n  hint: b\n\nhint: c\n"),
            "fatal: a hint: b hint: c"
        );
    }

    // mutation: the id hashes other text than the index, the two addresses and the date, or is not
    // 12 chars.
    #[test]
    fn the_id_is_twelve_hex_chars_of_the_sha256_of_index_from_to_and_date() {
        // printf '0\nruntime/recon\ncodescout/recon\n2026-12-18' | sha256sum
        assert_eq!(
            move_id(0, "runtime/recon", "codescout/recon", d("2026-12-18")),
            "ba8573e38eae"
        );
    }

    // mutation: the index is left out of the id, so a move back and forth on one day repeats an id.
    #[test]
    fn a_move_there_back_and_there_again_on_one_day_gets_three_ids() {
        let day = d("2026-12-18");
        let ids = [
            move_id(0, "a/x", "b/x", day),
            move_id(1, "b/x", "a/x", day),
            move_id(2, "a/x", "b/x", day),
        ];
        assert_ne!(ids[0], ids[1]);
        assert_ne!(ids[1], ids[2]);
        assert_ne!(ids[0], ids[2]);
        // printf '2\na/x\nb/x\n2026-12-18' | sha256sum
        assert_eq!(ids[2], "011b2e7a422d");
    }

    // mutation: an append rewrites the file, drops an earlier record, or leaves no separator.
    #[test]
    fn append_keeps_the_earlier_records_and_refuses_an_unparsable_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (a, b) = (
            rec(
                "aaaaaaaaaaaa",
                "runtime/recon",
                "codescout/recon",
                "2026-12-18",
            ),
            rec(
                "bbbbbbbbbbbb",
                "codescout/recon",
                "quality/recon",
                "2026-12-18",
            ),
        );
        append_move(root, &a).unwrap();
        append_move(root, &b).unwrap();
        let text = std::fs::read_to_string(root.join(MOVES_FILE)).unwrap();
        assert!(
            text.starts_with(&render(std::slice::from_ref(&a)).unwrap()),
            "{text}"
        );
        assert_eq!(parse_moves(&text).unwrap(), vec![a, b]);
        std::fs::write(root.join(MOVES_FILE), "[[move]\n").unwrap();
        let err = append_move(root, &rec("c", "x/y", "z/y", "2026-12-18")).unwrap_err();
        assert!(err.to_string().contains("docs/boxes/moves.toml"), "{err}");
        assert_eq!(
            std::fs::read_to_string(root.join(MOVES_FILE)).unwrap(),
            "[[move]\n"
        );
    }

    fn refusal(t: &T) -> String {
        move_allowed(t.repo.path()).unwrap().unwrap_err()
    }

    // mutation: a repository with no target is limited.
    #[test]
    fn with_no_target_every_branch_may_move() {
        let f = fixture(false, true, None);
        f.t.g(&["checkout", "-q", "-b", "work"]);
        commit(&f.t, "src/x.rs");
        assert_eq!(move_allowed(f.t.repo.path()).unwrap(), Ok(()));
    }

    // mutation: an unknown target (an unreadable roles file) is read as no target, so no limit.
    #[test]
    fn an_unknown_target_refuses_and_says_why() {
        let f = fixture(true, true, Some("[branch\n"));
        let why = refusal(&f.t);
        assert!(why.contains("unknown"), "{why}");
        assert!(why.contains(".codescout/box/roles.toml"), "{why}");
    }

    // mutation: the count is of files, not of commits, or a mixed commit passes for a box commit.
    #[test]
    fn the_refusal_counts_commits_outside_the_boxes_and_names_the_target() {
        let f = fixture(true, true, None);
        let t = &f.t;
        t.g(&["checkout", "-q", "-b", "work", "dev"]);
        commit(t, "docs/boxes/runtime/recon/e.md");
        // One commit, two code files: one commit.
        t.write("src/a.rs", "a\n");
        t.write("src/b.rs", "b\n");
        t.g(&["add", "-A"]);
        t.g(&["commit", "-q", "-m", "two files"]);
        // A commit of a box file and a code file is outside too.
        t.write("docs/boxes/runtime/recon/f.md", "f\n");
        t.write("src/c.rs", "c\n");
        t.g(&["add", "-A"]);
        t.g(&["commit", "-q", "-m", "mixed"]);
        assert_eq!(
            refusal(t),
            "box mv runs only from the tip of dev: this branch holds 2 commit(s) that are not box \
             commits (a box commit holds paths under docs/boxes and .codescout, and .md files \
             elsewhere when it changes docs/boxes/moves.toml); move the collection on a branch \
             cut from dev"
        );
    }

    // mutation: a commit that records a move and rewrites markdown outside the boxes (CLAUDE.md,
    // a spec) counts as code, so the second move of a series is refused.
    #[test]
    fn a_commit_that_changes_the_map_may_rewrite_markdown_elsewhere() {
        let f = fixture(true, true, None);
        let t = &f.t;
        t.g(&["checkout", "-q", "-b", "work", "dev"]);
        t.write("docs/boxes/moves.toml", "x\n");
        t.write("CLAUDE.md", "cites\n");
        t.write("docs/superpowers/specs/a.MD", "cites\n");
        t.write("docs/boxes/runtime/recon/e.md", "x\n");
        t.g(&["add", "-A"]);
        t.g(&["commit", "-q", "-m", "a move"]);
        assert_eq!(move_allowed(t.repo.path()).unwrap(), Ok(()));
    }

    // mutation: any markdown commit is allowed, whether or not it records a move.
    #[test]
    fn a_markdown_commit_that_records_no_move_is_refused() {
        let f = fixture(true, true, None);
        let t = &f.t;
        t.g(&["checkout", "-q", "-b", "work", "dev"]);
        commit(t, "CLAUDE.md");
        let why = refusal(t);
        assert!(
            why.contains("holds 1 commit(s) that are not box commits"),
            "{why}"
        );
    }

    // mutation: a commit that changes the map is allowed whatever else it holds.
    #[test]
    fn a_commit_that_changes_the_map_and_one_file_that_is_not_markdown_is_refused() {
        let f = fixture(true, true, None);
        let t = &f.t;
        t.g(&["checkout", "-q", "-b", "work", "dev"]);
        t.write("docs/boxes/moves.toml", "x\n");
        t.write("CLAUDE.md", "cites\n");
        t.write("src/a.rs", "fn a() {}\n");
        t.g(&["add", "-A"]);
        t.g(&["commit", "-q", "-m", "a move and code"]);
        let why = refusal(t);
        assert!(
            why.contains("holds 1 commit(s) that are not box commits"),
            "{why}"
        );
    }

    // mutation: only docs/boxes counts as inside, or `.codescout` commits are refused.
    #[test]
    fn box_and_codescout_commits_are_inside_the_limit() {
        let f = fixture(true, true, None);
        let t = &f.t;
        t.g(&["checkout", "-q", "-b", "work", "dev"]);
        commit(t, "docs/boxes/runtime/recon/e.md");
        commit(t, ".codescout/notes.txt");
        commit(t, "docs/boxes/moves.toml");
        assert_eq!(move_allowed(t.repo.path()).unwrap(), Ok(()));
    }

    // mutation: a path that merely starts like docs/boxes (docs/boxes-old, docs/boxesx) is inside.
    #[test]
    fn a_prefix_is_a_folder_not_a_string_prefix() {
        let f = fixture(true, true, None);
        let t = &f.t;
        t.g(&["checkout", "-q", "-b", "work", "dev"]);
        commit(t, "docs/boxes-old/x.md");
        assert!(refusal(t).contains("holds 1 commit(s)"));
    }

    // mutation: rename detection hides the code path a commit moved into docs/boxes.
    #[test]
    fn a_code_file_renamed_into_the_boxes_is_outside() {
        let f = fixture(true, true, None);
        let t = &f.t;
        t.write("src/keep.rs", "fn keep() {}\nfn more() {}\nfn lines() {}\n");
        t.g(&["add", "-A"]);
        t.g(&["commit", "-q", "-m", "code on dev"]);
        t.g(&["branch", "-f", "dev", "HEAD"]);
        t.g(&["checkout", "-q", "-b", "work", "dev"]);
        std::fs::create_dir_all(t.repo.path().join("docs/boxes/runtime")).unwrap();
        t.g(&["mv", "src/keep.rs", "docs/boxes/runtime/keep.rs"]);
        t.g(&["commit", "-q", "-m", "hide code in the boxes"]);
        assert!(refusal(t).contains("holds 1 commit(s)"));
    }

    // mutation: a branch that lacks the target's tip is allowed because its own commits are boxes.
    #[test]
    fn a_branch_that_lacks_the_target_tip_is_refused() {
        let f = fixture(true, true, None);
        let t = &f.t;
        t.g(&["checkout", "-q", "dev"]);
        commit(t, "src/newer.rs");
        t.g(&["checkout", "-q", "main"]);
        assert_eq!(
            refusal(t),
            "box mv runs only from the tip of dev: this branch does not contain it; move the \
             collection on a branch cut from dev"
        );
    }

    // mutation: the target at the tip itself, or a detached HEAD there, is refused.
    #[test]
    fn the_tip_itself_and_a_detached_head_there_may_move() {
        let f = fixture(true, true, None);
        let t = &f.t;
        t.g(&["checkout", "-q", "dev"]);
        assert_eq!(move_allowed(t.repo.path()).unwrap(), Ok(()));
        t.g(&["checkout", "-q", "--detach"]);
        assert_eq!(move_allowed(t.repo.path()).unwrap(), Ok(()));
    }

    // mutation: only a local target branch is read; `origin/<name>` is ignored.
    #[test]
    fn a_target_that_exists_only_on_the_remote_limits_too() {
        let f = fixture(true, false, None);
        let t = &f.t;
        t.g(&["checkout", "-q", "-b", "work", "origin/dev"]);
        assert_eq!(move_allowed(t.repo.path()).unwrap(), Ok(()));
        commit(t, "src/x.rs");
        assert!(refusal(t).contains("tip of origin/dev"), "{}", refusal(t));
    }

    // mutation: a target the override names that does not exist is read as no target.
    #[test]
    fn an_override_that_names_no_branch_refuses() {
        let f = fixture(true, true, Some("[branch]\ntarget = \"no-such\"\n"));
        let why = refusal(&f.t);
        assert!(why.contains("no-such"), "{why}");
    }
}
