//! `codescout box new`: make a box from a template, or list the templates.
//!
//! Without arguments it lists the templates ([`list`]): the built-in ones and the files of
//! `.codescout/templates/`, and each file that is not a template with the reason.

use std::path::Path;

use serde_json::{json, Value};

use super::core::RESERVED_KEYS;
use super::templates::{self, Lifetime, Origin, Template, TEMPLATES_DIR};
use super::{not_done, wants_json, BoxArgs};
use crate::cli::hot_view::Outcome;
use crate::librarian::identity::key_space::KEY_SPACE_FILE_REL;
use crate::librarian::lifecycle::layout::TRACKERS_DIR;
use crate::librarian::lifecycle::schema::KEY_TEMPLATE;

/// The usage of `codescout box new`, the answer of every spelling of its help.
pub const NEW_USAGE: &str = concat!(
    "codescout box new                                       the templates\n",
    "codescout box new <template> <key> --title \"<title>\"    make a box from a template\n",
    "  [--owner \"<who>\"]        the owner line of the readme\n",
    "  [--exit-when \"<text>\"]   a stream's end condition, in place of the template's\n",
    "  [--json]                 one JSON object\n",
    "A --project <dir> goes before the template name: codescout box new --project <dir> <template> ...\n",
    "A template is built in, or a file .codescout/templates/<name>.md of the repository.\n",
    "A -h or --help after new asks for this help, also when it stands where a value would.\n",
    "A singleton template of a repository needs .codescout/templates under exclude in .codescout/key-space.toml.\n",
);

/// The templates, as text or as one JSON object. Always shown (exit 0): a file that is not a
/// template is named with its reason (`broken:` in text, `"broken"` in JSON) and stops nothing.
pub fn list(root: &Path, json: bool) -> Outcome {
    let loaded = templates::load(root);
    let stdout = if json {
        let list: Vec<_> = loaded
            .templates
            .iter()
            .map(|t| {
                serde_json::json!({
                    "name": t.name,
                    "lifetime": t.lifetime.name(),
                    "singleton": t.singleton,
                    "summary": t.summary,
                    "origin": origin_name(t.origin),
                })
            })
            .collect();
        let broken: Vec<_> = loaded
            .broken
            .iter()
            .map(|(file, reason)| serde_json::json!({"file": file, "reason": reason}))
            .collect();
        format!(
            "{}\n",
            serde_json::json!({"shown": true, "templates": list, "broken": broken})
        )
    } else {
        // The lifetime column also says where a template comes from and whether it is a singleton.
        let cells: Vec<String> = loaded
            .templates
            .iter()
            .map(|t| {
                let mut cell = t.lifetime.name().to_string();
                if t.origin == Origin::Repo {
                    cell.push_str(" (repo)");
                }
                if t.singleton {
                    cell.push_str(" one per repository");
                }
                cell
            })
            .collect();
        let name_w = loaded
            .templates
            .iter()
            .map(|t| t.name.len())
            .max()
            .unwrap_or(0);
        let cell_w = cells.iter().map(String::len).max().unwrap_or(0);
        let mut out =
            String::from("templates   (codescout box new <template> <key> --title \"<title>\")\n");
        for (t, cell) in loaded.templates.iter().zip(&cells) {
            out.push_str(&format!(
                "  {:<name_w$}   {cell:<cell_w$}   {}\n",
                t.name, t.summary
            ));
        }
        for (file, reason) in &loaded.broken {
            out.push_str(&format!("broken: {file}: {reason}\n"));
        }
        out
    };
    Outcome { code: 0, stdout }
}

fn origin_name(origin: Origin) -> &'static str {
    match origin {
        Origin::Builtin => "builtin",
        Origin::Repo => "repo",
    }
}
/// What `codescout box new <template> …` takes after the template name.
#[derive(Debug, PartialEq)]
pub struct NewArgs {
    pub key: Option<String>,
    pub title: String,
    pub owner: Option<String>,
    pub exit_when: Option<String>,
}

