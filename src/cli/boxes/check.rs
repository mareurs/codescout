//! `codescout box <key> check`: what is wrong in the box's collection folder, then the box's own
//! `check.py`.
//!
//! The report comes first and the box's script second: its output follows the findings on the
//! same stdout and stderr. A check never commits, so it goes through [`run_verb`], not
//! `run_and_commit`.
//!
//! Exit codes: `0` nothing found and `check.py` (if any) exited `0`; `1` findings exist; the
//! `check.py` code when it is not `0`; `2` not shown (no such box) or not done (`check.py` could
//! not start). A `check.py` that exits 1 or 2 cannot be told apart from "findings" or from a
//! refusal. The scope is the whole collection folder, `archive/` included: an archived entry whose
//! log disagrees with its status is reported. An entry file that cannot be read does not stop the
//! check: the rest of the box is checked, and each unread file is a finding (exit 1). With
//! `--json`, the script's stdout goes to stderr so stdout stays one JSON document.

use anyhow::{anyhow, Result};
use serde_json::json;
use std::io::Write;
use std::path::Path;

use super::names::{plain_name, script, shadowed};
use super::read::{clipped, clipped_to, unread_json, UNREAD_PATH_CLIP};
use super::run_verb::{run_verb_with, NotDone};
use super::timeline::judge_box;
use super::{not_done, Outcome};
use crate::cli::hot_view::one_line;
use crate::cli::tee::Sink;
use crate::librarian::lifecycle::collection::{load_collection_lenient, Unread};
use crate::librarian::lifecycle::log::log_disagreement;

/// What the check found in the collection folder and among the box's scripts, and in the decisions
/// of the box (judged against the working tree and the documents they cite).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Findings {
    /// The first line of the report: the box and what the check covers.
    pub scope: String,
    /// Tree problems: a file the lifecycle tree could not place, parse or validate. A box with
    /// decisions whose documents could not be listed or read also has one line here, saying that
    /// its decisions were not judged.
    pub problems: Vec<String>,
    /// `<entry path>: <complaint>` for each entry (archived ones included) whose log ends at another status.
    pub log_disagreements: Vec<String>,
    /// The repo-relative scripts of the box that never run because a core verb has their name.
    pub shadowed: Vec<String>,
    /// The entry files the check could not read. The rest of the box is still checked; a box with
    /// an unread file is incomplete, so each is a finding. The text report says
    /// `<path>: not read: <reason>`; `--json` gives `{path, reason}`, as `list` does.
    pub unread: Vec<Unread>,
    /// `<entry path>: supersedes [[<target>]], which is still in force; run <the close command>`
    /// for each decision of this box with a `**Supersedes:**` line whose target is a decision still
    /// in force (the supersession was written by hand and the old decision was not closed).
    pub supersedes_target_live: Vec<String>,
    /// `<entry path>: suspect: <reasons>` for each decision of this box in force that is suspect.
    pub suspect: Vec<String>,
}

impl Findings {
    pub fn is_empty(&self) -> bool {
        self.problems.is_empty()
            && self.log_disagreements.is_empty()
            && self.shadowed.is_empty()
            && self.unread.is_empty()
            && self.supersedes_target_live.is_empty()
            && self.suspect.is_empty()
    }
}

