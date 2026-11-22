//! The core verbs that write: `codescout box <key> add`.
//!
//! A write goes through the `doc` door ([`DocDoor`]) and runs the box function that the memory route
//! runs too ([`file_entry`]), so both routes file an entry one way. The dispatcher runs a write in
//! the async path of `run` (`src/cli/boxes/mod.rs`); [`add`] takes the project write lock once for
//! every door call of the verb, and refuses a root inside a linked git worktree before it opens
//! anything ([`linked_worktree`]).
//!
//! Input: `--title T`, `--kind K`, `--status S`, `--text <field> <source>` (repeatable, `-` is
//! stdin), `--encoded`, or one JSON object as the first argument or on stdin, with the keys
//! `entry_kind` (or `kind`), `title`, `body`, `status` and `fields` (`doc(create)`'s `extra`). The
//! JSON comes from stdin only when neither a JSON argument nor `--title` is given. The JSON is
//! refused when one of its strings holds a control character an escape decoded to, unless
//! `--encoded`; a `--text` source is raw and not checked ([`crate::cli::text_fields`]).
//!
//! Output: the key of the new entry on one line (`--json`: `{"done", "box", "key", "path"}`). When
//! the readme says `commit: new-entries`, the entry is committed by the step the script verbs use
//! ([`commit_new_entries`]), and what that step did goes to stderr. A refusal is `NOT DONE —
//! <reason>` (and its hint on the lines after it), exit 2, and nothing is written.

use std::io::{Read, Write};
use std::path::Path;

use anyhow::Result;
use serde_json::{json, Map, Value};

use super::commit::commit_new_entries;
use super::door::LibrarianDoor;
use super::run_verb::{commit_reason, conclude, files_in, VerbRun};
use crate::cli::hot_view::{one_line, Outcome};
use crate::cli::text_fields::{
    apply_text, check_stdin_use, find_control_escape, guard_refusal, parse_error_hint, read_source,
    TextArg,
};
use crate::librarian::lifecycle::collection::load_collection;
use crate::memory::intent::boxes::{
    file_entry, linked_worktree, DocDoor, LinkedWorktree, LiveDuplicate, NewBoxEntry,
};
use crate::tools::RecoverableError;

/// A refusal of a write: the reason (one line) and what to do, which may span lines.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Refusal {
    reason: String,
    hint: Option<String>,
}

impl Refusal {
    fn new(reason: impl Into<String>) -> Refusal {
        Refusal {
            reason: reason.into(),
            hint: None,
        }
    }
}

impl From<String> for Refusal {
    fn from(reason: String) -> Refusal {
        Refusal::new(reason)
    }
}

/// `NOT DONE — <reason>`, then the hint on the lines after it; under `--json` one object with
/// `"done": false`, `"not_done"` and `"hint"`. Exit 2. The reason is put on one line, so the first
/// line of stdout holds all of it, as the usage row reads it.
fn refused(json: bool, r: &Refusal) -> Outcome {
    let reason = r
        .reason
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let stdout = if json {
        let mut v = json!({"done": false, "not_done": reason});
        if let Some(hint) = &r.hint {
            v["hint"] = json!(hint);
        }
        format!("{v}\n")
    } else {
        match &r.hint {
            Some(hint) => format!("NOT DONE — {reason}\n{hint}\n"),
            None => format!("NOT DONE — {reason}\n"),
        }
    };
    Outcome { code: 2, stdout }
}

/// The arguments of `add`, before any input is read.
#[derive(Debug, Default, PartialEq, Eq)]
struct AddArgs {
    title: Option<String>,
    kind: Option<String>,
    status: Option<String>,
    texts: Vec<TextArg>,
    encoded: bool,
    /// The first argument that is not a flag, when it starts with `{`.
    json: Option<String>,
}