/// The arguments after the template name. The first argument that is not a flag is the key.
/// `--title` is required; `--owner` and `--exit-when` take a value; `--json` is the call's own and
/// is dropped here. An unknown flag, a flag with no value, a flag given twice and a second
/// positional argument are each an `Err` that names the flags.
pub fn parse_args(args: &[String]) -> Result<NewArgs, String> {
    const FLAGS: &str = "the flags are --title (required), --owner, --exit-when and --json";
    let mut key: Option<String> = None;
    let mut title: Option<String> = None;
    let mut owner: Option<String> = None;
    let mut exit_when: Option<String> = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let slot = match arg.as_str() {
            "--json" => continue,
            "--title" => &mut title,
            "--owner" => &mut owner,
            "--exit-when" => &mut exit_when,
            "--project" => {
                return Err(format!(
                    "--project is not a flag of the template's arguments; give it before the template name: codescout box new --project <dir> <template> <key> --title \"<title>\"; {FLAGS}"
                ));
            }
            flag if flag.starts_with('-') && flag.len() > 1 => {
                return Err(format!("unknown flag {flag}; {FLAGS}"));
            }
            positional => {
                if let Some(first) = &key {
                    return Err(format!(
                        "a second key {positional:?} after {first:?}; a box has one key, and {FLAGS}"
                    ));
                }
                key = Some(positional.to_string());
                continue;
            }
        };
        let value = it
            .next()
            .filter(|v| !matches!(v.as_str(), "--title" | "--owner" | "--exit-when" | "--json"))
            .ok_or_else(|| format!("{arg} needs a value; {FLAGS}"))?;
        if slot.replace(value.clone()).is_some() {
            return Err(format!("{arg} is given twice; {FLAGS}"));
        }
    }
    let title = title.ok_or_else(|| format!("--title is required; {FLAGS}"))?;
    Ok(NewArgs {
        key,
        title,
        owner,
        exit_when,
    })
}

/// The argument object of `doc(action="create", kind="collection")` for this template and these
/// arguments, with the key of the new box.
pub fn door_input(t: &Template, a: &NewArgs) -> Result<(String, Value), String> {
    let Some(lifecycle) = t.lifetime.lifecycle() else {
        return Err("a scratch box is not made with new; give a template whose lifetime is stream or ledger (codescout box new lists them)".into());
    };
    let key = match (t.singleton, a.key.as_deref()) {
        (true, None) => t.name.clone(),
        (true, Some(k)) if k == t.name => t.name.clone(),
        (true, Some(k)) => {
            return Err(format!(
            "the template {name} makes one box, with the key {name}; {k:?} is not it (give no key)",
            name = t.name
        ))
        }
        (false, Some(k)) => k.to_string(),
        (false, None) => {
            return Err(format!(
            "the template {name} needs a key: codescout box new {name} <key> --title \"<title>\"",
            name = t.name
        ))
        }
    };
    if RESERVED_KEYS.contains(&key.as_str()) {
        return Err(format!(
            "the key {key:?} is reserved ({}); give another key",
            RESERVED_KEYS.join(", ")
        ));
    }
    if a.exit_when.is_some() && t.lifetime == Lifetime::Ledger {
        return Err("a ledger has no end condition: --exit-when belongs to a stream; drop --exit-when, or give a stream template".into());
    }
    let mut extra = t.extra.clone();
    extra.insert(KEY_TEMPLATE.to_string(), json!(t.name));
    if let Some(owner) = &a.owner {
        extra.insert("owner".to_string(), json!(owner));
    }
    if let Some(exit_when) = &a.exit_when {
        extra.insert("exit_when".to_string(), json!(exit_when));
    }
    let rel_path = format!("{TRACKERS_DIR}/{}/{key}/readme.md", lifecycle.dir_name());
    // `str::replace` reads the template body once: a `{title}` inside the title stays as typed.
    // The title is trimmed once, so `title:` and the heading of the body read the same.
    let title = a.title.trim();
    let body = t.body.replace("{title}", title);
    let input = json!({
        "action": "create",
        "kind": "collection",
        "rel_path": rel_path,
        "title": title,
        "extra": extra,
        "body": body,
    });
    Ok((key, input))
}

/// Make the box `args` names, through the `doc` door.
pub async fn create(args: &BoxArgs, cwd: &Path) -> Outcome {
    let json = wants_json(args);
    match make(args, cwd, json).await {
        Ok(done) => done,
        Err(reason) => {
            let reason = on_one_line(&reason);
            let mut out = not_done(json, &reason);
            // The door counts a template file as a document with a key, unless the repository
            // lists the folder in its key-space file: say so, one line under the refusal.
            if names_a_template_file(&reason) {
                out.stdout = if json {
                    let v = json!({"done": false, "not_done": reason, "hint": KEY_SPACE_HINT});
                    format!("{v}\n")
                } else {
                    format!("{}{KEY_SPACE_HINT}\n", out.stdout)
                };
            }
            out
        }
    }
}