/// The findings for the live collection `key`.
pub fn findings(root: &Path, key: &str) -> Result<Findings> {
    plain_name(key).map_err(|e| anyhow!(e))?;
    let loaded = load_collection_lenient(root, key)?;
    let mut problems: Vec<String> = loaded
        .tree
        .problems
        .iter()
        .map(ToString::to_string)
        .collect();
    let log_disagreements = loaded
        .tree
        .collections
        .iter()
        .filter(|c| c.dir == loaded.dir)
        .flat_map(|c| &c.entries)
        .filter_map(|e| {
            log_disagreement(&e.meta.status, &e.meta.log).map(|l| format!("{}: {l}", e.rel_path))
        })
        .collect();
    // The box's own decisions, judged: a box with none reads no repository listing. When the
    // documents cannot be listed or read, the decisions are not judged and a finding says so (a
    // check that skipped them would pass them).
    let judged = judge_box(root, &loaded).unwrap_or_else(|e| {
        problems.push(format!("the decisions of this box were not judged: {e}"));
        Vec::new()
    });
    let supersedes_target_live = judged
        .iter()
        .flat_map(|j| {
            j.live_targets.iter().map(move |(target, holder)| {
                format!(
                    "{}: supersedes [[{target}]], which is still in force; run `codescout box {holder} close {target} superseded`",
                    j.rel_path
                )
            })
        })
        .collect();
    let suspect = judged
        .iter()
        .filter(|j| !j.reasons.is_empty())
        .map(|j| format!("{}: suspect: {}", j.rel_path, j.reasons.join("; ")))
        .collect();
    Ok(Findings {
        scope: format!(
            "check: {key} ({}). Scope: this collection folder and the names of the box's scripts; for its decisions, the documents they cite in other folders.",
            loaded.dir
        ),
        problems,
        log_disagreements,
        shadowed: shadowed(root, key),
        unread: loaded.unread,
        supersedes_target_live,
        suspect,
    })
}

/// The report as text: the scope line, then each finding, or that there is none.
fn render_text(f: &Findings) -> String {
    let mut text = format!("{}\n", f.scope);
    if f.is_empty() {
        text.push_str("no findings.\n");
        return text;
    }
    let shadowed: Vec<String> = f
        .shadowed
        .iter()
        .map(|file| {
            format!(
                "{file}: a script with the name of a core verb is never run; give it another name"
            )
        })
        .collect();
    let unread: Vec<String> = f
        .unread
        .iter()
        .map(|u| {
            format!(
                "{}: not read: {}",
                clipped_to(&u.rel_path, UNREAD_PATH_CLIP),
                clipped(&u.reason)
            )
        })
        .collect();
    for (label, list) in [
        ("problems", &f.problems),
        ("log disagreements", &f.log_disagreements),
        ("unread files", &unread),
        ("supersedes with a live target", &f.supersedes_target_live),
        ("suspect decisions", &f.suspect),
        ("shadowed scripts", &shadowed),
    ] {
        if !list.is_empty() {
            text.push_str(&format!("{label} ({}):\n", list.len()));
            for item in list {
                text.push_str(&format!("- {item}\n"));
            }
        }
    }
    text
}