/// Read the arguments of `add`. A flag given twice, a flag without its value, `--project` (a flag
/// of `box`, which goes before the key) and any other argument are refused.
fn add_args(args: &[String]) -> Result<AddArgs, String> {
    let mut a = AddArgs::default();
    let mut rest: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--title" | "--kind" | "--status" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| format!("`{arg}` needs a value"))?;
                let slot = match arg {
                    "--title" => &mut a.title,
                    "--kind" => &mut a.kind,
                    _ => &mut a.status,
                };
                if slot.is_some() {
                    return Err(format!("`{arg}` is given twice; give it once"));
                }
                *slot = Some(value.clone());
                i += 2;
            }
            "--text" => {
                let (Some(field), Some(source)) = (args.get(i + 1), args.get(i + 2)) else {
                    return Err(
                        "`--text` needs a field and a source: --text FIELD SOURCE (`-` is stdin)"
                            .to_string(),
                    );
                };
                a.texts.push(TextArg {
                    field: field.clone(),
                    source: source.clone(),
                });
                i += 3;
            }
            "--encoded" => {
                a.encoded = true;
                i += 1;
            }
            "--project" => {
                return Err(
                    "--project is not a flag of `add`; give it before the box key: \
                     codescout box --project <dir> <key> add"
                        .to_string(),
                )
            }
            _ => {
                rest.push(arg);
                i += 1;
            }
        }
    }
    if rest
        .first()
        .is_some_and(|r| r.trim_start().starts_with('{'))
    {
        a.json = Some(rest.remove(0).to_string());
    }
    if !rest.is_empty() {
        return Err(format!("unexpected argument(s): {}", rest.join(" ")));
    }
    Ok(a)
}

/// One JSON object from `raw`, which came from `origin` (`"stdin"` or the first argument).
fn parse_object(raw: &str, origin: &str) -> Result<Map<String, Value>, Refusal> {
    let value: Value = serde_json::from_str(raw).map_err(|e| Refusal {
        reason: if origin == "stdin" {
            format!("the input on stdin is not JSON ({e}); send one JSON object")
        } else {
            format!(
                "the first argument starts with `{{` but is not JSON ({e}); give one JSON \
                 object, or send the JSON on stdin"
            )
        },
        hint: parse_error_hint(raw, &e),
    })?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(Refusal::new("the input must be one JSON object")),
    }
}

/// The input object of `add`: the JSON (from the first argument, or from stdin when there is
/// neither a JSON argument nor `--title`), checked for control characters decoded from escapes
/// unless `--encoded`, then the flags, then each `--text` source.
fn input_of(a: &AddArgs, stdin: &mut dyn Read) -> Result<Map<String, Value>, Refusal> {
    let json_on_stdin = a.json.is_none() && a.title.is_none();
    check_stdin_use(json_on_stdin, &a.texts)?;
    let mut obj = match &a.json {
        Some(raw) => parse_object(raw, "argument")?,
        None if json_on_stdin => {
            let raw = read_source("-", stdin)?;
            if raw.trim().is_empty() {
                return Err(Refusal::new(
                    "no entry was given: pass --title T (with --kind K and --text body -), or one \
                     JSON object as the first argument or on stdin",
                ));
            }
            parse_object(&raw, "stdin")?
        }
        None => Map::new(),
    };
    if !a.encoded {
        if let Some(hit) = find_control_escape(&Value::Object(obj.clone())) {
            let (reason, hint) = guard_refusal(&hit);
            return Err(Refusal {
                reason,
                hint: Some(hint),
            });
        }
    }
    for (flag, key, value) in [
        ("--title", "title", &a.title),
        ("--kind", "kind", &a.kind),
        ("--status", "status", &a.status),
    ] {
        let Some(value) = value else { continue };
        let taken = obj.contains_key(key) || (key == "kind" && obj.contains_key("entry_kind"));
        if taken {
            return Err(Refusal::new(format!(
                "`{flag}` and the JSON input both give the {key}; give it once"
            )));
        }
        obj.insert(key.to_string(), json!(value));
    }
    let mut value = Value::Object(obj);
    for text in &a.texts {
        let body = read_source(&text.source, stdin)?;
        apply_text(&mut value, &text.field, body, &text.source)?;
    }
    match value {
        Value::Object(obj) => Ok(obj),
        _ => unreachable!("the input stays an object"),
    }
}