/// The remedy of a key that a template file already holds. The key gate reads the key-space file
/// from the index and `HEAD`, so the file goes into the same commit as the box.
const KEY_SPACE_HINT: &str = "list .codescout/templates under exclude in .codescout/key-space.toml: a template file is not a document, and commit that file together with the new box";

/// Whether `reason` names a file of the repository's template folder: a word of it that STARTS
/// with `.codescout/templates/` (a word ends at a space, a quote, a comma or a bracket), so
/// `foo/.codescout/templates/x.md` is another file.
fn names_a_template_file(reason: &str) -> bool {
    let prefix = format!("{TEMPLATES_DIR}/");
    reason
        .split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';' | '(' | ')'))
        .any(|word| word.starts_with(&prefix))
}

/// Whether the key-space file is untracked or differs from `HEAD` (`git status --porcelain` names
/// it). A git that fails, or a file that is not there, is clean: the make never fails on it.
fn key_space_uncommitted(root: &Path) -> bool {
    let mut git = std::process::Command::new("git");
    // `--no-optional-locks`: the checkout's index is shared with peer sessions, and a status that
    // refreshes it would take its lock (as `open.rs::git_command` does).
    git.arg("--no-optional-locks").arg("-C").arg(root).args([
        "status",
        "--porcelain",
        "--",
        KEY_SPACE_FILE_REL,
    ]);
    for var in crate::util::git_env::GIT_REDIRECTING_ENV {
        git.env_remove(var);
    }
    git.output()
        .ok()
        .filter(|out| out.status.success())
        .is_some_and(|out| !out.stdout.iter().all(u8::is_ascii_whitespace))
}

/// `text` with each line break turned into a space: a refusal is one line.
fn on_one_line(text: &str) -> String {
    text.split(['\n', '\r'])
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The make itself. `Err` is the reason of a refusal, before or after the door.
async fn make(args: &BoxArgs, cwd: &Path, json: bool) -> Result<Outcome, String> {
    let root = super::project_root(args, cwd).map_err(|e| format!("{e:#}"))?;
    let name = args.verb.as_deref().ok_or("`new` needs a template name")?;
    let loaded = templates::load(&root);
    if let Some((file, reason)) = loaded
        .broken
        .iter()
        .find(|(f, _)| f == &format!("{name}.md"))
    {
        return Err(format!("the template {name} is broken ({file}): {reason}; fix or delete that file in the templates folder of the repository"));
    }
    let template = loaded
        .templates
        .iter()
        .find(|t| t.name == name)
        .ok_or_else(|| {
            let names: Vec<&str> = loaded.templates.iter().map(|t| t.name.as_str()).collect();
            format!(
                "no template named {name:?}; the templates are: {}",
                names.join(", ")
            )
        })?;
    let new_args = parse_args(&args.args)?;
    let (key, input) = door_input(template, &new_args)?;
    let rel_path = input["rel_path"].as_str().unwrap_or_default().to_string();
    let opts = crate::cli::CommonOpts {
        project: Some(root.clone()),
        json: false,
        no_color: true,
    };
    let ctx = crate::cli::open_ctx(&opts)
        .await
        .map_err(|e| format!("{e:#}"))?;
    let answer = crate::cli::call::call_tool(
        &ctx,
        "doc",
        &input.to_string(),
        &[],
        false,
        &mut std::io::empty(),
    )
    .await;
    if answer.code != 0 {
        let error = serde_json::from_str::<Value>(&answer.stdout)
            .ok()
            .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_string))
            .unwrap_or(answer.stdout);
        return Err(error);
    }
    // The key gate reads the key-space file from the index, so a change of it that is not
    // committed yet goes into the commit of the box.
    let also_commit: Vec<&str> = if key_space_uncommitted(&root) {
        vec![KEY_SPACE_FILE_REL]
    } else {
        Vec::new()
    };
    // The paths are relative to the git root, and git reads a pathspec from the directory it runs
    // in: from any other directory (a subfolder, or `--project` at another repository) the lines
    // carry `git -C <root>`.
    let from_root = std::fs::canonicalize(cwd).is_ok_and(|c| c == root);
    let stdout = if json {
        let mut v = json!({"done": true, "key": key, "rel_path": rel_path, "template": name});
        if !also_commit.is_empty() {
            v["also_commit"] = json!(also_commit);
        }
        if !from_root {
            v["root"] = json!(root.to_string_lossy());
        }
        format!("{v}\n")
    } else {
        let paths = std::iter::once(rel_path.as_str())
            .chain(also_commit.iter().copied())
            .collect::<Vec<_>>()
            .join(" ");
        let git = if from_root {
            "git".to_string()
        } else {
            let shown = root.to_string_lossy();
            let quoted =
                crate::util::text::shell_quote(&shown).unwrap_or_else(|| format!("{shown:?}"));
            format!("git -C {quoted}")
        };
        format!(
            concat!(
                "created {rel} from template {name}\n",
                "open it:    codescout box {key}\n",
                "commit it:  {git} add {paths}\n",
                "            {git} commit -m \"docs(trackers): the box {key}, made from the template {name}\" -- {paths}\n",
            ),
            rel = rel_path,
            name = name,
            key = key,
            paths = paths,
            git = git,
        )
    };
    Ok(Outcome { code: 0, stdout })
}
#[cfg(test)]
mod tests {
    use super::*;

