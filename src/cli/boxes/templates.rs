//! Box templates: the file format and where templates come from.
//!
//! A template is one Markdown file. Its frontmatter holds the header keys `lifetime`,
//! `singleton` and `summary`, then the schema keys of a collection readme; its body is the
//! readme body, which may hold `{title}`. The binary ships `issues`, `runtime` and `worklog`; a repository adds its own
//! as `.codescout/templates/<name>.md`, and a repository file replaces a built-in one of the
//! same name. The name of a template is the file stem and is a key.
//!
//! A template is checked when it is read: [`parse`] renders it as a readme and reads the schema
//! back, so a template that parses is one `box new` can write.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use crate::librarian::frontmatter::{self, Frontmatter};
use crate::librarian::identity::key::Key;
use crate::librarian::lifecycle::collection::collection_readme;
use crate::librarian::lifecycle::layout::Lifecycle;
use crate::librarian::lifecycle::schema::{KEY_TEMPLATE, KEY_TEMPLATE_VERSION, SCHEMA_KEYS};

/// Where a repository keeps its templates, relative to the repository root.
pub const TEMPLATES_DIR: &str = ".codescout/templates";

/// The longest `summary`, in characters.
// cap-class: NOT_A_CAP — bounds the length of an INPUT field of a template file; a longer summary makes the template broken, refused by name, and nothing is shortened
const SUMMARY_MAX: usize = 100;

/// How long a box lives, and so where it sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifetime {
    Scratch,
    Stream,
    Ledger,
}

impl Lifetime {
    pub fn name(self) -> &'static str {
        match self {
            Lifetime::Scratch => "scratch",
            Lifetime::Stream => "stream",
            Lifetime::Ledger => "ledger",
        }
    }

    /// The lifecycle folder of a box in git; `None` for `Scratch` (it is not in git).
    pub fn lifecycle(self) -> Option<Lifecycle> {
        match self {
            Lifetime::Scratch => None,
            Lifetime::Stream => Some(Lifecycle::Stream),
            Lifetime::Ledger => Some(Lifecycle::Ledger),
        }
    }

    fn from_name(s: &str) -> Option<Lifetime> {
        [Lifetime::Scratch, Lifetime::Stream, Lifetime::Ledger]
            .into_iter()
            .find(|l| l.name() == s)
    }
}

/// Where a template came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Builtin,
    Repo,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub name: String,
    pub lifetime: Lifetime,
    pub singleton: bool,
    pub summary: String,
    /// The schema keys, as `doc(create)` takes them.
    pub extra: BTreeMap<String, Value>,
    /// The readme body; may hold `{title}`.
    pub body: String,
    pub origin: Origin,
}

/// What [`load`] found: the templates that parse, and the files that do not.
pub struct Loaded {
    pub templates: Vec<Template>,
    /// `(file name, reason)` of each repository file [`parse`] refused.
    pub broken: Vec<(String, String)>,
}

/// Read one template from `text`; `name` is the file stem. The error is the reason, in one line.
pub fn parse(name: &str, text: &str, origin: Origin) -> Result<Template, String> {
    Key::parse(name).map_err(|e| format!("the template name {name:?} is not a key: {e}"))?;
    let (fm, body) =
        frontmatter::parse(text).map_err(|e| format!("the header does not parse: {e}"))?;
    let mut fm = fm.ok_or("a template starts with a frontmatter block; this file has none")?;
    refuse_typed_keys(&fm)?;
    let mut extra = std::mem::take(&mut fm.extra);
    if extra.contains_key(KEY_TEMPLATE) {
        return Err(
            "`template` is not allowed in a template: `box new` sets it on the box it makes".into(),
        );
    }
    if extra.contains_key(KEY_TEMPLATE_VERSION) {
        return Err(
            "`template_version` is not allowed in a template: `box new` sets it from `version`"
                .into(),
        );
    }
    let lifetime = take_lifetime(&mut extra)?;
    let summary = take_summary(&mut extra)?;
    let singleton = take_singleton(&mut extra)?;
    if let Some(k) = extra.keys().find(|k| !SCHEMA_KEYS.contains(&k.as_str())) {
        return Err(format!(
            "unknown key {k:?}; a template takes lifetime, singleton, summary and {}",
            SCHEMA_KEYS.join(", ")
        ));
    }
    let body = body.trim_start_matches(['\r', '\n']).to_string();
    let lifecycle = lifetime.lifecycle().unwrap_or(Lifecycle::Temp);
    collection_readme(lifecycle, "x", &extra, &body).map_err(|errs| {
        errs.iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join(" | ")
    })?;
    Ok(Template {
        name: name.to_string(),
        lifetime,
        singleton,
        summary,
        extra,
        body,
        origin,
    })
}