/// The keys an entry object of `add` may hold.
const ENTRY_KEYS: &str = "entry_kind (or kind), title, body, status, fields";

/// The entry `add` files, as its input gave it.
#[derive(Debug, Clone, PartialEq)]
struct AddEntry {
    kind: Option<String>,
    title: String,
    body: String,
    status: Option<String>,
    fields: Option<Value>,
}

/// The entry of `obj`, or the refusal of what breaks the contract of `add`: the texts are those
/// of the `add` verb of `residuals`, where they still apply.
fn entry_of(obj: &Map<String, Value>) -> Result<AddEntry, Refusal> {
    if let Some(other) = obj.keys().find(|k| {
        !matches!(
            k.as_str(),
            "entry_kind" | "kind" | "title" | "body" | "status" | "fields"
        )
    }) {
        return Err(Refusal::new(format!(
            "`{other}` is not a key of an entry; the keys are: {ENTRY_KEYS}"
        )));
    }
    let text = |name: &str| -> Result<Option<String>, Refusal> {
        match obj.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) if !s.trim().is_empty() => Ok(Some(s.clone())),
            Some(_) => Err(Refusal::new(format!(
                "`{name}` is missing or empty; it must be a non-empty string"
            ))),
        }
    };
    let kind = match (text("entry_kind")?, text("kind")?) {
        (Some(a), Some(b)) if a != b => {
            return Err(Refusal::new(format!(
                "`entry_kind` ({a}) and `kind` ({b}) name two kinds; give one"
            )))
        }
        (a, b) => a.or(b),
    };
    let title = text("title")?.ok_or_else(|| {
        Refusal::new("`title` is missing or empty; it must be a non-empty string")
    })?;
    let body = text("body")?
        .ok_or_else(|| Refusal::new("`body` is missing or empty; it must be a non-empty string"))?;
    let status = match obj.get("status") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => return Err(Refusal::new("`status` must be a string when given")),
    };
    let fields = match obj.get("fields") {
        None | Some(Value::Null) => None,
        Some(v @ Value::Object(_)) => Some(v.clone()),
        Some(_) => {
            return Err(Refusal::new(
                "`fields` must be a JSON object such as {\"direction\": \"box\"}",
            ))
        }
    };
    Ok(AddEntry {
        kind,
        title: title.trim().to_string(),
        body,
        status,
        fields,
    })
}

/// The entry `args` and `stdin` describe, or the refusal of the input.
fn parse(args: &[String], stdin: &mut dyn Read) -> Result<AddEntry, Refusal> {
    let a = add_args(args)?;
    entry_of(&input_of(&a, stdin)?)
}

/// The refusal of a box write whose checkout is a linked worktree, naming the main checkout.
fn worktree_refusal(key: &str, wt: &LinkedWorktree) -> Refusal {
    let slash = crate::util::fs::to_forward_slash;
    let (checkout, main) = (slash(&wt.checkout), slash(&wt.main));
    Refusal {
        reason: format!(
            "`codescout box {key} add` writes a box entry, and the checkout {checkout} is a linked \
             worktree of the main checkout {main}: an entry written from a worktree is not \
             reachable from the next call, so box writes are refused here"
        ),
        hint: Some(format!(
            "run it in the main checkout: codescout box --project {main} {key} add …; the reads \
             (list, show, find) work from this worktree"
        )),
    }
}