    fn a(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }
    fn worklog() -> Template {
        templates::builtin().remove(0)
    }
    fn args_of(key: Option<&str>, title: &str) -> NewArgs {
        NewArgs {
            key: key.map(str::to_string),
            title: title.into(),
            owner: None,
            exit_when: None,
        }
    }

    #[test]
    fn parse_args_takes_a_key_and_the_flags_and_refuses_the_rest() {
        assert_eq!(
            parse_args(&a(&["my-stream", "--title", "My stream", "--owner", "me"])).unwrap(),
            NewArgs {
                key: Some("my-stream".into()),
                title: "My stream".into(),
                owner: Some("me".into()),
                exit_when: None
            }
        );
        assert_eq!(parse_args(&a(&["--title", "T"])).unwrap().key, None);
        assert_eq!(
            parse_args(&a(&["k", "--title", "T", "--json"]))
                .unwrap()
                .key
                .as_deref(),
            Some("k")
        );
        assert_eq!(
            parse_args(&a(&["--exit-when", "never", "--title", "T", "k"]))
                .unwrap()
                .exit_when
                .as_deref(),
            Some("never")
        );
        for bad in [
            &["k"][..],
            &["k", "--title"][..],
            &["k", "--title", "T", "--colour", "red"][..],
            &["k", "second", "--title", "T"][..],
            &["k", "--title", "T", "--title", "U"][..],
            &["k", "--title", "--owner", "me"][..],
        ] {
            let err = parse_args(&a(bad)).unwrap_err();
            assert!(err.contains("--title"), "{bad:?}: {err}");
        }
    }

    #[test]
    fn door_input_builds_the_create_call_of_a_stream() {
        let args = NewArgs {
            key: Some("my-stream".into()),
            title: "My stream".into(),
            owner: Some("me".into()),
            exit_when: None,
        };
        let (key, v) = door_input(&worklog(), &args).unwrap();
        assert_eq!(key, "my-stream");
        assert_eq!(v["action"], "create");
        assert_eq!(v["kind"], "collection");
        assert_eq!(v["rel_path"], "docs/trackers/streams/my-stream/readme.md");
        assert_eq!(v["title"], "My stream");
        assert_eq!(v["extra"]["template"], "worklog");
        assert_eq!(v["extra"]["owner"], "me");
        assert_eq!(v["extra"]["exit_when"], "every entry is terminal");
        assert!(v["extra"].get("lifetime").is_none() && v["extra"].get("summary").is_none());
        assert!(v["body"].as_str().unwrap().starts_with("# My stream\n"));
    }

    #[test]
    fn exit_when_of_the_call_replaces_the_one_of_the_template() {
        let args = NewArgs {
            exit_when: Some("the quarter ends".into()),
            ..args_of(Some("k"), "T")
        };
        let (_, v) = door_input(&worklog(), &args).unwrap();
        assert_eq!(v["extra"]["exit_when"], "the quarter ends");
    }

    #[test]
    fn the_title_is_put_in_once_and_never_expanded_again() {
        let title = "A {title} of \"quotes\" and $HOME";
        let (_, v) = door_input(&worklog(), &args_of(Some("k"), title)).unwrap();
        assert!(v["body"]
            .as_str()
            .unwrap()
            .starts_with(&format!("# {title}\n")));
        assert_eq!(v["title"], title);
    }