/// The keys the document store types: a template may set none of them. `title` is the caller's;
/// the others belong to a document, not to a readme schema.
fn refuse_typed_keys(fm: &Frontmatter) -> Result<(), String> {
    let set = [
        ("id", fm.id.is_some()),
        ("kind", fm.kind.is_some()),
        ("status", fm.status.is_some()),
        ("title", fm.title.is_some()),
        ("owners", !fm.owners.is_empty()),
        ("tags", !fm.tags.is_empty()),
        ("topic", fm.topic.is_some()),
        ("time_scope", fm.time_scope.is_some()),
    ];
    match set.iter().find(|(_, is_set)| *is_set) {
        Some((key, _)) => Err(format!(
            "`{key}` is not allowed in a template: the caller gives the title, and `box new` writes `kind` and the rest"
        )),
        None => Ok(()),
    }
}

fn take_lifetime(extra: &mut BTreeMap<String, Value>) -> Result<Lifetime, String> {
    let v = extra
        .remove("lifetime")
        .ok_or("`lifetime` is required: scratch, stream or ledger")?;
    v.as_str()
        .and_then(Lifetime::from_name)
        .ok_or_else(|| format!("`lifetime` {v} must be scratch, stream or ledger"))
}

fn take_summary(extra: &mut BTreeMap<String, Value>) -> Result<String, String> {
    let v = extra
        .remove("summary")
        .ok_or("`summary` is required: one line saying what the template is for")?;
    let s = v.as_str().map(str::trim).unwrap_or_default();
    if s.is_empty() || s.contains(['\n', '\r']) || s.chars().count() > SUMMARY_MAX {
        return Err(format!(
            "`summary` must be one non-empty line of at most {SUMMARY_MAX} characters"
        ));
    }
    Ok(s.to_string())
}

fn take_singleton(extra: &mut BTreeMap<String, Value>) -> Result<bool, String> {
    match extra.remove("singleton") {
        None => Ok(false),
        Some(Value::Bool(b)) => Ok(b),
        Some(other) => Err(format!("`singleton` {other} must be true or false")),
    }
}

/// The templates the binary ships, in name order (the order [`load`] lists them in).
pub fn builtin() -> Vec<Template> {
    let issues = parse(
        "issues",
        include_str!("templates/issues.md"),
        Origin::Builtin,
    )
    .expect("the built-in issues template parses");
    let runtime = parse(
        "runtime",
        include_str!("templates/runtime.md"),
        Origin::Builtin,
    )
    .expect("the built-in runtime template parses");
    let worklog = parse(
        "worklog",
        include_str!("templates/worklog.md"),
        Origin::Builtin,
    )
    .expect("the built-in worklog template parses");
    // Alphabetical: `load` sorts by name, and tests compare its list with this one.
    vec![issues, runtime, worklog]
}

/// The built-in templates and the `*.md` files directly in `<root>/.codescout/templates`, sorted
/// by name. A repository file replaces a built-in one of the same name. A file [`parse`] refuses
/// goes to `broken` and stops nothing; a folder that does not exist leaves the built-in set.
pub fn load(root: &Path) -> Loaded {
    let dir = root.join(TEMPLATES_DIR);
    let mut by_name: BTreeMap<String, Template> =
        builtin().into_iter().map(|t| (t.name.clone(), t)).collect();
    let mut broken = Vec::new();
    // Repository configuration under `.codescout/` is read through the read door: a link that
    // leaves the repository, and a file the door refuses, are never read into a committed readme.
    let door = crate::librarian::read_door::for_project(root);
    for candidate in repo_files(&dir) {
        let (file, stem) = match candidate {
            Candidate::Template { file, stem } => (file, stem),
            Candidate::Unnamed { file, reason } => {
                broken.push((file, reason));
                continue;
            }
        };
        match read_template(&door, &dir.join(&file), root)
            .and_then(|t| parse(&stem, &t, Origin::Repo))
        {
            Ok(t) => {
                by_name.insert(t.name.clone(), t);
            }
            Err(reason) => {
                // A broken file claims its name: a built-in of that name is not offered beside it,
                // so the list and the make agree.
                by_name.remove(&stem);
                broken.push((file, reason));
            }
        }
    }
    Loaded {
        templates: by_name.into_values().collect(),
        broken,
    }
}