/// `codescout box <key> add <args>` in the checkout `root`, through the librarian door: refuse a
/// linked worktree, read the input, open the context of `cli::open_ctx`, take the project write
/// lock once for every door call, and file the entry ([`file`]). What the commit step did goes to
/// stderr; `reason` gets the words of a failed commit step for the usage row (a refusal's reason is
/// on the first line of the answer).
pub async fn add(
    root: &Path,
    key: &str,
    args: &[String],
    json: bool,
    stdin: &mut dyn Read,
    reason: &mut String,
) -> Result<Outcome> {
    if let Some(wt) = linked_worktree(root) {
        return Ok(refused(json, &worktree_refusal(key, &wt)));
    }
    let entry = match parse(args, stdin) {
        Ok(entry) => entry,
        Err(r) => return Ok(refused(json, &r)),
    };
    let opts = crate::cli::CommonOpts {
        project: Some(root.to_path_buf()),
        json: false,
        no_color: true,
    };
    let ctx = crate::cli::open_ctx(&opts).await?;
    let _lock = crate::cli::write_lock::take(&ctx, &format!("box {key} add")).await?;
    let door = LibrarianDoor::new(&ctx)?;
    Ok(file(&door, key, &entry, json, &mut std::io::stderr(), reason).await)
}

/// File `entry` in the box `key` through `door` ([`file_entry`]), then commit it when the readme
/// says `commit: new-entries`, saying what the commit step did on `notes`. The exit code is 0, or 1
/// when a commit was attempted and failed (`reason` gets its words), or 2 for a refusal.
async fn file(
    door: &dyn DocDoor,
    key: &str,
    entry: &AddEntry,
    json: bool,
    notes: &mut dyn Write,
    reason: &mut String,
) -> Outcome {
    let root = door.root();
    // Read before the entry is filed, as a script verb's run does: the files of the box folder
    // before (a created file must be new) and its commit rule. A box that cannot be loaded is
    // `file_entry`'s refusal to word.
    let plan = match load_collection(root, key) {
        Ok(loaded) => {
            let schema = loaded
                .tree
                .collections
                .iter()
                .find(|c| c.dir == loaded.dir)
                .map(|node| node.schema.clone());
            match (schema, files_in(root, &loaded.dir)) {
                (Some(schema), Ok(before)) => Some((loaded.dir.clone(), schema, before)),
                (_, Err(e)) => return refused(json, &Refusal::new(one_line(&e))),
                (None, Ok(_)) => None,
            }
        }
        Err(_) => None,
    };
    let new = NewBoxEntry {
        kind: entry.kind.as_deref(),
        title: &entry.title,
        body: &entry.body,
        status: entry.status.as_deref(),
        fields: entry.fields.as_ref(),
    };
    let created = match file_entry(door, key, &new).await {
        Ok(created) => created,
        Err(e) => return refused(json, &refusal_of(e)),
    };
    let abs = created["abs_path"].as_str().unwrap_or_default();
    let rel = Path::new(abs)
        .strip_prefix(root)
        .map(crate::util::fs::to_forward_slash)
        .unwrap_or_else(|_| abs.to_string());
    let entry_key = created["key"].as_str().map_or_else(
        || {
            let name = rel.rsplit('/').next().unwrap_or(&rel);
            name.strip_suffix(".md").unwrap_or(name).to_string()
        },
        str::to_string,
    );
    let code = match plan {
        Some((dir, schema, before)) => {
            let run = VerbRun {
                code: 0,
                created: vec![rel.clone()],
                before,
                stdout_tail: String::new(),
                stderr_tail: String::new(),
            };
            let result = commit_new_entries(root, &dir, &schema, key, "add", &run);
            *reason = commit_reason(&result);
            conclude(result, &run, notes)
        }
        None => 0,
    };
    let stdout = if json {
        format!(
            "{}\n",
            json!({"done": true, "box": key, "key": entry_key, "path": rel})
        )
    } else {
        format!("{entry_key}\n")
    };
    Outcome { code, stdout }
}