/// Check the box `key`: print the findings to `out`, run its `check.py` if it has one, and decide
/// the exit code. `exe` is the `codescout` binary `check.py` runs through. In text mode the whole
/// report went to `out` and the outcome carries no text; in JSON mode `out` gets nothing and the
/// outcome carries the one object, printed after `check.py` has run (its code is in it).
///
/// An error is a `NOT SHOWN` reason: no such box, or a key that is not a plain name.
pub fn check_box(
    exe: std::result::Result<&Path, &str>,
    root: &Path,
    key: &str,
    json: bool,
    args: &[String],
    out: &mut dyn Write,
) -> Result<Outcome> {
    let f = findings(root, key)?;
    let has_script = script(root, Some(key), "check").is_some();
    let exe = match (has_script, exe) {
        (true, Err(why)) => {
            return Ok(not_done(json, &format!("no codescout binary: {why}")));
        }
        (true, Ok(exe)) => Some(exe),
        (false, _) => None,
    };
    if !json {
        let _ = out.write_all(render_text(&f).as_bytes());
        let _ = out.flush();
    }
    let script_code = match exe {
        None => None,
        Some(exe) => {
            // In JSON mode our stdout is one document: the script's text goes to stderr.
            let stdout = if json { Sink::Stderr } else { Sink::Stdout };
            match run_verb_with(exe, root, key, "check", args, stdout) {
                Ok(run) => Some(run.code),
                Err(e) => {
                    return Ok(match e.downcast::<NotDone>() {
                        Ok(refused) => not_done(json, &refused.0),
                        Err(e) => not_done(json, &one_line(&e)),
                    })
                }
            }
        }
    };
    let code = match script_code {
        Some(c) if c != 0 => c,
        _ if !f.is_empty() => 1,
        _ => 0,
    };
    let stdout = if json {
        format!(
            "{}\n",
            json!({
                "shown": true,
                "scope": f.scope,
                "problems": f.problems,
                "log_disagreements": f.log_disagreements,
                "shadowed": f.shadowed,
                "unread": unread_json(&f.unread),
                "supersedes_target_live": f.supersedes_target_live,
                "suspect": f.suspect,
                "box_check": {"code": script_code, "ran": script_code.is_some()},
            })
        )
    } else {
        String::new()
    };
    Ok(Outcome { code, stdout })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const README: &str = "---\ntitle: L\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\nBody.\n";

    struct Repo(tempfile::TempDir);

    impl Repo {
        fn new() -> Repo {
            let repo = Repo(tempfile::tempdir().unwrap());
            let mut init = std::process::Command::new("git");
            init.arg("init").arg("-q").arg(repo.0.path());
            for var in crate::util::git_env::GIT_REDIRECTING_ENV {
                init.env_remove(var);
            }
            let init = init.status().unwrap();
            assert!(init.success());
            repo.write("docs/trackers/ledgers/l/readme.md", README);
            repo
        }

        fn write(&self, rel: &str, text: &str) {
            let p = self.0.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }

        /// An entry with `status` and a `log` whose items are `log` (each `<event> `).
        fn entry(&self, name: &str, status: &str, log: &[&str]) {
            let mut front = format!(
                "---\nentry_kind: f\ntitle: t\nstatus: {status}\nstatus_since: 2026-11-10\ncreated: 2026-11-10\n"
            );
            if !log.is_empty() {
                front.push_str("log:\n");
                for item in log {
                    front.push_str(&format!("- {item}\n"));
                }
            }
            front.push_str("---\n");
            self.write(&format!("docs/trackers/ledgers/l/{name}.md"), &front);
        }

        /// Run the check with no `check.py` and no binary; the report as text, and the outcome.
        fn check(&self, json: bool) -> (String, Outcome) {
            let mut out = Vec::new();
            let o = check_box(Err("none"), self.0.path(), "l", json, &[], &mut out).unwrap();
            (String::from_utf8(out).unwrap(), o)
        }
    }

    #[test]
    fn a_clean_box_checks_clean() {
        let r = Repo::new();
        r.entry("a", "open", &["2026-11-10 open created codescout:a"]);
        let (text, o) = r.check(false);
        assert_eq!(o.code, 0, "{text}");
        assert!(text.contains("no findings."), "{text}");
        assert_eq!(o.stdout, "");
    }

    #[test]
    fn a_hand_edited_status_is_reported() {
        let r = Repo::new();
        r.entry("a", "fixed", &["2026-11-10 open created codescout:a"]);
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains(
                "- docs/trackers/ledgers/l/a.md: the log ends at \"open\" but the status is \"fixed\"\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn a_broken_entry_is_reported() {
        let r = Repo::new();
        r.write("docs/trackers/ledgers/l/bad.md", "---\ntitle: x\n---\n");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(text.contains("problems (1):\n- "), "{text}");
        assert!(text.contains("bad.md"), "{text}");
    }

    #[test]
    fn an_archived_entry_whose_log_disagrees_is_reported() {
        let r = Repo::new();
        r.write(
            "docs/trackers/ledgers/l/archive/2026-10-01-b.md",
            "---\nentry_kind: f\ntitle: t\nstatus: fixed\nstatus_since: 2026-10-02\ncreated: 2026-10-01\nclosed: 2026-10-02\nlog:\n- 2026-10-01 open created codescout:a\n---\n",
        );
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains("l/archive/2026-10-01-b.md: the log ends at \"open\""),
            "{text}"
        );
    }

    #[test]
    fn the_scope_line_comes_first() {
        let r = Repo::new();
        r.entry("a", "fixed", &["2026-11-10 open created codescout:a"]);
        let (text, _) = r.check(false);
        assert_eq!(
            text.lines().next().unwrap(),
            "check: l (docs/trackers/ledgers/l). Scope: this collection folder and the names of the box's scripts; for its decisions, the documents they cite in other folders."
        );
    }

    /// A box that holds decisions: a decision ends as `superseded` or `dropped`, or is carried out as `done`.
    const DECISION_README: &str = "---\ntitle: D\nentry_kinds: [decision]\nstatuses: {open: open, done: terminal, superseded: terminal, dropped: terminal}\ninitial_status: open\n---\nBody.\n";

    impl Repo {
        /// A decision of the box `boxname`: `extra` is more frontmatter lines, `body` the text below.
        fn decision(
            &self,
            boxname: &str,
            name: &str,
            status: &str,
            created: &str,
            extra: &str,
            body: &str,
        ) {
            self.write(
                &format!("docs/trackers/ledgers/{boxname}/{name}.md"),
                &format!(
                    "---\nentry_kind: decision\ntitle: t\nstatus: {status}\nstatus_since: {created}\ncreated: {created}\n{extra}---\n{body}\n"
                ),
            );
        }

        /// The decision `name` of `boxname`, superseded on `on` (it names no successor).
        fn superseded(&self, boxname: &str, name: &str, created: &str, on: &str) {
            self.decision(
                boxname,
                name,
                "superseded",
                created,
                &format!(
                    "closed: {on}\nlog:\n  - \"{created} open created me\"\n  - \"{on} open -> superseded me\"\n"
                ),
                "",
            );
        }

        /// The check of the box `key`: the report as text, and the outcome.
        fn check_of(&self, key: &str, json: bool) -> (String, Outcome) {
            let mut out = Vec::new();
            let o = check_box(Err("none"), self.0.path(), key, json, &[], &mut out).unwrap();
            (String::from_utf8(out).unwrap(), o)
        }
    }

    #[test]
    fn a_suspect_decision_is_a_finding_of_its_own_box_only() {
        let r = Repo::new();
        r.write("docs/trackers/ledgers/l/readme.md", DECISION_README);
        r.write("docs/trackers/ledgers/s/readme.md", DECISION_README);
        // `A` of box `l` rests on `b` of box `s`, which left force after `A` was set.
        r.decision(
            "l",
            "2026-11-01-a",
            "open",
            "2026-11-01",
            "",
            "**Rests on:** [[2026-11-02-b]]",
        );
        r.superseded("s", "2026-11-02-b", "2026-11-02", "2026-11-10");
        // `c` of box `s` names `A` as where it came from (a backward label: it rests on nothing),
        // so `A` is loaded into the check of `s` and must still not be a finding of `s`.
        r.decision(
            "s",
            "2026-11-03-c",
            "open",
            "2026-11-03",
            "",
            "**Promoted from:** [[2026-11-01-a]]",
        );

        let (text, o) = r.check_of("l", false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains("suspect decisions (1):\n- docs/trackers/ledgers/l/2026-11-01-a.md: suspect: rests on [[2026-11-02-b]], which was superseded\n"),
            "{text}"
        );
        let f = findings(r.0.path(), "l").unwrap();
        assert_eq!(f.suspect.len(), 1, "{f:?}");
        assert!(f.supersedes_target_live.is_empty(), "{f:?}");

        // The suspect decision belongs to `l`: the box `s`, which holds the superseded `b` and the
        // fresh `c`, has no finding.
        let (text, o) = r.check_of("s", false);
        assert_eq!(o.code, 0, "{text}");
        assert!(text.contains("no findings."), "{text}");

        // `--json`: both new keys are arrays of strings.
        let (_, o) = r.check_of("l", true);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(v["suspect"], json!([f.suspect[0]]), "{v}");
        assert_eq!(v["supersedes_target_live"], json!([]), "{v}");
        let (_, o) = r.check_of("s", true);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(v["suspect"], json!([]), "{v}");
    }

    #[test]
    fn a_hand_written_supersedes_line_on_a_live_target_is_a_finding_that_names_the_command() {
        let r = Repo::new();
        r.write("docs/trackers/ledgers/l/readme.md", DECISION_README);
        r.write("docs/trackers/ledgers/s/readme.md", DECISION_README);
        r.decision("l", "2026-11-01-old", "open", "2026-11-01", "", "");
        r.decision(
            "l",
            "2026-11-05-new",
            "open",
            "2026-11-05",
            "",
            "**Supersedes:** [[2026-11-01-old]]",
        );
        let (text, o) = r.check_of("l", false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains("supersedes with a live target (1):\n- docs/trackers/ledgers/l/2026-11-05-new.md: supersedes [[2026-11-01-old]], which is still in force; run `codescout box l close 2026-11-01-old superseded`\n"),
            "{text}"
        );
        let f = findings(r.0.path(), "l").unwrap();
        assert!(
            f.suspect.is_empty(),
            "a supersession is a note, not a reason: {f:?}"
        );

        // The command names the box that holds the target: here another box.
        r.decision("s", "2026-11-02-far", "open", "2026-11-02", "", "");
        r.decision(
            "l",
            "2026-11-06-newer",
            "open",
            "2026-11-06",
            "",
            "**Supersedes:** [[2026-11-02-far]]",
        );
        let (text, _) = r.check_of("l", false);
        assert!(
            text.contains("2026-11-06-newer.md: supersedes [[2026-11-02-far]], which is still in force; run `codescout box s close 2026-11-02-far superseded`"),
            "{text}"
        );

        // Closing the targets as superseded clears both findings.
        r.superseded("l", "2026-11-01-old", "2026-11-01", "2026-11-05");
        r.superseded("s", "2026-11-02-far", "2026-11-02", "2026-11-06");
        let (text, o) = r.check_of("l", false);
        assert_eq!(o.code, 0, "{text}");
        assert!(text.contains("no findings."), "{text}");
    }

    #[test]
    fn a_box_with_no_decision_is_judged_without_listing_the_repository() {
        // A directory with no repository: the listing would fail. The box holds no decision, so
        // none is made, and the report is the one it always was.
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("docs/trackers/ledgers/l");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("readme.md"), README).unwrap();
        let f = findings(dir.path(), "l").unwrap();
        assert!(f.is_empty(), "{f:?}");
    }

    #[test]
    fn json_has_the_shape_and_no_script_means_ran_false() {
        let r = Repo::new();
        r.entry("a", "fixed", &["2026-11-10 open created codescout:a"]);
        let (text, o) = r.check(true);
        assert_eq!(text, "", "JSON mode writes nothing to the stream");
        assert_eq!(o.code, 1);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(v["shown"], true);
        assert!(v["scope"].as_str().unwrap().starts_with("check: l ("));
        assert_eq!(v["problems"], json!([]));
        assert_eq!(v["log_disagreements"].as_array().unwrap().len(), 1);
        assert_eq!(v["box_check"], json!({"code": null, "ran": false}));
    }

    #[test]
    fn a_check_py_that_cannot_run_without_a_binary_is_not_done() {
        let r = Repo::new();
        r.write(".codescout/scripts/l/check.py", "print(1)\n");
        let (text, o) = r.check(false);
        assert_eq!(o.code, 2);
        assert_eq!(text, "", "nothing printed before the refusal");
        assert!(o.stdout.starts_with("NOT DONE — "), "{o:?}");
    }

    #[test]
    fn a_script_with_a_core_name_is_a_finding_and_check_py_is_not() {
        let r = Repo::new();
        r.write(".codescout/scripts/l/find.py", "\"\"\"Shadow.\"\"\"\n");
        let f = findings(r.0.path(), "l").unwrap();
        assert_eq!(f.shadowed, [".codescout/scripts/l/find.py".to_string()]);
        assert!(!f.is_empty(), "a shadowed script alone is a finding");
        let text = render_text(&f);
        assert!(
            text.contains(
                "- .codescout/scripts/l/find.py: a script with the name of a core verb is never run; give it another name\n"
            ),
            "{text}"
        );
        // `check.py` runs after the findings: it is no shadowed script.
        std::fs::remove_file(r.0.path().join(".codescout/scripts/l/find.py")).unwrap();
        r.write(".codescout/scripts/l/check.py", "print(1)\n");
        let f = findings(r.0.path(), "l").unwrap();
        assert!(f.shadowed.is_empty(), "{f:?}");
        assert!(f.is_empty(), "{f:?}");
    }

    /// An entry file of the box `l` whose bytes are not UTF-8.
    fn write_unreadable(r: &Repo, name: &str) {
        let p =
            r.0.path()
                .join(format!("docs/trackers/ledgers/l/{name}.md"));
        std::fs::write(p, [0xffu8, 0xfe, b'\n']).unwrap();
    }

    #[test]
    fn a_file_that_is_not_utf8_is_a_finding_and_the_rest_of_the_box_is_checked() {
        let r = Repo::new();
        r.entry("good", "open", &["2026-11-10 open created codescout:a"]);
        r.entry("hand", "fixed", &["2026-11-10 open created codescout:a"]);
        write_unreadable(&r, "bad");
        let f = findings(r.0.path(), "l").unwrap();
        assert!(!f.is_empty(), "{f:?}");
        assert_eq!(f.unread.len(), 1, "{f:?}");
        assert!(
            f.unread[0]
                .rel_path
                .starts_with("docs/trackers/ledgers/l/bad.md"),
            "{f:?}"
        );
        assert_eq!(
            f.log_disagreements.len(),
            1,
            "the other entries are still checked: {f:?}"
        );
        assert!(
            f.problems.is_empty(),
            "no second, misleading problem for the unread file: {f:?}"
        );
        let (text, o) = r.check(false);
        assert_eq!(o.code, 1, "{text}");
        assert!(
            text.contains("unread files (1):\n- docs/trackers/ledgers/l/bad.md: not read: "),
            "{text}"
        );
    }

    #[test]
    fn a_file_that_is_not_utf8_alone_exits_1_and_json_lists_it() {
        let r = Repo::new();
        r.entry("good", "open", &["2026-11-10 open created codescout:a"]);
        write_unreadable(&r, "bad");
        let (_, o) = r.check(true);
        assert_eq!(o.code, 1);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        // The same shape and texts as `list --json`: `{path, reason}`, the reason whole.
        let loaded = load_collection_lenient(r.0.path(), "l").unwrap();
        assert_eq!(loaded.unread.len(), 1);
        assert_eq!(
            v["unread"],
            json!([{"path": "docs/trackers/ledgers/l/bad.md", "reason": loaded.unread[0].reason}]),
            "{v}"
        );
        // A clean box has an empty `unread` and exits 0.
        let clean = Repo::new();
        clean.entry("a", "open", &["2026-11-10 open created codescout:a"]);
        let (_, o) = clean.check(true);
        let v: Value = serde_json::from_str(&o.stdout).unwrap();
        assert_eq!(v["unread"], json!([]), "{v}");
        assert_eq!(o.code, 0);
    }

    #[test]
    fn an_unknown_box_or_a_key_with_a_slash_is_an_error() {
        let r = Repo::new();
        let mut out = Vec::new();
        for key in ["nope", "l/../x"] {
            let e = check_box(Err("none"), r.0.path(), key, false, &[], &mut out).unwrap_err();
            assert!(!format!("{e}").is_empty());
        }
        assert!(out.is_empty());
    }
}