/// The text of the template file `path` through the read door. The reason of a refusal names the
/// file relative to `root`, never the content.
fn read_template(
    door: &crate::librarian::read_door::ReadDoor,
    path: &Path,
    root: &Path,
) -> Result<String, String> {
    use crate::librarian::read_door::ReadError;
    // The text names the file relative to `root`, on one line.
    let relative = |text: &str| {
        text.replace(&format!("{}/", root.display()), "")
            .replace('\n', " ")
    };
    match door.text(path) {
        Ok(text) => Ok(text),
        Err(ReadError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
                Err("cannot read it: it is a symbolic link whose target does not exist".into())
            } else {
                Err(format!("cannot read it: {}", relative(&e.to_string())))
            }
        }
        // The door's refusal carries a hint written for an agent that reads files with the
        // librarian ("read the target with your file tools"); a template's reason is for the
        // person who fixes the file, so it shows the door's message alone, without the hint.
        Err(ReadError::Refused(e)) => {
            let message =
                match e.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>() {
                    Some(recoverable) => recoverable.message.clone(),
                    None => format!("{e:#}"),
                };
            Err(format!("cannot read it: {}", relative(&message)))
        }
        Err(e) => Err(format!("cannot read it: {}", relative(&e.to_string()))),
    }
}

/// A `*.md` entry of the template folder.
enum Candidate {
    /// A file with a name that can be a template name: `(file name, stem)`.
    Template { file: String, stem: String },
    /// An entry that cannot be a template, with the reason (a name that is not UTF-8).
    Unnamed { file: String, reason: String },
}

fn candidate_file(c: &Candidate) -> &str {
    match c {
        Candidate::Template { file, .. } | Candidate::Unnamed { file, .. } => file,
    }
}