/// A refusal of [`file_entry`] as the command line words it: a live duplicate with the remedy of the
/// `add` verb of `residuals`, a refusal of `doc` with its message and hint, any other failure on one
/// line.
fn refusal_of(e: anyhow::Error) -> Refusal {
    if let Some(dup) = e.downcast_ref::<LiveDuplicate>() {
        return Refusal::new(format!(
            "{dup}; do not file it again, update that entry instead"
        ));
    }
    if let Some(r) = e.downcast_ref::<RecoverableError>() {
        return Refusal {
            reason: r.message.clone(),
            hint: r.guidance.as_ref().map(|g| g.text().to_string()),
        };
    }
    Refusal::new(one_line(&e))
}

#[cfg(test)]
mod tests {
    use super::super::tests::Repo;
    use super::*;
    use std::path::PathBuf;
    use std::sync::Mutex;

    /// A door that records each input and answers `create` by writing the entry file, as `doc`
    /// does, with the key `<n>-<title words>`. Every other action is refused.
    struct FakeDoor {
        root: PathBuf,
        calls: Mutex<Vec<Value>>,
    }

    impl FakeDoor {
        fn new(r: &Repo) -> FakeDoor {
            FakeDoor {
                root: std::fs::canonicalize(r.path()).unwrap(),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn calls(&self) -> Vec<Value> {
            self.calls.lock().unwrap().clone()
        }
    }

    #[async_trait::async_trait]
    impl DocDoor for FakeDoor {
        async fn call(&self, input: Value) -> Result<Value> {
            self.calls.lock().unwrap().push(input.clone());
            if input["action"] != "create" {
                anyhow::bail!("the fake door answers create only");
            }
            let n = self.calls.lock().unwrap().len();
            let slug = input["title"]
                .as_str()
                .unwrap()
                .to_lowercase()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join("-");
            let key = format!("2026-11-2{n}-{slug}");
            let collection = input["collection"].as_str().unwrap();
            let rel = format!("docs/trackers/ledgers/{collection}/{key}.md");
            let abs = self.root.join(&rel);
            std::fs::write(
                &abs,
                format!(
                    "---\nentry_kind: {}\ntitle: {}\nstatus: open\nstatus_since: 2026-11-22\ncreated: 2026-11-22\n---\n{}",
                    input["kind"].as_str().unwrap(),
                    serde_json::to_string(&input["title"]).unwrap(),
                    input["body"].as_str().unwrap()
                ),
            )
            .unwrap();
            Ok(json!({
                "id": "x",
                "abs_path": crate::util::fs::to_forward_slash(&abs),
                "key": key,
                "collection": collection,
            }))
        }

        fn root(&self) -> &Path {
            &self.root
        }
    }

    /// The box `k` with the entry kinds `kinds`, the statuses `open`, `blocked` and `done`
    /// (terminal), and `commit: new-entries` when `commit`.
    fn box_k(kinds: &[&str], commit: bool) -> Repo {
        let r = Repo::new();
        r.write(
            "docs/trackers/ledgers/k/readme.md",
            &format!(
                "---\ntitle: K\nentry_kinds: [{}]\nstatuses: {{open: open, blocked: blocked, done: terminal}}\ninitial_status: open\n{}---\nThe readme body.\n",
                kinds.join(", "),
                if commit { "commit: new-entries\n" } else { "" }
            ),
        );
        r
    }

    /// An entry of the box `k` of the kind `finding`.
    fn entry(r: &Repo, name: &str, title: &str, status: &str, archived: bool) {
        let sub = if archived { "archive/" } else { "" };
        r.write(
            &format!("docs/trackers/ledgers/k/{sub}{name}.md"),
            &format!(
                "---\nentry_kind: finding\ntitle: {}\nstatus: {status}\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\nBody.\n",
                serde_json::to_string(title).unwrap()
            ),
        );
    }

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }

