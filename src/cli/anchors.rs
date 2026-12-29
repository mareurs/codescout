//! `codescout anchors <doc>` — show, set or re-hash the anchors of a spec or a plan.
//!
//! A document under `docs/superpowers/specs` or `plans` may carry `anchors:` in its frontmatter:
//! the code symbols it rests on, each with the hash of its text. With no flag the command shows
//! each anchor as `fresh`, `changed` or `gone`. `--anchor <target>` replaces and hashes the list;
//! `--drop <target>` removes a held target and preserves the other hashes; `--reaffirm` re-hashes
//! the targets the document holds. The command writes the document and
//! commits nothing: it prints the `git add … && git commit …` line to run.
//!
//! A refusal is one line on stdout: `NOT DONE — <reason>; <next step>`, exit code 2. With
//! `--json` it is `{"done": false, "reason": …}`.

use std::path::{Path, PathBuf};

use clap::Args;
use serde_json::json;

use crate::librarian::current_project::lookup_git_root;
use crate::librarian::lifecycle::anchor::document::{in_scope, read_doc_anchors, resolve_target};
use crate::librarian::lifecycle::anchor::{
    parse_target, prepare_exact, prepare_with_notes, Anchor,
};
use crate::librarian::lifecycle::timeline::load::{AnchorState, WorktreeHasher};
use crate::librarian::lifecycle::write::set_document_anchors;
use crate::util::fs::atomic_write;
use crate::util::text::shell_quote;

#[derive(Debug, Args)]
pub struct AnchorsArgs {
    /// The spec or plan, relative to the project root (or the working directory) or absolute.
    pub doc: PathBuf,
    /// A target the document rests on: `path#symbol`, `path.md#heading`, `path.md#@segment`, `path`, or
    /// `path:line` (the symbol that holds the line). Repeat the flag. Replaces the list and hashes every target.
    #[arg(long = "anchor")]
    pub anchors: Vec<String>,
    /// Remove a target as shown by `codescout anchors <doc>` and preserve all other hashes.
    /// Repeat the flag to remove multiple targets.
    #[arg(long = "drop", value_name = "TARGET")]
    pub drop_targets: Vec<String>,
    /// Re-hash the targets the document already holds, as they are committed now.
    #[arg(long)]
    pub reaffirm: bool,
    /// Project root override (defaults to cwd). The git root at or above it is used.
    #[arg(long)]
    pub project: Option<PathBuf>,
    /// Emit one JSON object on stdout instead of text.
    #[arg(long)]
    pub json: bool,
}