    #[test]
    fn the_title_is_trimmed_once_for_the_header_and_the_body() {
        let (_, v) = door_input(&worklog(), &args_of(Some("k"), "  T \t")).unwrap();
        assert_eq!(v["title"], "T");
        assert!(v["body"].as_str().unwrap().starts_with("# T\n"));
    }

    #[test]
    fn the_hint_names_only_a_holder_that_starts_with_the_template_folder() {
        let door = |holders: &str| {
            format!(
                "the new collection docs/trackers/ledgers/notes/readme.md has the key \"notes\", \
                 which {holders} already has (keys are repository-wide); give the collection another folder name"
            )
        };
        assert!(names_a_template_file(&door(
            ".codescout/templates/notes.md"
        )));
        assert!(names_a_template_file(&door(
            "docs/notes.md, .codescout/templates/notes.md"
        )));
        assert!(names_a_template_file(&door(
            "\".codescout/templates/notes.md\""
        )));
        assert!(!names_a_template_file(&door(
            "foo/.codescout/templates/notes.md"
        )));
        assert!(!names_a_template_file(&door("docs/notes.md")));
        assert!(!names_a_template_file(
            "the key is in the .codescout/templates folder"
        ));
    }

    /// Every refusal of `door_input` and `parse_args` is one line with a `; <what to do>` part.
    #[test]
    fn each_refusal_has_a_remedy_after_a_semicolon() {
        let mut scratch = worklog();
        scratch.lifetime = Lifetime::Scratch;
        let mut ledger = worklog();
        ledger.lifetime = Lifetime::Ledger;
        let mut single = worklog();
        single.singleton = true;
        for (what, err) in [
            ("scratch", door_input(&scratch, &args_of(Some("k"), "T"))),
            (
                "exit-when",
                door_input(
                    &ledger,
                    &NewArgs {
                        exit_when: Some("x".into()),
                        ..args_of(Some("k"), "T")
                    },
                ),
            ),
            (
                "reserved",
                door_input(&worklog(), &args_of(Some("new"), "T")),
            ),
            (
                "singleton",
                door_input(&single, &args_of(Some("other"), "T")),
            ),
        ] {
            let err = err.unwrap_err();
            assert!(err.contains("; ") && !err.contains('\n'), "{what}: {err}");
        }
        for bad in [&["k"][..], &["k", "--title"], &["k", "--colour", "x"]] {
            let err = parse_args(&a(bad)).unwrap_err();
            assert!(err.contains("; ") && !err.contains('\n'), "{bad:?}: {err}");
        }
    }

    #[test]
    fn project_in_the_arguments_of_the_template_says_where_it_goes() {
        let err = parse_args(&a(&["x", "--title", "T", "--project", "d"])).unwrap_err();
        assert!(
            err.contains("--project") && err.contains("before the template name"),
            "{err}"
        );
        assert!(NEW_USAGE.contains("--project <dir> goes before the template name"));
    }

    #[test]
    fn door_input_refuses_what_only_new_can_know() {
        let stream = worklog();
        let no_key = args_of(None, "T");
        assert!(door_input(&stream, &no_key).unwrap_err().contains("key"));
        for reserved in ["new", "help", "scratch"] {
            let err = door_input(&stream, &args_of(Some(reserved), "T")).unwrap_err();
            assert!(err.contains(reserved), "{reserved}: {err}");
        }
        let mut ledger = worklog();
        ledger.name = "notes".into();
        ledger.lifetime = Lifetime::Ledger;
        ledger.singleton = true;
        ledger.extra.remove("exit_when");
        assert_eq!(door_input(&ledger, &no_key).unwrap().0, "notes");
        assert_eq!(
            door_input(&ledger, &args_of(Some("notes"), "T")).unwrap().0,
            "notes"
        );
        let other = args_of(Some("other"), "T");
        assert!(door_input(&ledger, &other).unwrap_err().contains("notes"));
        let with_exit = NewArgs {
            exit_when: Some("x".into()),
            ..args_of(None, "T")
        };
        assert!(door_input(&ledger, &with_exit)
            .unwrap_err()
            .contains("ledger"));
        let mut scratch = worklog();
        scratch.lifetime = Lifetime::Scratch;
        assert!(door_input(&scratch, &other)
            .unwrap_err()
            .contains("scratch"));
    }
}