    /// `add` through `door` with `args` and `stdin`, as [`add`] runs it after the context is open;
    /// the commit step's words are returned beside the outcome.
    async fn add_through(
        door: &FakeDoor,
        args: &[&str],
        stdin: &str,
        json: bool,
    ) -> (Outcome, String) {
        let mut notes = Vec::new();
        let mut reason = String::new();
        let out = match parse(&strings(args), &mut stdin.as_bytes()) {
            Ok(entry) => file(door, "k", &entry, json, &mut notes, &mut reason).await,
            Err(r) => refused(json, &r),
        };
        (out, String::from_utf8(notes).unwrap())
    }

    #[tokio::test]
    async fn add_files_one_entry_and_prints_its_key() {
        let r = box_k(&["finding", "question"], false);
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(
            &door,
            &[
                "--title",
                "Cache policy",
                "--kind",
                "finding",
                "--text",
                "body",
                "-",
            ],
            "b\n",
            false,
        )
        .await;
        assert_eq!(
            door.calls(),
            vec![
                json!({"action": "create", "collection": "k", "kind": "finding", "title": "Cache policy", "body": "b\n"})
            ]
        );
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(out.stdout, "2026-11-21-cache-policy\n");
        // `--json` is one object with the key and the repo-relative path.
        let (out, _) = add_through(
            &door,
            &[
                "--title", "Other", "--kind", "finding", "--text", "body", "-",
            ],
            "raw\ttab\r\n",
            true,
        )
        .await;
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["key"], "2026-11-22-other", "{v}");
        assert_eq!(
            v["path"], "docs/trackers/ledgers/k/2026-11-22-other.md",
            "{v}"
        );
        // A `--text` source is raw: its tab and CR reach the door as they are.
        assert_eq!(door.calls()[1]["body"], "raw\ttab\r\n");
    }