/// Each `*.md` entry directly in `dir` that is not a folder, sorted by name; empty when `dir` is
/// absent. A link is an entry too (the read door judges where it points). A name that is not valid
/// UTF-8 is an `Unnamed` entry named by its lossy spelling.
fn repo_files(dir: &Path) -> Vec<Candidate> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<Candidate> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_symlink() || t.is_file()))
        .filter_map(|e| match e.file_name().into_string() {
            Ok(file) => {
                let stem = file.strip_suffix(".md")?.to_string();
                Some(Candidate::Template { file, stem })
            }
            Err(raw) => {
                let file = raw.to_string_lossy().into_owned();
                file.ends_with(".md").then(|| Candidate::Unnamed {
                    file,
                    reason: "the file name is not valid UTF-8, and a template name is a key".into(),
                })
            }
        })
        .collect();
    files.sort_by(|a, b| candidate_file(a).cmp(candidate_file(b)));
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builtin_set_is_issues_runtime_and_worklog_and_each_parses() {
        let all = builtin();
        assert_eq!(
            all.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            ["issues", "runtime", "worklog"]
        );
        let w = &builtin_named("worklog");
        assert_eq!(
            (w.lifetime, w.singleton, w.origin),
            (Lifetime::Stream, false, Origin::Builtin)
        );
        assert!(w.extra.contains_key("statuses") && w.extra.contains_key("exit_when"));
        assert!(!w.extra.contains_key("lifetime") && !w.extra.contains_key("summary"));
        assert!(w.body.starts_with("# {title}"));
    }
    /// A built-in template by name: `load` sorts by name, so `builtin()` is alphabetical and an
    /// index would name a different template each time one is added.
    fn builtin_named(name: &str) -> Template {
        builtin()
            .into_iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no built-in template named {name}"))
    }

    #[test]
    fn the_issues_template_is_a_ledger_of_bugs_with_the_fields_of_the_spec() {
        let t = builtin_named("issues");
        assert_eq!(
            (t.lifetime, t.singleton, t.origin),
            (Lifetime::Ledger, false, Origin::Builtin)
        );
        assert!(t.extra.contains_key("statuses") && t.extra.contains_key("fields"));
        assert!(!t.extra.contains_key("exit_when"));
        assert!(!t.extra.contains_key("lifetime") && !t.extra.contains_key("summary"));
        assert!(t.body.starts_with("# {title}"));
        let fields = t.extra["fields"].as_object().expect("fields is a map");
        let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "claimed_by",
                "last_observed",
                "no_fix_commit",
                "related",
                "severity",
                "unverified"
            ]
        );
        assert_eq!(
            t.extra["fields"]["severity"]["values"],
            serde_json::json!(["low", "medium", "high"])
        );
    }

    #[test]
    fn the_issues_statuses_are_four_open_and_four_terminal() {
        let t = builtin_named("issues");
        assert_eq!(
            t.extra["statuses"],
            serde_json::json!({
                "open": "open", "taken": "open", "investigating": "open", "zombie": "open",
                "fixed": "terminal", "mitigated": "terminal", "wontfix": "terminal",
                "superseded": "terminal"
            })
        );
    }

    #[test]
    fn the_issues_entry_template_is_read_by_the_lifecycle_reader_and_has_no_class_fit() {
        let t = builtin_named("issues");
        let skeleton = crate::librarian::lifecycle::write::entry_template(&t.body)
            .expect("the readme has an entry template");
        assert!(skeleton.starts_with("**Summary:**"), "{skeleton}");
        for label in [
            "**Symptom:**",
            "**Reproduction:**",
            "**Root cause:**",
            "**Evidence:**",
            "**Fix:**",
            "**Tests added:**",
            "**Resume:**",
        ] {
            assert!(skeleton.contains(label), "{label} missing from {skeleton}");
        }
        assert!(!skeleton.contains("Class fit"), "{skeleton}");
        assert!(!t.body.contains("Class fit") && !t.body.contains("cluster/"));
    }

    #[test]
    fn the_issues_readme_body_is_at_most_2000_bytes() {
        let t = builtin_named("issues");
        assert!(t.body.len() <= 2000, "{} bytes", t.body.len());
    }

    #[test]
    fn the_runtime_template_is_built_in_and_parses() {
        use crate::librarian::lifecycle::schema::{FieldType, KeyStyle, StatusClass};

        let r = builtin_named("runtime");
        assert!(r.singleton);
        assert_eq!(r.lifetime, Lifetime::Ledger);
        assert_eq!(r.origin, Origin::Builtin);

        let fm = Frontmatter {
            title: Some("Runtime".into()),
            extra: r.extra.clone(),
            ..Default::default()
        };
        let schema = crate::librarian::lifecycle::schema::parse_schema(Lifecycle::Ledger, &fm)
            .expect("the runtime schema parses");
        // The whole schema of spec D4.
        assert_eq!(
            schema.entry_kinds,
            [
                "note",
                "question",
                "idea",
                "lesson",
                "residual",
                "script",
                "decision",
                "measurement"
            ]
        );
        assert_eq!(
            schema.fields,
            [
                ("topics".to_string(), FieldType::List),
                ("source".to_string(), FieldType::Scalar),
                ("not_a_box".to_string(), FieldType::Scalar),
            ]
            .into_iter()
            .collect()
        );
        assert_eq!(
            schema.statuses,
            [
                ("open".to_string(), StatusClass::Open),
                ("blocked".to_string(), StatusClass::Blocked),
                ("done".to_string(), StatusClass::Terminal),
                ("promoted".to_string(), StatusClass::Terminal),
                ("dropped".to_string(), StatusClass::Terminal),
                ("superseded".to_string(), StatusClass::Terminal),
            ]
            .into_iter()
            .collect()
        );
        assert_eq!(schema.initial_status, "open");
        assert_eq!(schema.key_style, KeyStyle::Dated);
        assert_eq!(schema.hot_cap, Some(12));
        assert_eq!(schema.stale_after_days, Some(30));
        assert_eq!(
            schema.commit,
            crate::librarian::lifecycle::schema::CommitMode::NewEntries
        );
        assert_eq!(schema.exit_when, None);
        assert_eq!(schema.candidate_min, Some(5));
    }
    #[test]
    fn the_runtime_entry_template_is_read_by_the_lifecycle_reader() {
        let r = builtin_named("runtime");
        let t = crate::librarian::lifecycle::write::entry_template(&r.body).unwrap();
        assert!(
            t.starts_with("**What:**")
                && t.contains("**Why it matters:**")
                && t.contains("**Next step:**"),
            "{t}"
        );
    }

    /// The runtime readme names only verbs that exist: a lesson that held up ends through
    /// `close <entry> promoted`.
    #[test]
    fn the_runtime_readme_names_only_verbs_that_exist() {
        let r = builtin_named("runtime");
        assert!(
            !r.body
                .split(|c: char| !c.is_alphanumeric() && c != '-')
                .any(|word| word == "promote"),
            "{}",
            r.body
        );
        assert!(r.body.contains("codescout box close <entry>"), "{}", r.body);
    }

    #[test]
    fn the_worklog_statuses_are_one_open_and_three_terminal() {
        let w = &builtin_named("worklog");
        assert_eq!(
            w.extra["statuses"],
            serde_json::json!({"open": "open", "done": "terminal", "promoted": "terminal", "dropped": "terminal"})
        );
    }

    #[test]
    fn the_worklog_entry_template_is_read_by_the_lifecycle_reader() {
        let w = &builtin_named("worklog");
        let t = crate::librarian::lifecycle::write::entry_template(&w.body).unwrap();
        assert!(
            t.starts_with("**What happened:**") && t.contains("**Worth keeping:**"),
            "{t}"
        );
    }

    #[test]
    fn parse_refuses_each_broken_header_with_its_reason() {
        let ok = "---\nlifetime: ledger\nsummary: s\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
        assert!(parse("notes", ok, Origin::Repo).is_ok());
        for (text, needle) in [
            (ok.replace("lifetime: ledger\n", ""), "lifetime"),
            (
                ok.replace("lifetime: ledger", "lifetime: forever"),
                "scratch, stream or ledger",
            ),
            (ok.replace("summary: s\n", ""), "summary"),
            (ok.replace("summary: s", "title: T\nsummary: s"), "title"),
            (
                ok.replace("summary: s", "template: x\nsummary: s"),
                "template",
            ),
            (
                ok.replace("summary: s", "colour: red\nsummary: s"),
                "colour",
            ),
            (
                ok.replace("initial_status: open", "initial_status: nope"),
                "initial_status",
            ),
            ("no frontmatter here\n".to_string(), "frontmatter"),
        ] {
            let err = parse("notes", &text, Origin::Repo).unwrap_err();
            assert!(err.contains(needle), "{needle:?} not in {err:?}");
        }
        assert!(parse("Bad Name", ok, Origin::Repo)
            .unwrap_err()
            .contains("name"));
    }

    #[test]
    fn parse_refuses_every_typed_frontmatter_field_by_name() {
        let ok = "---\nlifetime: ledger\nsummary: s\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
        assert!(parse("notes", ok, Origin::Repo).is_ok());
        for (key, value) in [
            ("id", "x"),
            ("kind", "x"),
            ("status", "x"),
            ("title", "x"),
            ("owners", "[a]"),
            ("tags", "[t]"),
            ("topic", "x"),
            ("time_scope", "x"),
        ] {
            let text = ok.replace("summary: s", &format!("{key}: {value}\nsummary: s"));
            let err = parse("notes", &text, Origin::Repo).unwrap_err();
            assert!(
                err.contains(&format!("`{key}`")),
                "{key:?} not named in {err:?}"
            );
        }
    }

    #[test]
    fn parse_refuses_template_version_in_a_template() {
        let text = "---\nlifetime: ledger\nsummary: s\ntemplate_version: 1\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
        let err = parse("notes", text, Origin::Repo).unwrap_err();
        assert!(err.contains("template_version"), "{err:?}");
        assert!(err.contains("`version`"), "the remedy is named: {err:?}");
    }

    #[test]
    fn a_stream_template_without_exit_when_is_refused() {
        let text = "---\nlifetime: stream\nsummary: s\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n";
        assert!(parse("s", text, Origin::Repo)
            .unwrap_err()
            .contains("exit_when"));
    }

    #[test]
    fn load_merges_the_repository_templates_and_keeps_going_past_a_broken_one() {
        let dir = tempfile::tempdir().unwrap();
        let t = dir.path().join(TEMPLATES_DIR);
        std::fs::create_dir_all(&t).unwrap();
        let ledger = "---\nlifetime: ledger\nsingleton: true\nsummary: repo notes\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";
        std::fs::write(t.join("notes.md"), ledger).unwrap();
        std::fs::write(
            t.join("worklog.md"),
            ledger.replace("repo notes", "the repo's worklog"),
        )
        .unwrap();
        std::fs::write(t.join("broken.md"), "---\nsummary: no lifetime\n---\n").unwrap();
        std::fs::write(t.join("readme.txt"), "not a template").unwrap();
        let loaded = load(dir.path());
        assert_eq!(
            loaded
                .templates
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>(),
            ["issues", "notes", "runtime", "worklog"]
        );
        let w = loaded
            .templates
            .iter()
            .find(|t| t.name == "worklog")
            .unwrap();
        assert_eq!(
            (w.origin, w.summary.as_str()),
            (Origin::Repo, "the repo's worklog")
        );
        assert_eq!(loaded.broken.len(), 1);
        assert_eq!(loaded.broken[0].0, "broken.md");
        assert!(loaded.broken[0].1.contains("lifetime"));
    }

    const LEDGER: &str = "---\nlifetime: ledger\nsummary: repo notes\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n---\n\n# {title}\n";

    fn folder() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let t = dir.path().join(TEMPLATES_DIR);
        std::fs::create_dir_all(&t).unwrap();
        (dir, t)
    }

    /// A broken repository file claims its name: the built-in of that name is not offered beside it.
    #[test]
    fn a_broken_repository_file_removes_the_builtin_of_its_name() {
        let (dir, t) = folder();
        std::fs::write(t.join("worklog.md"), "---\nsummary: no lifetime\n---\n").unwrap();
        std::fs::write(t.join("notes.md"), LEDGER).unwrap();
        let loaded = load(dir.path());
        assert_eq!(
            loaded
                .templates
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>(),
            ["issues", "notes", "runtime"]
        );
        assert_eq!(loaded.broken.len(), 1);
        assert_eq!(loaded.broken[0].0, "worklog.md");
        assert!(
            loaded.broken[0].1.contains("lifetime"),
            "{:?}",
            loaded.broken
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_repository_is_broken_and_its_content_is_never_read() {
        let (dir, t) = folder();
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.md");
        std::fs::write(&secret, LEDGER.replace("# {title}", "# OUTSIDE-SECRET")).unwrap();
        std::os::unix::fs::symlink(&secret, t.join("linked.md")).unwrap();
        let loaded = load(dir.path());
        assert_eq!(loaded.templates, builtin());
        assert_eq!(loaded.broken.len(), 1, "{:?}", loaded.broken);
        assert_eq!(loaded.broken[0].0, "linked.md");
        assert!(
            loaded.broken[0].1.starts_with("cannot read it: "),
            "{:?}",
            loaded.broken
        );
        assert!(
            !loaded.broken[0].1.contains("OUTSIDE-SECRET"),
            "{:?}",
            loaded.broken
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_link_and_a_name_that_is_not_utf8_are_broken() {
        use std::os::unix::ffi::OsStrExt;
        let (dir, t) = folder();
        std::os::unix::fs::symlink(dir.path().join("nowhere.md"), t.join("dangling.md")).unwrap();
        std::fs::write(t.join(std::ffi::OsStr::from_bytes(b"bad\xff.md")), LEDGER).unwrap();
        let loaded = load(dir.path());
        assert_eq!(loaded.templates, builtin());
        let by_file: std::collections::BTreeMap<&str, &str> = loaded
            .broken
            .iter()
            .map(|(f, r)| (f.as_str(), r.as_str()))
            .collect();
        assert_eq!(loaded.broken.len(), 2, "{:?}", loaded.broken);
        assert!(
            by_file["dangling.md"].contains("symbolic link whose target does not exist"),
            "{by_file:?}"
        );
        let bad = loaded
            .broken
            .iter()
            .find(|(f, _)| f.starts_with("bad"))
            .unwrap();
        assert!(bad.1.contains("not valid UTF-8"), "{bad:?}");
    }

    #[test]
    fn a_summary_that_is_not_one_short_line_makes_the_file_broken_with_its_reason() {
        let (dir, t) = folder();
        let long = "x".repeat(SUMMARY_MAX + 1);
        let exact = "y".repeat(SUMMARY_MAX);
        for (file, summary) in [
            ("multi.md", "\"two\\nlines\"".to_string()),
            ("long.md", long),
            ("empty.md", "\"\"".to_string()),
            ("exact.md", exact),
        ] {
            std::fs::write(
                t.join(file),
                LEDGER.replace("summary: repo notes", &format!("summary: {summary}")),
            )
            .unwrap();
        }
        let loaded = load(dir.path());
        let broken: Vec<&str> = loaded.broken.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(
            broken,
            ["empty.md", "long.md", "multi.md"],
            "{:?}",
            loaded.broken
        );
        for (file, reason) in &loaded.broken {
            assert!(
                reason.contains("`summary` must be one non-empty line"),
                "{file}: {reason}"
            );
        }
        // The longest allowed summary is a template.
        assert!(loaded.templates.iter().any(|t| t.name == "exact"));
    }

    #[test]
    fn load_without_a_templates_folder_is_the_builtin_set() {
        let dir = tempfile::tempdir().unwrap();
        let loaded = load(dir.path());
        assert_eq!(loaded.templates, builtin());
        assert!(loaded.broken.is_empty());
    }
    /// The reason of a refused link is the door's message alone: the door's hint is written for an
    /// agent ("the librarian reads ... your file tools") and is not a reason for a template file.
    #[cfg(unix)]
    #[test]
    fn the_reason_of_a_refused_link_is_one_line_without_the_agent_hint() {
        let (dir, t) = folder();
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.md");
        std::fs::write(&secret, LEDGER).unwrap();
        std::os::unix::fs::symlink(&secret, t.join("linked.md")).unwrap();
        let loaded = load(dir.path());
        assert_eq!(loaded.broken.len(), 1, "{:?}", loaded.broken);
        let reason = &loaded.broken[0].1;
        assert!(
            reason.starts_with("cannot read it: refusing to read `.codescout/templates/linked.md`"),
            "{reason}"
        );
        for needle in [
            "librarian",
            "file tools",
            "hint",
            "Nothing was read",
            &dir.path().display().to_string(),
            &outside.path().display().to_string(),
        ] {
            assert!(!reason.contains(needle), "{needle:?} in {reason}");
        }
        assert!(!reason.contains('\n'), "{reason}");
    }

    /// A file that is gone and is not a link (what a race leaves) is named relative to the root,
    /// as the doc of `read_template` says.
    #[test]
    fn a_file_that_is_gone_is_named_relative_to_the_root() {
        let (dir, t) = folder();
        let door = crate::librarian::read_door::for_project(dir.path());
        let reason = read_template(&door, &t.join("gone.md"), dir.path()).unwrap_err();
        assert!(
            reason.starts_with("cannot read it: .codescout/templates/gone.md: "),
            "{reason}"
        );
        assert!(
            !reason.contains(&dir.path().display().to_string()),
            "{reason}"
        );
    }

    /// `\r` ends a line too: a summary with one is not one line.
    #[test]
    fn a_summary_with_a_carriage_return_is_refused() {
        let (dir, t) = folder();
        std::fs::write(
            t.join("cr.md"),
            LEDGER.replace("summary: repo notes", "summary: \"two\\rlines\""),
        )
        .unwrap();
        let loaded = load(dir.path());
        assert_eq!(loaded.broken.len(), 1, "{:?}", loaded.broken);
        assert!(
            loaded.broken[0]
                .1
                .contains("`summary` must be one non-empty line"),
            "{:?}",
            loaded.broken
        );
        assert!(loaded.templates.iter().all(|t| t.name != "cr"));
    }
}