/// What a run decided and what it prints. [`run`] prints it and exits with `code`.
#[derive(Debug)]
pub struct Outcome {
    /// `0` done, `2` not done.
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

fn not_done(reason: &str, json: bool) -> Outcome {
    let stdout = if json {
        format!("{}\n", json!({"done": false, "reason": reason}))
    } else {
        format!("NOT DONE — {reason}\n")
    };
    Outcome {
        code: 2,
        stdout,
        stderr: String::new(),
    }
}

pub fn evaluate(args: &AnchorsArgs, cwd: &Path) -> Outcome {
    match evaluate_inner(args, cwd) {
        Ok(out) => out,
        Err(reason) => not_done(&reason, args.json),
    }
}

fn evaluate_inner(args: &AnchorsArgs, cwd: &Path) -> Result<Outcome, String> {
    if args.reaffirm && !args.anchors.is_empty() {
        return Err("give --anchor or --reaffirm, not both; run it once for each".into());
    }
    if !args.drop_targets.is_empty() && (args.reaffirm || !args.anchors.is_empty()) {
        return Err(
            "give --drop on its own; use --anchor to replace the list or --reaffirm to re-hash it"
                .into(),
        );
    }
    let start = args.project.clone().unwrap_or_else(|| cwd.to_path_buf());
    let start = std::fs::canonicalize(&start).map_err(|e| {
        format!(
            "cannot resolve {}: {e}; give --project a directory",
            start.display()
        )
    })?;
    let root = lookup_git_root(&start).ok_or_else(|| {
        format!(
            "{} is not inside a git repository; run it in the project",
            start.display()
        )
    })?;
    let rel = doc_rel(&root, &start, &args.doc)?;
    if !in_scope(&rel) {
        return Err(format!(
            "{rel} is not under docs/superpowers/specs or plans; a box entry takes \
             codescout box <key> add|reaffirm --anchor"
        ));
    }
    let text = std::fs::read_to_string(root.join(&rel))
        .map_err(|e| format!("cannot read {rel}: {e}; give a document that exists"))?;
    if let Err(e) = crate::markdown::frontmatter::parse(&text) {
        return Err(format!(
            "{rel} has a frontmatter that does not parse ({e}); fix the YAML by hand, then run again"
        ));
    }
    if args.anchors.is_empty() && !args.reaffirm && args.drop_targets.is_empty() {
        return Ok(show(&root, &rel, &text, args.json));
    }
    set(args, &root, &rel, &text)
}

/// The repo-relative, `/`-separated path of `doc`, taken from `start` when it is relative.
fn doc_rel(root: &Path, start: &Path, doc: &Path) -> Result<String, String> {
    let abs = if doc.is_absolute() {
        doc.to_path_buf()
    } else {
        start.join(doc)
    };
    let abs = std::fs::canonicalize(&abs).unwrap_or(abs);
    let rel = abs.strip_prefix(root).map_err(|_| {
        format!(
            "{} is outside the project {}; give a document inside it",
            doc.display(),
            root.display()
        )
    })?;
    Ok(rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/"))
}

fn status_of(text: &str) -> Option<String> {
    crate::markdown::frontmatter::parse(text)
        .ok()
        .and_then(|(fm, _)| fm)
        .and_then(|fm| fm.status)
}

fn show(root: &Path, rel: &str, text: &str, json: bool) -> Outcome {
    let doc = read_doc_anchors(text);
    let hasher = WorktreeHasher::new(root);
    let mut rows: Vec<(String, &'static str, String)> = Vec::new();
    for a in &doc.anchors {
        let (state, why) = match hasher.hash(&a.target) {
            AnchorState::Hash(h) | AnchorState::Edited(h) if h == a.hash => {
                ("fresh", String::new())
            }
            AnchorState::Hash(_) => ("changed", "its text differs from the anchored hash".into()),
            AnchorState::Edited(_) => (
                "changed",
                "its text differs from the anchored hash; the file has uncommitted edits".into(),
            ),
            AnchorState::Gone(why) => ("gone", why),
        };
        rows.push((a.target.to_string(), state, why));
    }
    for item in &doc.unread {
        rows.push((
            item.clone(),
            "unread",
            "not a target with a 64-hex sha256".into(),
        ));
    }
    let liveness = if doc.live {
        "live".to_string()
    } else {
        format!("ended ({})", status_of(text).unwrap_or_default())
    };
    let stdout = if json {
        let anchors: Vec<_> = rows
            .iter()
            .map(|(t, s, w)| json!({"target": t, "state": s, "why": w}))
            .collect();
        format!(
            "{}\n",
            json!({"doc": rel, "anchors": anchors, "live": doc.live, "liveness": liveness})
        )
    } else if rows.is_empty() && !doc.live {
        format!("no anchors; {rel} is {liveness}, so nothing rests on it\n")
    } else if rows.is_empty() {
        "no anchors; codescout anchors <doc> --anchor path#symbol (or path:line)\n"
            .replace("<doc>", rel)
    } else {
        let mut s = String::new();
        for (t, state, why) in &rows {
            if why.is_empty() {
                s.push_str(&format!("{t} {state}\n"));
            } else {
                s.push_str(&format!("{t} {state} ({why})\n"));
            }
        }
        s.push_str(&format!("{liveness}\n"));
        s
    };
    Outcome {
        code: 0,
        stdout,
        stderr: String::new(),
    }
}

fn anchors_after_drop(
    rel: &str,
    mut held: Vec<Anchor>,
    targets: &[String],
) -> Result<Vec<Anchor>, String> {
    let targets = targets
        .iter()
        .map(|raw| parse_target(raw).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    for target in &targets {
        if !held.iter().any(|a| &a.target == target) {
            return Err(format!(
                "{rel} has no anchor for {target}; run `codescout anchors <doc>` to list its targets"
            ));
        }
    }
    held.retain(|a| !targets.contains(&a.target));
    Ok(held)
}

fn set(args: &AnchorsArgs, root: &Path, rel: &str, text: &str) -> Result<Outcome, String> {
    let mut notes = Vec::new();
    let doc = read_doc_anchors(text);
    if (args.reaffirm || !args.drop_targets.is_empty()) && !doc.unread.is_empty() {
        return Err(format!(
            "{rel} holds anchor items that do not read: {}; fix them by hand, or give \
             every anchor again with --anchor",
            doc.unread.join("; ")
        ));
    }
    let held: Vec<String> = doc.anchors.iter().map(|a| a.target.to_string()).collect();
    let anchors = if args.drop_targets.is_empty() {
        let raw: Vec<String> = if args.reaffirm {
            if doc.anchors.is_empty() {
                return Err(format!("{rel} has no anchors; give them with --anchor"));
            }
            doc.anchors.iter().map(|a| a.target.to_string()).collect()
        } else {
            let mut targets = Vec::new();
            for t in &args.anchors {
                let (target, note) = resolve_target(root, t)?;
                notes.extend(note);
                targets.push(target);
            }
            targets
        };
        if args.reaffirm {
            prepare_exact(root, &raw).map_err(|e| e.to_string())?
        } else {
            let prepared = prepare_with_notes(root, &raw).map_err(|e| e.to_string())?;
            for (given, resolved) in prepared.resolved {
                notes.push(format!("understood {given} as {resolved}"));
            }
            prepared.anchors
        }
    } else {
        anchors_after_drop(rel, doc.anchors, &args.drop_targets)?
    };
    // `--anchor` replaces the whole list. Name what it leaves out, so an agent that gave only the
    // anchor it wants to add sees the loss before it commits.
    let dropped: Vec<String> = if args.drop_targets.is_empty() {
        held.iter()
            .filter(|held| !anchors.iter().any(|a| a.target.to_string() == **held))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    if !dropped.is_empty() {
        notes.push(format!(
            "dropped {} of the {} anchors held: {}; `--anchor` replaces the list, so give every \
             anchor again to keep one",
            dropped.len(),
            held.len(),
            dropped.join(", ")
        ));
    }
    let new = set_document_anchors(text, &anchors).map_err(|p| {
        format!("cannot write the anchors of {rel}: {p:?}; fix the frontmatter by hand")
    })?;
    atomic_write(&root.join(rel), &new)
        .map_err(|e| format!("cannot write {rel}: {e}; check that the file is writable"))?;
    let path = shell_quote(rel).unwrap_or_else(|| "<the document>".to_string());
    let message = shell_quote(&format!("docs: anchors of {rel}"))
        .unwrap_or_else(|| "'docs: anchors'".to_string());
    let commit = format!("git add -- {path} && git commit -m {message} -- {path}");
    let stdout = if args.json {
        let targets: Vec<String> = anchors.iter().map(|a| a.target.to_string()).collect();
        format!(
            "{}\n",
            json!({"doc": rel, "wrote": targets, "dropped": dropped, "notes": notes, "commit": commit})
        )
    } else {
        let mut s = String::new();
        for n in &notes {
            s.push_str(n);
            s.push('\n');
        }
        s.push_str(&format!(
            "wrote {} anchor(s) to {rel}; run:\n{commit}\n",
            anchors.len()
        ));
        s
    };
    Ok(Outcome {
        code: 0,
        stdout,
        stderr: String::new(),
    })
}

pub async fn run(args: AnchorsArgs) -> anyhow::Result<()> {
    use std::io::Write;

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let out = evaluate(&args, &cwd);
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(out.stdout.as_bytes());
    let _ = stdout.flush();
    eprint!("{}", out.stderr);
    if out.code != 0 {
        std::process::exit(out.code);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    const SPEC: &str = "docs/superpowers/specs/s.md";
    const A_RS: &str = "fn f() {\n    let x = 1;\n}\n\nfn g() {}\n";

    fn git(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn write(dir: &Path, rel: &str, text: &str) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn commit_all(dir: &Path, msg: &str) {
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "-m", msg]);
    }

    /// A repo with `src/a.rs` and an unanchored spec, both committed.
    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q"]);
        write(dir.path(), "src/a.rs", A_RS);
        write(
            dir.path(),
            SPEC,
            "---\nkind: spec\nstatus: draft\ntitle: S\n---\n\n# S\n",
        );
        commit_all(dir.path(), "init");
        dir
    }

    fn args(doc: &str, anchors: &[&str], reaffirm: bool) -> AnchorsArgs {
        AnchorsArgs {
            doc: PathBuf::from(doc),
            anchors: anchors.iter().map(|s| s.to_string()).collect(),
            reaffirm,
            drop_targets: Vec::new(),
            project: None,
            json: false,
        }
    }

    fn spec_text(dir: &Path) -> String {
        std::fs::read_to_string(dir.join(SPEC)).unwrap()
    }

    #[test]
    fn showing_a_spec_with_no_anchors_teaches_the_command() {
        let dir = repo();
        let out = evaluate(&args(SPEC, &[], false), dir.path());
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(
            out.stdout.contains("no anchors; codescout anchors"),
            "{}",
            out.stdout
        );
    }

    #[test]
    fn showing_an_ended_spec_with_no_anchors_says_it_is_ended_not_how_to_anchor_it() {
        let dir = repo();
        write(
            dir.path(),
            SPEC,
            "---\nstatus: done\n---\n\n# A finished record\n",
        );
        commit_all(dir.path(), "ended");
        let out = evaluate(&args(SPEC, &[], false), dir.path());
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(
            out.stdout.contains("ended (done)") && !out.stdout.contains("--anchor"),
            "{}",
            out.stdout
        );
    }

    #[test]
    fn anchor_writes_the_list_and_prints_the_commit_line() {
        let dir = repo();
        let out = evaluate(&args(SPEC, &["src/a.rs#f"], false), dir.path());
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(spec_text(dir.path()).contains("src/a.rs#f sha256:"));
        assert!(
            out.stdout
                .contains("git add -- docs/superpowers/specs/s.md"),
            "{}",
            out.stdout
        );
    }

    #[test]
    fn a_path_line_target_is_understood_and_said() {
        let dir = repo();
        let out = evaluate(&args(SPEC, &["src/a.rs:2"], false), dir.path());
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(
            out.stdout.contains("understood src/a.rs:2 as src/a.rs#f"),
            "{}",
            out.stdout
        );
        assert!(spec_text(dir.path()).contains("src/a.rs#f sha256:"));
    }

    fn anchored_then_changed() -> tempfile::TempDir {
        let dir = repo();
        let out = evaluate(&args(SPEC, &["src/a.rs#f"], false), dir.path());
        assert_eq!(out.code, 0, "{}", out.stdout);
        commit_all(dir.path(), "anchor");
        write(
            dir.path(),
            "src/a.rs",
            "fn f() {\n    let x = 2;\n}\n\nfn g() {}\n",
        );
        commit_all(dir.path(), "change f");
        dir
    }

    #[test]
    fn show_reports_changed_after_the_symbol_body_changes() {
        let dir = anchored_then_changed();
        let out = evaluate(&args(SPEC, &[], false), dir.path());
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(out.stdout.contains("src/a.rs#f changed"), "{}", out.stdout);
        assert!(out.stdout.contains("live"), "{}", out.stdout);
    }

    #[test]
    fn reaffirm_rehashes_the_held_targets() {
        let dir = anchored_then_changed();
        let out = evaluate(&args(SPEC, &[], true), dir.path());
        assert_eq!(out.code, 0, "{}", out.stdout);
        commit_all(dir.path(), "reaffirm");
        let out = evaluate(&args(SPEC, &[], false), dir.path());
        assert!(out.stdout.contains("src/a.rs#f fresh"), "{}", out.stdout);
    }

    #[test]
    fn reaffirm_on_a_spec_with_no_anchors_is_refused() {
        let dir = repo();
        let out = evaluate(&args(SPEC, &[], true), dir.path());
        assert_eq!(out.code, 2);
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
    }

    #[test]
    fn a_document_outside_scope_is_refused_with_the_box_verb() {
        let dir = repo();
        write(dir.path(), "docs/notes.md", "# n\n");
        commit_all(dir.path(), "notes");
        let out = evaluate(&args("docs/notes.md", &["src/a.rs#f"], false), dir.path());
        assert_eq!(out.code, 2);
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(out.stdout.contains("codescout box <key>"), "{}", out.stdout);
    }

    #[test]
    fn an_uncommitted_target_file_is_refused_by_prepare() {
        let dir = repo();
        write(dir.path(), "src/a.rs", "fn f() {\n    let x = 9;\n}\n");
        let out = evaluate(&args(SPEC, &["src/a.rs#f"], false), dir.path());
        assert_eq!(out.code, 2);
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(!spec_text(dir.path()).contains("anchors:"));
    }

    #[test]
    fn reaffirm_that_would_drop_an_unread_item_is_refused() {
        let dir = anchored_then_changed();
        let text = spec_text(dir.path()).replacen("anchors:\n", "anchors:\n- not an anchor\n", 1);
        write(dir.path(), SPEC, &text);
        commit_all(dir.path(), "a bad item");
        let mut drop = args(SPEC, &[], false);
        drop.drop_targets.push("src/a.rs#f".into());
        for command in [args(SPEC, &[], true), drop] {
            let out = evaluate(&command, dir.path());
            assert_eq!(out.code, 2, "{}", out.stdout);
            assert!(out.stdout.contains("not an anchor"), "{}", out.stdout);
            assert!(out.stdout.contains("do not read"), "{}", out.stdout);
            assert_eq!(spec_text(dir.path()), text, "nothing is written");
        }
    }

    #[test]
    fn a_spec_whose_frontmatter_does_not_parse_is_refused_not_shown_as_unanchored() {
        let dir = repo();
        write(
            dir.path(),
            SPEC,
            "---\nstatus: draft\ntags: foo\n---\n\n# S\n",
        );
        commit_all(dir.path(), "bad frontmatter");
        for a in [args(SPEC, &[], false), args(SPEC, &["src/a.rs#f"], false)] {
            let out = evaluate(&a, dir.path());
            assert_eq!(out.code, 2, "{}", out.stdout);
            assert!(out.stdout.contains("does not parse"), "{}", out.stdout);
            assert!(!out.stdout.contains("BadYaml"), "{}", out.stdout);
        }
    }

    #[test]
    fn a_refusal_in_json_mode_is_json() {
        let dir = repo();
        let mut a = args(SPEC, &["src/a.rs#f"], true);
        a.json = true;
        let out = evaluate(&a, dir.path());
        assert_eq!(out.code, 2);
        let v: serde_json::Value = serde_json::from_str(out.stdout.trim()).expect(&out.stdout);
        assert_eq!(v["done"], false);
        assert!(v["reason"].as_str().unwrap().contains("not both"), "{v}");
    }

    #[test]
    fn the_commit_line_quotes_a_path_with_a_space() {
        let dir = repo();
        let spaced = "docs/superpowers/specs/a b.md";
        write(dir.path(), spaced, "---\nstatus: draft\n---\n\n# S\n");
        commit_all(dir.path(), "spaced");
        let out = evaluate(&args(spaced, &["src/a.rs#f"], false), dir.path());
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(
            out.stdout.contains("git add -- 'docs/superpowers/specs/a b.md' && git commit -m 'docs: anchors of docs/superpowers/specs/a b.md' -- 'docs/superpowers/specs/a b.md'"),
            "{}",
            out.stdout
        );
    }

    #[test]
    fn anchor_and_reaffirm_together_are_refused() {
        let dir = repo();
        let out = evaluate(&args(SPEC, &["src/a.rs#f"], true), dir.path());
        assert_eq!(out.code, 2);
        assert!(out.stdout.contains("not both"), "{}", out.stdout);
    }

    #[test]
    fn reaffirm_does_not_rebind_deleted_top_level_symbol_to_nested_method() {
        let dir = repo();
        write(
            dir.path(),
            "src/a.rs",
            "fn f() {\n    let x = 1;\n}\n\nstruct S;\nimpl S {\n    fn f() {}\n}\n",
        );
        commit_all(dir.path(), "add impl S with method f");
        let out = evaluate(&args(SPEC, &["src/a.rs#f"], false), dir.path());
        assert_eq!(out.code, 0, "{}", out.stdout);
        commit_all(dir.path(), "anchor f");

        // Delete top-level `fn f()`, leaving only `impl S { fn f() }`.
        write(
            dir.path(),
            "src/a.rs",
            "struct S;\nimpl S {\n    fn f() {}\n}\n",
        );
        commit_all(dir.path(), "remove top-level f");
        let before = std::fs::read_to_string(dir.path().join(SPEC)).unwrap();

        let out = evaluate(&args(SPEC, &[], true), dir.path());
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(
            out.stdout.contains("src/a.rs#f") && out.stdout.contains("not found"),
            "reaffirm must not silently rebind to S/f: {}",
            out.stdout
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join(SPEC)).unwrap(),
            before,
            "spec must stay unchanged on refused reaffirm"
        );
    }

    #[test]
    fn bare_iife_anchor_emits_understood_note_in_text_and_json_and_exact_path_does_not() {
        let dir = repo();
        write(
            dir.path(),
            "path/file.js",
            "(() => {\n    function helper() {\n        return 1;\n    }\n})();\n",
        );
        commit_all(dir.path(), "add js iife");

        // Bare `#helper` resolves to `#<function>/helper` and emits `understood` in text mode.
        let out = evaluate(&args(SPEC, &["path/file.js#helper"], false), dir.path());
        assert_eq!(out.code, 0, "{}", out.stdout);
        let want_note = "understood path/file.js#helper as path/file.js#<function>/helper";
        assert!(
            out.stdout.starts_with(&format!("{want_note}\n")),
            "{}",
            out.stdout
        );

        // Same in JSON mode under `notes`.
        let mut json_args = args(SPEC, &["path/file.js#helper"], false);
        json_args.json = true;
        let out = evaluate(&json_args, dir.path());
        assert_eq!(out.code, 0, "{}", out.stdout);
        let v: serde_json::Value = serde_json::from_str(out.stdout.trim()).expect(&out.stdout);
        assert_eq!(v["wrote"], json!(["path/file.js#<function>/helper"]), "{v}");
        assert_eq!(v["notes"], json!([want_note]), "{v}");

        // Exact `#<function>/helper` emits NO `understood` note.
        let out = evaluate(
            &args(SPEC, &["path/file.js#<function>/helper"], false),
            dir.path(),
        );
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(
            !out.stdout.contains("understood "),
            "exact path should not emit understood note: {}",
            out.stdout
        );
    }
}