    #[tokio::test]
    async fn add_takes_the_json_that_the_residuals_add_script_takes() {
        let r = box_k(&["residual", "finding"], false);
        let payload = r#"{"entry_kind":"residual","title":"T","body":"b","status":"open","fields":{"direction":"box"}}"#;
        let want = json!({
            "action": "create", "collection": "k", "kind": "residual", "title": "T", "body": "b",
            "status": "open", "extra": {"direction": "box"},
        });
        // As the first argument.
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(&door, &[payload], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(door.calls(), vec![want.clone()]);
        // On stdin, as `codescout box residuals add < entry.json` sends it.
        let r = box_k(&["residual", "finding"], false);
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(&door, &[], payload, false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(door.calls(), vec![want]);
        // The head as the argument and the body raw from stdin, as `residuals add` documents it.
        let r = box_k(&["residual", "finding"], false);
        let door = FakeDoor::new(&r);
        let head = r#"{"entry_kind": "residual", "title": "T"}"#;
        let (out, _) =
            add_through(&door, &[head, "--text", "body", "-"], "C:\\temp\n", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(door.calls()[0]["body"], "C:\\temp\n");
        // The refusal texts of `residuals add` where they apply; nothing reaches the door.
        for (args, stdin, starts) in [
            (vec!["not json"], "", "unexpected argument(s): not json"),
            (vec![], "not json", "the input on stdin is not JSON"),
            (vec![], "[1]", "the input must be one JSON object"),
            (
                vec![r#"{"title": " ", "body": "b"}"#],
                "",
                "`title` is missing or empty",
            ),
            (
                vec![r#"{"title": "t", "body": 3}"#],
                "",
                "`body` is missing or empty",
            ),
            (
                vec![r#"{"title": "t", "body": "b", "fields": []}"#],
                "",
                "`fields` must be a JSON object",
            ),
            (
                vec![r#"{"title": "t", "body": "b", "status": 5}"#],
                "",
                "`status` must be a string when given",
            ),
            (
                vec![payload, "--encode"],
                "",
                "unexpected argument(s): --encode",
            ),
        ] {
            let door = FakeDoor::new(&r);
            let (out, _) = add_through(&door, &args, stdin, false).await;
            assert_eq!(out.code, 2, "{args:?}: {out:?}");
            assert!(
                out.stdout.starts_with(&format!("NOT DONE — {starts}")),
                "{args:?}: {out:?}"
            );
            assert!(door.calls().is_empty(), "{args:?}: nothing is filed");
        }
    }

    #[tokio::test]
    async fn add_refuses_a_live_entry_with_the_same_normalised_title_and_names_it() {
        let r = box_k(&["finding"], false);
        entry(
            &r,
            "2026-11-01-cache-policy",
            "Cache policy!",
            "open",
            false,
        );
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(
            &door,
            &["--title", "  cache   POLICY", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert!(door.calls().is_empty(), "no door call: {:?}", door.calls());
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .starts_with("NOT DONE — a live entry already has this title: "),
            "{out:?}"
        );
        assert!(
            out.stdout
                .contains("/docs/trackers/ledgers/k/2026-11-01-cache-policy.md (`Cache policy!`)"),
            "the refusal names the entry: {out:?}"
        );
    }

    #[tokio::test]
    async fn add_files_a_title_that_only_an_archived_or_terminal_entry_has() {
        let r = box_k(&["finding"], false);
        entry(&r, "2026-11-01-cache-policy", "Cache policy", "done", false);
        entry(&r, "2026-10-01-cache-policy", "Cache policy", "open", true);
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(
            &door,
            &["--title", "Cache policy", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(
            door.calls().len(),
            1,
            "the entry is filed: {:?}",
            door.calls()
        );
    }

    #[tokio::test]
    async fn add_without_a_kind_in_a_box_with_two_kinds_lists_them() {
        let r = box_k(&["finding", "question"], false);
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(
            &door,
            &["--title", "T", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.starts_with(
                "NOT DONE — no entry kind was given, and box `k` declares 2 entry kinds: finding, question\n"
            ),
            "{out:?}"
        );
        assert!(door.calls().is_empty());
    }

    #[tokio::test]
    async fn add_without_a_kind_in_a_box_with_one_kind_uses_it() {
        let r = box_k(&["finding"], false);
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(
            &door,
            &["--title", "T", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(door.calls()[0]["kind"], "finding");
    }

    #[tokio::test]
    async fn add_refuses_a_control_character_in_a_text_source_and_writes_nothing() {
        let r = box_k(&["finding"], false);
        // A JSON object whose body holds `\t` from `C:\temp` written by hand, as the first argument
        // and on stdin: the guard of `text_fields` refuses it and names the `--text` form.
        let mis_escaped = r#"{"title": "t", "body": "see C:\temp\new"}"#;
        for (args, stdin) in [(vec![mis_escaped], ""), (vec![], mis_escaped)] {
            let door = FakeDoor::new(&r);
            let (out, _) = add_through(&door, &args, stdin, false).await;
            assert_eq!(out.code, 2, "{out:?}");
            assert!(
                out.stdout.starts_with("NOT DONE — `/body` holds a \\t"),
                "{out:?}"
            );
            assert!(out.stdout.contains("--text body -"), "{out:?}");
            assert!(door.calls().is_empty());
        }
        // `--encoded` says a program wrote it: the tab goes through.
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(&door, &[mis_escaped, "--encoded"], "", false).await;
        assert_eq!(out.code, 0, "{out:?}");
        // A `--text` source that is not UTF-8 is refused by the grammar, and nothing is written.
        let bad = r.path().join("bad.txt");
        std::fs::write(&bad, b"ok \xff\xfe").unwrap();
        let door = FakeDoor::new(&r);
        let (out, _) = add_through(
            &door,
            &["--title", "U", "--text", "body", bad.to_str().unwrap()],
            "",
            false,
        )
        .await;
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("is not valid UTF-8"), "{out:?}");
        assert!(door.calls().is_empty());
        assert!(!r
            .path()
            .join("docs/trackers/ledgers/k/2026-11-21-u.md")
            .exists());
    }

    /// `git <args>` in `dir`, with the variables that redirect git removed and an identity.
    fn git(dir: &Path, args: &[&str]) -> String {
        let mut cmd = std::process::Command::new("git");
        cmd.args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .arg("-C")
            .arg(dir)
            .args(args);
        for var in crate::util::git_env::GIT_REDIRECTING_ENV {
            cmd.env_remove(var);
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "git {args:?}: {:?}", out.stderr);
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// The repository of `r` with its files committed, a local identity, no signing and a hooks
    /// folder of its own, so the commit step reads no machine configuration.
    fn committed(r: &Repo) {
        let root = r.path();
        for (k, v) in [
            ("user.name", "t"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            git(root, &["config", k, v]);
        }
        let hooks = root.join(".git/no-hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        git(root, &["config", "core.hooksPath", hooks.to_str().unwrap()]);
        git(root, &["add", "-A"]);
        git(root, &["commit", "-q", "-m", "first"]);
    }

    #[tokio::test]
    async fn add_in_a_linked_worktree_is_refused_naming_the_main_checkout() {
        let r = box_k(&["finding"], false);
        committed(&r);
        let wt = r.path().join("wt");
        git(r.path(), &["worktree", "add", "-q", wt.to_str().unwrap()]);
        let main = crate::util::fs::to_forward_slash(&std::fs::canonicalize(r.path()).unwrap());
        let mut reason = String::new();
        let out = add(
            &wt,
            "k",
            &strings(&["--title", "T", "--text", "body", "-"]),
            false,
            &mut "b\n".as_bytes(),
            &mut reason,
        )
        .await
        .unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(
            out.stdout
                .contains(&format!("linked worktree of the main checkout {main}:")),
            "{out:?}"
        );
        assert!(
            out.stdout
                .contains(&format!("codescout box --project {main} k add")),
            "the remedy names the main checkout: {out:?}"
        );
        let entries = std::fs::read_dir(wt.join("docs/trackers/ledgers/k"))
            .unwrap()
            .count();
        assert_eq!(
            entries, 1,
            "only the readme: nothing was written in the worktree"
        );
    }

    #[tokio::test]
    async fn add_commits_the_new_entry_when_the_readme_says_commit_new_entries_and_only_then() {
        // With `commit: new-entries`: one commit on top of HEAD that holds the new entry alone.
        let r = box_k(&["finding"], true);
        committed(&r);
        r.write("unrelated.txt", "a peer's dirty file\n");
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &["--title", "Cache policy", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?} {notes}");
        assert_eq!(git(r.path(), &["rev-parse", "HEAD~1"]), head, "{notes}");
        let files = git(r.path(), &["show", "--name-only", "--format=", "HEAD"]);
        assert_eq!(files, "docs/trackers/ledgers/k/2026-11-21-cache-policy.md");
        assert_eq!(
            git(r.path(), &["log", "-1", "--format=%s"]),
            "docs(trackers): k: add filed 1 entry"
        );
        assert!(notes.starts_with("committed "), "{notes}");

        // Without it: the entry stays in the working tree, HEAD does not move, and stderr says why.
        let r = box_k(&["finding"], false);
        committed(&r);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let door = FakeDoor::new(&r);
        let (out, notes) = add_through(
            &door,
            &["--title", "Cache policy", "--text", "body", "-"],
            "b\n",
            false,
        )
        .await;
        assert_eq!(out.code, 0, "{out:?}");
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head);
        assert!(
            notes.starts_with("not committed: the box's readme does not say commit: new-entries\n"),
            "{notes}"
        );
        assert!(r
            .path()
            .join("docs/trackers/ledgers/k/2026-11-21-cache-policy.md")
            .is_file());
    }
}
