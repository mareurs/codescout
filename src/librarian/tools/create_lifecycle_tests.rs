//! Entry mode of `doc(action="create")`: `collection` names a lifecycle collection, and the call
//! makes an entry in it from the collection's schema and `## Entry template`.

use std::path::Path;

use chrono::{Days, NaiveDate};
use serde_json::{json, Value};
use tempfile::TempDir;

use super::create::{call, preflight};
use super::testfixture::{derived_ctx, plain};
use super::{Tool as _, ToolContext};
use crate::librarian::current_project::CurrentProject;
use crate::markdown::frontmatter;

const DIR: &str = "docs/boxes/d/d";
const README: &str = "docs/boxes/d/d/readme.md";
const TEMPLATE: &str = "What was decided, and why.";

/// A ledger `d`: one entry kind, a blocked word and a terminal word, one declared field and a
/// template. Keys are dated.
fn ledger() -> String {
    format!(
        "---\ntitle: Decisions\nlifetime: ledger\nentry_kinds: [decision]\n\
         statuses: {{open: open, waiting: blocked, done: terminal}}\ninitial_status: open\n\
         fields:\n  area: {{type: scalar}}\nreview_every: 30d\n---\n\n# Decisions\n\n\
         ## Entry template\n\n{TEMPLATE}\n"
    )
}

/// A ledger whose keys are bare names (`key_style: name`).
const NAMED_LEDGER: &str = "---\ntitle: Named\nlifetime: ledger\nentry_kinds: [decision]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: name\n---\n";

/// A stream readme.
const STREAM: &str = "---\ntitle: S\nlifetime: stream\nentry_kinds: [f]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nexit_when: it ships\n---\n";

fn today() -> NaiveDate {
    chrono::Utc::now().date_naive()
}

/// The key a dated collection gives the title `Pick X` today.
fn pick_x_key() -> String {
    format!("{}-pick-x", today())
}

fn pick_x_rel() -> String {
    format!("{DIR}/{}.md", pick_x_key())
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A temp directory that is the top level of an opted-in checkout (E7c-1, R1): its own git
/// repository whose committed `.gitignore` holds the derived catalog's ignore line, with `files`
/// committed beside it.
fn checkout(files: &[(&str, &str)]) -> TempDir {
    let tmp = TempDir::new().unwrap();
    for (rel, text) in files {
        write(tmp.path(), rel, text);
    }
    let ignore = format!("{}\n", crate::librarian::derived::guard::IGNORE_LINE);
    crate::librarian::derived::testkit::committed_checkout(tmp.path(), &[(".gitignore", &ignore)]);
    tmp
}

/// The session in the opted-in checkout `root`, reading its derived index.
fn mk_ctx(root: &Path) -> ToolContext {
    derived_ctx(plain(root))
}

/// The session in the folder `sub` below the opted-in checkout `root`: its project folder is
/// `sub` and its git root is `root` (a monorepo subproject).
fn mk_ctx_below(root: &Path, sub: &Path) -> ToolContext {
    derived_ctx(CurrentProject {
        abs_path: sub.to_path_buf(),
        ..plain(root)
    })
}

/// The files directly in the collection folder, sorted.
fn collection_files(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.join(DIR))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The call nothing may have written for: the readme alone in the folder.
fn assert_nothing_written(root: &Path) {
    assert_eq!(collection_files(root), ["readme.md"]);
}

fn pick_x(extra: Value) -> Value {
    json!({
        "collection": "d", "kind": "decision", "title": "Pick X", "extra": extra
    })
}

async fn refusal(ctx: &ToolContext, args: Value) -> String {
    format!("{:#}", call(ctx, args).await.unwrap_err())
}

#[tokio::test]
async fn creates_an_entry_from_the_schema_and_template() {
    let tmp = checkout(&[(README, &ledger())]);
    let ctx = mk_ctx(tmp.path());

    let v = call(&ctx, pick_x(json!({}))).await.unwrap();

    let rel = pick_x_rel();
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["collection", "key", "rel_path"], "{v}");
    assert_eq!(v["collection"], json!("d"));
    assert_eq!(v["key"], json!(pick_x_key()));
    assert_eq!(v["rel_path"], json!(rel));
    let text = std::fs::read_to_string(tmp.path().join(&rel)).unwrap();
    let (fm, body) = frontmatter::parse(&text).unwrap();
    let fm = fm.unwrap();
    assert_eq!(fm.id, None, "an entry carries no id: {text}");
    assert!(!text.contains("\nid:"), "{text}");
    assert_eq!(fm.kind.as_deref(), Some("entry"));
    assert_eq!(fm.status.as_deref(), Some("open"), "the initial_status");
    assert_eq!(fm.title.as_deref(), Some("Pick X"));
    assert_eq!(fm.extra.get("entry_kind"), Some(&json!("decision")));
    assert_eq!(body.trim(), TEMPLATE);
}

/// E8-1a: in an umbrella with a member that has not opted in, an entry create writes the file.
#[tokio::test]
async fn an_entry_create_in_a_mixed_umbrella_writes_the_file() {
    let (_tmp, root, ctx) = super::testfixture::mixed_umbrella(&[(README, &ledger())]);

    call(&ctx, pick_x(json!({}))).await.unwrap();

    assert!(root.join(pick_x_rel()).is_file());
}

// mutation: read `collection` as a bare key only, or let a bare name two boxes hold take one box.
#[tokio::test]
async fn collection_takes_an_address_and_refuses_a_bare_name_two_boxes_hold() {
    let tmp = checkout(&[(README, &ledger()), ("docs/boxes/e/d/readme.md", &ledger())]);
    let ctx = mk_ctx(tmp.path());
    let mut args = pick_x(json!({}));
    let why = refusal(&ctx, args.clone()).await;
    assert!(why.contains("d/d") && why.contains("e/d"), "{why}");
    assert_nothing_written(tmp.path());
    args["collection"] = json!("d/d");
    let v = call(&ctx, args).await.unwrap();
    assert_eq!(v["rel_path"], pick_x_rel(), "{v}");
    assert!(tmp.path().join(pick_x_rel()).is_file());
    assert!(!tmp
        .path()
        .join(format!("docs/boxes/e/d/{}.md", pick_x_key()))
        .exists());
}

/// The entry's result names it by `{collection, key, rel_path}` (E4c2-R6), with no `abs_path` and,
/// no `id` (K3).
#[tokio::test]
async fn a_lifecycle_entry_create_on_the_derived_path_names_no_id() {
    use crate::librarian::derived::testkit::opted_in;
    let readme = ledger();
    let (_tmp, root) = opted_in(&[(README, readme.as_str())]);
    let ctx = derived_ctx(plain(&root));

    let v = call(&ctx, pick_x(json!({}))).await.unwrap();

    let rel = pick_x_rel();
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["collection", "key", "rel_path"], "{v}");
    assert_eq!(v["collection"], json!("d"));
    assert_eq!(v["key"], json!(pick_x_key()));
    assert_eq!(v["rel_path"], json!(rel));
    let text = std::fs::read_to_string(root.join(&rel)).unwrap();
    let (fm, body) = frontmatter::parse(&text).unwrap();
    let fm = fm.unwrap();
    assert_eq!(fm.id, None, "an entry carries no id: {text}");
    assert_eq!(fm.kind.as_deref(), Some("entry"));
    assert_eq!(fm.status.as_deref(), Some("open"), "the initial_status");
    assert_eq!(body.trim(), TEMPLATE);
}

#[tokio::test]
async fn lifecycle_create_checks_whether_the_outer_checkout_lists_a_nested_repository() {
    use crate::librarian::derived::testkit::{committed_checkout, git, opted_in};

    let readme = ledger();
    for layout in [
        "embedded",
        "gitlink",
        "gitlink-without-marker",
        "outer-tracked",
    ] {
        let files = if layout == "outer-tracked" {
            vec![(README, readme.as_str())]
        } else {
            vec![("docs/seed.md", "# Seed")]
        };
        let (_tmp, root) = opted_in(&files);
        let nested = root.join("docs/boxes/d");
        if layout.starts_with("gitlink") {
            committed_checkout(&nested, &[("d/readme.md", readme.as_str())]);
            let git_dir = root.with_file_name("gitlink-gitdir");
            git(
                &nested,
                &["init", "--separate-git-dir", git_dir.to_str().unwrap()],
            );
            git(&root, &["add", "--", "docs/boxes/d"]);
            if layout == "gitlink-without-marker" {
                std::fs::remove_file(nested.join(".git")).unwrap();
            }
        } else {
            std::fs::create_dir_all(&nested).unwrap();
            git(&nested, &["init", "--quiet"]);
            write(&root, README, &readme);
        }

        let ctx = derived_ctx(plain(&root));
        let result = call(&ctx, pick_x(json!({}))).await;
        if layout == "outer-tracked" {
            let created = result.unwrap();
            let id = created["key"].as_str().unwrap();
            let entry = super::get::call(&ctx, json!({"id": id})).await.unwrap();
            assert_eq!(entry["rel_path"], json!(pick_x_rel()));
        } else {
            let error = result.unwrap_err().to_string();
            assert!(
                error.contains("nested Git repository `docs/boxes/d`"),
                "{layout}: {error}"
            );
            assert!(error.contains("workspace="), "{layout}: {error}");
            assert!(
                !root.join(pick_x_rel()).exists(),
                "{layout} wrote the entry"
            );
        }
    }
}

/// A lifecycle create into a folder git ignores: nothing refuses it (`load_collection` walks the
/// folder, `check_key` compares listed paths only), and the new file is not listed, so its key
/// addresses nothing; the result names it by `key` and `rel_path` all the same, never by a 16-hex
/// `id` (K3). Entries are ignored by a name pattern here (the readme is listed), the collection by
/// its folder.
#[tokio::test]
async fn a_lifecycle_create_into_a_folder_git_ignores_succeeds_and_names_no_id() {
    use crate::librarian::derived::testkit::opted_in;
    use crate::librarian::lifecycle::scan::list_checkout_paths;
    let sorted_keys = |v: &Value| {
        let mut keys: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        keys.sort_unstable();
        keys
    };

    let readme = ledger();
    let (_tmp, root) = opted_in(&[
        (README, readme.as_str()),
        ("docs/boxes/d/d/.gitignore", "2*.md\n"),
    ]);
    let ctx = derived_ctx(plain(&root));
    let v = call(&ctx, pick_x(json!({}))).await.unwrap();
    assert!(
        !list_checkout_paths(&root).unwrap().contains(&pick_x_rel()),
        "precondition: git does not list the entry"
    );
    assert_eq!(sorted_keys(&v), ["collection", "key", "rel_path"], "{v}");
    assert_eq!(v["collection"], json!("d"), "{v}");
    assert_eq!(v["key"], json!(pick_x_key()), "{v}");
    assert_eq!(v["rel_path"], json!(pick_x_rel()), "{v}");

    let (_tmp, root) = opted_in(&[("docs/boxes/.gitignore", "work/frictions/\n")]);
    let ctx = derived_ctx(plain(&root));
    let v = call(&ctx, new_ledger(ledger_schema())).await.unwrap();
    assert!(
        !list_checkout_paths(&root)
            .unwrap()
            .contains(&NEW_README.to_owned()),
        "precondition: git does not list the readme"
    );
    // The readme names its own collection (as the entry above does).
    assert_eq!(sorted_keys(&v), ["collection", "key", "rel_path"], "{v}");
    assert_eq!(v["collection"], json!("work/frictions"), "{v}");
    assert_eq!(v["key"], json!("work-frictions"), "{v}");
    assert_eq!(v["rel_path"], json!(NEW_README), "{v}");
}

#[tokio::test]
async fn rel_path_and_collection_together_are_refused() {
    let tmp = checkout(&[(README, &ledger())]);
    let ctx = mk_ctx(tmp.path());
    let mut args = pick_x(json!({}));
    args["rel_path"] = json!(pick_x_rel());

    let text = refusal(&ctx, args.clone()).await;
    assert!(text.contains("rel_path"), "{text}");
    assert_eq!(text.matches("; ").count(), 1, "{text}");
    assert_nothing_written(tmp.path());

    args["action"] = json!("create");
    let text = format!("{:#}", preflight(&args).unwrap_err());
    assert!(text.contains("rel_path"), "preflight refuses it: {text}");
}

#[tokio::test]
async fn kind_collection_and_collection_together_are_refused() {
    let tmp = checkout(&[(README, &ledger())]);
    let ctx = mk_ctx(tmp.path());
    let mut args = pick_x(json!({}));
    args["kind"] = json!("collection");

    let text = refusal(&ctx, args.clone()).await;
    assert!(text.contains("\"collection\""), "{text}");
    assert_eq!(text.matches("; ").count(), 1, "{text}");
    assert_nothing_written(tmp.path());
    args["action"] = json!("create");
    assert!(preflight(&args).is_err());
}

/// The one call that was tried for a new box: `collection`, `kind` "collection" and `rel_path`. The
/// one refusal names the shape that works (no `collection`, the readme path in `rel_path`).
#[tokio::test]
async fn kind_collection_with_collection_and_rel_path_names_the_working_shape() {
    let tmp = checkout(&[(README, &ledger())]);
    let ctx = mk_ctx(tmp.path());
    let args = json!({
        "collection": "laws", "kind": "collection",
        "rel_path": "docs/boxes/knowledge/laws/readme.md", "title": "T"
    });

    let text = refusal(&ctx, args).await;

    assert!(text.contains("drop `collection`"), "{text}");
    assert!(text.contains("rel_path="), "{text}");
    assert!(!text.contains("remove rel_path"), "{text}");
    assert_eq!(text.matches("; ").count(), 1, "{text}");
    assert_nothing_written(tmp.path());
}

/// A new collection whose readme key is the key of an old box readme: the refusal names that
/// holder and offers both ways out, a new folder name and moving or removing the holder.
#[test]
fn a_key_clash_with_an_old_box_readme_offers_both_ways_out() {
    let holder = "docs/boxes/x-y/readme.md";
    let tmp = checkout(&[(holder, STREAM)]);
    let args = json!({
        "kind": "collection", "rel_path": "docs/boxes/x/y/readme.md", "title": "T",
        "extra": {"lifetime": "stream", "entry_kinds": ["f"], "exit_when": "it ships",
                   "statuses": {"open": "open", "done": "terminal"}, "initial_status": "open"}
    });

    let err = super::create_lifecycle::check_collection(tmp.path(), &args).unwrap_err();
    let text = format!("{err:#}");

    assert!(text.contains(holder), "names the holder: {text}");
    assert!(text.contains("another folder name"), "{text}");
    assert!(text.contains("move or remove the holder"), "{text}");
    assert_eq!(text.matches("; ").count(), 1, "{text}");
}

#[tokio::test]
async fn a_blocked_entry_takes_revisit_by_from_extra() {
    let tmp = checkout(&[(README, &ledger())]);
    let ctx = mk_ctx(tmp.path());
    let date = today().checked_add_days(Days::new(7)).unwrap();
    let mut args = pick_x(json!({
        "revisit_by": date.to_string(), "valid": "dated 2026-11-14", "area": "core"
    }));
    args["status"] = json!("waiting");

    call(&ctx, args).await.unwrap();

    let text = std::fs::read_to_string(tmp.path().join(pick_x_rel())).unwrap();
    assert!(text.contains("\nstatus: waiting\n"), "{text}");
    assert!(text.contains(&format!("\nrevisit_by: {date}\n")), "{text}");
    assert!(text.contains("\nvalid: dated 2026-11-14\n"), "{text}");
    assert!(text.contains("\narea: core\n"), "{text}");
}

/// Breaks if the create path files `revisit_when` as a declared field (refused as reserved) or
/// drops it, so a blocked entry that names its event cannot be created.
#[tokio::test]
async fn a_blocked_entry_takes_revisit_when_from_extra() {
    let tmp = checkout(&[(README, &ledger())]);
    let ctx = mk_ctx(tmp.path());
    let mut args = pick_x(json!({"revisit_when": "the operator rules", "area": "core"}));
    args["status"] = json!("waiting");

    call(&ctx, args).await.unwrap();

    let text = std::fs::read_to_string(tmp.path().join(pick_x_rel())).unwrap();
    assert!(text.contains("\nstatus: waiting\n"), "{text}");
    assert!(
        text.contains("\nrevisit_when: the operator rules\n"),
        "{text}"
    );
    assert!(!text.contains("\nrevisit_by:"), "{text}");
}

#[tokio::test]
async fn a_revisit_when_that_is_not_text_is_refused() {
    let tmp = checkout(&[(README, &ledger())]);
    let ctx = mk_ctx(tmp.path());
    let mut args = pick_x(json!({"revisit_when": 7}));
    args["status"] = json!("waiting");

    let text = refusal(&ctx, args).await;

    assert!(
        text.contains("extra.revisit_when is not text; pass the event the entry waits on"),
        "{text}"
    );
}

/// Breaks if a blank or multi-line phrase is written: the entry would wait on no event, and the
/// re-read of the file would refuse what the create path accepted.
#[tokio::test]
async fn a_blank_or_multiline_revisit_when_is_refused_and_writes_nothing() {
    for bad in ["   ", "a\nb"] {
        let tmp = checkout(&[(README, &ledger())]);
        let ctx = mk_ctx(tmp.path());
        let mut args = pick_x(json!({"revisit_when": bad}));
        args["status"] = json!("waiting");

        let text = refusal(&ctx, args).await;

        assert!(text.contains("revisit_when"), "{bad:?}: {text}");
        assert!(!tmp.path().join(pick_x_rel()).exists(), "{bad:?}");
    }
}

#[tokio::test]
async fn a_past_revisit_by_is_refused() {
    let tmp = checkout(&[(README, &ledger())]);
    let ctx = mk_ctx(tmp.path());
    let date = today().checked_sub_days(Days::new(1)).unwrap();
    let mut args = pick_x(json!({"revisit_by": date.to_string()}));
    args["status"] = json!("waiting");

    let text = refusal(&ctx, args).await;

    assert!(text.contains("is before today"), "{text}");
    assert_eq!(text.matches("; ").count(), 1, "{text}");
    assert_nothing_written(tmp.path());
}

/// The second call is refused by the key check (the first file is listed), and, with the key
/// check blind to the first file (git ignores it), by the no-clobber publish. Either way the first
/// file and its bytes stay as they were.
#[tokio::test]
async fn a_second_create_of_the_same_title_on_the_same_day_is_refused_and_leaves_the_first() {
    let tmp = checkout(&[(README, &ledger())]);
    let ctx = mk_ctx(tmp.path());
    call(&ctx, pick_x(json!({}))).await.unwrap();
    let full = tmp.path().join(pick_x_rel());
    let bytes = std::fs::read(&full).unwrap();

    let listed = refusal(&ctx, pick_x(json!({"area": "other"}))).await;
    assert!(listed.contains("path exists"), "{listed}");
    assert!(listed.contains(&pick_x_rel()), "{listed}");

    write(tmp.path(), ".gitignore", &format!("/{}\n", pick_x_rel()));
    let ignored = refusal(&ctx, pick_x(json!({"area": "other"}))).await;
    assert!(ignored.contains("path exists"), "{ignored}");

    assert_eq!(std::fs::read(&full).unwrap(), bytes);
}

#[tokio::test]
async fn a_key_equal_to_a_docs_issues_stem_is_refused() {
    let issue = format!("docs/issues/{}.md", pick_x_key());
    let tmp = checkout(&[(README, &ledger()), (&issue, "# BUG: x\n")]);
    let ctx = mk_ctx(tmp.path());

    let text = refusal(&ctx, pick_x(json!({}))).await;

    assert!(text.contains(&issue), "names the other path: {text}");
    assert!(text.contains(&pick_x_rel()), "names the new path: {text}");
    assert_eq!(text.matches("; ").count(), 1, "{text}");
    assert_nothing_written(tmp.path());
}

#[tokio::test]
async fn a_key_equal_to_another_collections_readme_folder_is_refused() {
    // The readme of `pick/x` holds the key `pick-x` (`<box>-<collection>`), the key the title
    // `Pick X` gives an entry of a named ledger.
    let other = "docs/boxes/pick/x/readme.md";
    let tmp = checkout(&[(README, NAMED_LEDGER), (other, STREAM)]);
    let ctx = mk_ctx(tmp.path());

    let text = refusal(&ctx, pick_x(json!({}))).await;

    assert!(text.contains(other), "names the other path: {text}");
    assert!(text.contains(&format!("{DIR}/pick-x.md")), "{text}");
    assert_nothing_written(tmp.path());
}

#[cfg(unix)]
#[tokio::test]
async fn a_failed_file_write_leaves_no_file() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = checkout(&[(README, &ledger())]);
    let ctx = mk_ctx(tmp.path());
    let dir = tmp.path().join(DIR);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    if std::fs::write(dir.join("probe.md"), "x").is_ok() {
        // Running as a user the mode does not bind (root): nothing to measure.
        std::fs::remove_file(dir.join("probe.md")).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }

    let result = call(&ctx, pick_x(json!({}))).await;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();

    let err = result.unwrap_err();
    assert!(
        format!("{err:#}").contains(&pick_x_key()),
        "names the file: {err:#}"
    );
    assert_nothing_written(tmp.path());
}

#[tokio::test]
async fn owners_topic_time_scope_and_augment_are_refused_in_entry_mode() {
    let tmp = checkout(&[(README, &ledger())]);
    let ctx = mk_ctx(tmp.path());
    for (key, value) in [
        ("owners", json!(["me"])),
        ("topic", json!("t")),
        ("time_scope", json!("2026-W46")),
        ("augment", json!({"prompt": "p"})),
    ] {
        let mut args = pick_x(json!({}));
        args[key] = value;
        let text = refusal(&ctx, args.clone()).await;
        assert!(text.contains(key), "{key}: {text}");
        assert_eq!(text.matches("; ").count(), 1, "{text}");
        args["action"] = json!("create");
        let pre = format!("{:#}", preflight(&args).unwrap_err());
        assert_eq!(pre, text, "preflight gives the same refusal");
    }
    assert_nothing_written(tmp.path());
}

/// A malformed entry call is refused by `preflight`, which runs before the call resolves,
/// so the caller gets the call's own error.
#[test]
fn a_malformed_entry_call_is_refused_by_preflight_with_its_own_error() {
    for (args, says) in [
        (
            json!({"action": "create", "collection": "d", "title": "T"}),
            "`kind`",
        ),
        (
            json!({"action": "create", "collection": "d", "kind": "decision"}),
            "`title`",
        ),
        (
            json!({"action": "create", "collection": "d", "kind": "decision", "title": "T",
                   "extra": {"revisit_by": "next week"}}),
            "revisit_by",
        ),
        (
            json!({"action": "create", "collection": "d", "kind": "decision", "title": "T",
                   "extra": {"valid": 3}}),
            "valid",
        ),
    ] {
        let text = format!("{:#}", preflight(&args).unwrap_err());
        assert!(text.contains(says), "{args} -> {text}");
        assert!(!text.contains("requires 'rel_path'"), "{args} -> {text}");
        assert_eq!(text.matches("; ").count(), 1, "{args} -> {text}");
    }
}

#[tokio::test]
async fn an_unknown_collection_names_the_remedy() {
    let tmp = checkout(&[(README, &ledger())]);
    let ctx = mk_ctx(tmp.path());
    let mut args = pick_x(json!({}));
    args["collection"] = json!("nope");

    let text = refusal(&ctx, args).await;

    assert!(text.contains("\"nope\""), "{text}");
    assert!(
        text.contains("pass the address or the name of an existing collection"),
        "{text}"
    );
    assert_nothing_written(tmp.path());
}

#[tokio::test]
async fn a_requirements_toml_rule_is_enforced_on_entry_create() {
    let tmp = checkout(&[
        (README, &ledger()),
        (
            ".codescout/requirements.toml",
            "[[require]]\nkind = \"entry\"\nsections = [\"Decision\"]\nmin_section_chars = 40\n",
        ),
    ]);
    let ctx = mk_ctx(tmp.path());

    let text = refusal(&ctx, pick_x(json!({}))).await;

    assert!(text.contains("## Decision"), "{text}");
    assert_nothing_written(tmp.path());
}

/// The readme exists only in the worktree's checkout: the session reads the schema there and
/// writes the entry there. The worktree is a linked worktree of an opted-in repository, and the
/// main checkout is left as it was.
#[tokio::test]
async fn creates_in_a_worktree_session_from_the_worktrees_schema() {
    let (_tmp, main, worktree, project) = crate::librarian::derived::testkit::linked_worktree(&[]);
    write(&worktree, README, &ledger());
    let main_before = std::fs::read_dir(&main).unwrap().count();
    let ctx = derived_ctx(project);

    let v = call(
        &ctx,
        json!({"collection": "d", "kind": "decision", "title": "Pick X"}),
    )
    .await
    .unwrap();

    assert!(worktree.join(pick_x_rel()).is_file());
    assert!(!main.join(pick_x_rel()).exists());
    assert!(!main.join(DIR).exists());
    assert_eq!(std::fs::read_dir(&main).unwrap().count(), main_before);
    assert_eq!(v["rel_path"], json!(pick_x_rel()), "{v}");
    assert!(v.get("abs_path").is_none(), "{v}");
}

/// The key check lists the checkout from its top level; a project root below it is refused
/// before anything is written.
#[tokio::test]
async fn a_root_below_the_git_top_level_is_refused() {
    let tmp = checkout(&[]);
    let sub = tmp.path().join("sub");
    write(&sub, README, &ledger());
    let ctx = mk_ctx_below(tmp.path(), &sub);

    let text = refusal(&ctx, pick_x(json!({}))).await;

    assert!(text.contains("top level"), "{text}");
    assert_eq!(text.matches("; ").count(), 1, "{text}");
    assert_nothing_written(&sub);
}

/// `doc`'s advertised surface takes `collection` for `create` and is no larger than before:
/// the characters the new key costs come out of the description. The budget gate itself is
/// `server::tests::tool_surface_under_budget`.
#[test]
fn the_advertised_surface_is_net_neutral() {
    let tool = super::artifact::Artifact;
    let schema = tool.input_schema();
    let surface = tool.description().chars().count() + schema.to_string().chars().count();
    println!("doc surface: {surface}");
    let collection = &schema["properties"]["collection"];
    assert_eq!(collection["type"], json!("string"));
    let desc = collection["description"].as_str().unwrap_or_default();
    assert!(desc.starts_with("create: "), "{desc}");
    assert!(
        surface <= DOC_SURFACE_BEFORE_COLLECTION,
        "doc's description + schema grew: {surface} > {DOC_SURFACE_BEFORE_COLLECTION}"
    );
}

/// `doc`'s description plus its serialised schema without `collection`, measured at 0e7c82334.
const DOC_SURFACE_BEFORE_COLLECTION: usize = 19_512;

// ---------------------------------------------------------------------------------------------
// Collection mode: `kind: "collection"` and a `rel_path` make a collection readme.
// ---------------------------------------------------------------------------------------------

const NEW_DIR: &str = "docs/boxes/work/frictions";
const NEW_README: &str = "docs/boxes/work/frictions/readme.md";

/// The schema keys of a valid ledger.
fn ledger_schema() -> Value {
    json!({
        "lifetime": "ledger",
    "entry_kinds": ["friction"],
        "statuses": {"open": "open", "done": "terminal"},
        "initial_status": "open"
    })
}

/// A collection create at `rel_path` with `extra` as the schema keys.
fn collection_at(rel_path: &str, extra: Value) -> Value {
    json!({
        "kind": "collection", "rel_path": rel_path, "title": "Frictions",
        "extra": extra, "body": "What goes wrong while we work.\n"
    })
}

fn new_ledger(extra: Value) -> Value {
    collection_at(NEW_README, extra)
}

/// A refused collection call wrote nothing: none of `dirs` exists.
fn assert_no_collection_written(root: &Path, dirs: &[&str]) {
    for dir in dirs {
        assert!(!root.join(dir).exists(), "{dir} was made");
    }
}

/// One `<problem>; <remedy>` text: exactly one `; `.
fn assert_one_remedy(text: &str) {
    assert_eq!(text.matches("; ").count(), 1, "{text}");
}

#[tokio::test]
async fn creates_a_ledger_collection_that_load_collection_reads() {
    use crate::librarian::lifecycle::collection::load_collection_dir;
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());

    let v = call(&ctx, new_ledger(ledger_schema())).await.unwrap();

    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["collection", "key", "rel_path"], "{v}");
    assert_eq!(
        v["key"],
        json!("work-frictions"),
        "the readme's key `<box>-<collection>`"
    );
    // A collection readme names its own collection by its address, as an entry does: the key keeps
    // the flat-tracker guide sections, which describe augmentations and prefix ledgers, from
    // matching a collection readme (measured on 2026-11-20: without it a create of a readme injected
    // four sections of `tracker-conventions` that tell the reader to declare a ledger and attach an
    // augmentation).
    assert_eq!(v["collection"], json!("work/frictions"));
    assert!(!crate::util::librarian_response::names_path_containing(
        &v,
        "docs/trackers/"
    ));
    assert_eq!(v["rel_path"], json!(NEW_README), "{v}");
    let loaded = load_collection_dir(tmp.path(), NEW_DIR).unwrap();
    assert_eq!(loaded.address.collection.leaf().as_str(), "frictions");
    assert_eq!(loaded.schema().entry_kinds, ["friction"]);

    // The collection takes an entry at once, by its key.
    let entry = call(
        &ctx,
        json!({"collection": "frictions", "kind": "friction", "title": "Slow gate"}),
    )
    .await
    .unwrap();
    assert!(
        entry["rel_path"].as_str().unwrap().contains(NEW_DIR),
        "{entry}"
    );
}

// mutation: let the free-folder check skip every folder, or none; a collection whose verbs were
// copied in first is then refused, or one beside a stray file is made.
#[tokio::test]
async fn a_collection_is_made_beside_its_scripts_folder_and_refused_beside_any_other_file() {
    let tmp = checkout(&[(
        "docs/boxes/work/frictions/scripts/note.py",
        "\"\"\"Note.\"\"\"\n",
    )]);
    let ctx = mk_ctx(tmp.path());
    let v = call(&ctx, new_ledger(ledger_schema())).await.unwrap();
    assert_eq!(v["rel_path"], json!(NEW_README), "{v}");
    for stray in [
        "docs/boxes/work/other/notes.md",
        "docs/boxes/work/other/scripts",
    ] {
        let tmp = checkout(&[(stray, "x\n")]);
        let ctx = mk_ctx(tmp.path());
        let why = refusal(
            &ctx,
            collection_at("docs/boxes/work/other/readme.md", ledger_schema()),
        )
        .await;
        assert!(why.contains("already holds files"), "{stray}: {why}");
    }
}

/// The readme's result is `{key, rel_path, collection}` (E4c2-R6), the entry made in it at once
/// names its path by `rel_path` and not `abs_path`. Neither call writes
/// a row
/// ([`creates_a_ledger_collection_that_load_collection_reads`] has the row).
#[tokio::test]
async fn creates_a_ledger_collection_that_load_collection_reads_on_the_derived_path() {
    use crate::librarian::derived::testkit::opted_in;
    use crate::librarian::lifecycle::collection::load_collection_dir;
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root));

    let v = call(&ctx, new_ledger(ledger_schema())).await.unwrap();

    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["collection", "key", "rel_path"], "{v}");
    assert_eq!(v["key"], json!("work-frictions"));
    assert_eq!(v["rel_path"], json!(NEW_README));
    // The readme names its own collection by its address.
    assert_eq!(v["collection"], json!("work/frictions"));
    assert!(!crate::util::librarian_response::names_path_containing(
        &v,
        "docs/trackers/"
    ));
    let loaded = load_collection_dir(&root, NEW_DIR).unwrap();
    assert_eq!(loaded.address.collection.leaf().as_str(), "frictions");
    assert_eq!(loaded.schema().entry_kinds, ["friction"]);

    let entry = call(
        &ctx,
        json!({"collection": "frictions", "kind": "friction", "title": "Slow gate"}),
    )
    .await
    .unwrap();
    assert!(
        entry.get("abs_path").is_none() && entry.get("id").is_none(),
        "{entry}"
    );
    assert!(
        entry["rel_path"].as_str().unwrap().contains(NEW_DIR),
        "{entry}"
    );
}

#[tokio::test]
async fn a_collection_create_accepts_hot_cap() {
    use crate::librarian::lifecycle::collection::load_collection_dir;
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());
    let mut extra = ledger_schema();
    extra["hot_cap"] = json!(3);

    call(&ctx, new_ledger(extra)).await.unwrap();

    let loaded = load_collection_dir(tmp.path(), NEW_DIR).unwrap();
    assert_eq!(loaded.schema().hot_cap, Some(3));
}

/// A `rel_path` spelled with a `.` component or a doubled separator is written at the canonical
/// path, and the answer names it.
#[tokio::test]
async fn a_non_canonical_rel_path_writes_the_canonical_path() {
    for spelled in [
        "docs/./boxes/work/frictions/readme.md",
        "docs/boxes//work/frictions/readme.md",
    ] {
        let tmp = checkout(&[]);
        let ctx = mk_ctx(tmp.path());

        let v = call(&ctx, collection_at(spelled, ledger_schema()))
            .await
            .unwrap();

        let canonical = tmp.path().join(NEW_README);
        assert!(canonical.is_file(), "{spelled}");
        assert_eq!(v["rel_path"], json!(NEW_README), "{spelled}: {v}");
    }
}

#[tokio::test]
async fn the_readme_has_kind_collection_and_no_id() {
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());

    call(&ctx, new_ledger(ledger_schema())).await.unwrap();

    let text = std::fs::read_to_string(tmp.path().join(NEW_README)).unwrap();
    let (fm, body) = frontmatter::parse(&text).unwrap();
    let fm = fm.unwrap();
    assert_eq!(fm.kind.as_deref(), Some("collection"), "{text}");
    assert_eq!(fm.id, None, "{text}");
    assert!(!text.contains("\nid:"), "{text}");
    assert_eq!(fm.title.as_deref(), Some("Frictions"));
    assert!(body.contains("What goes wrong while we work."), "{body}");
}

#[tokio::test]
async fn a_stream_without_exit_when_is_refused_and_writes_nothing() {
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());
    let dir = "docs/boxes/campaign/campaign";

    let mut schema = ledger_schema();
    schema["lifetime"] = json!("stream");
    let text = refusal(
        &ctx,
        collection_at(&format!("{dir}/readme.md"), schema.clone()),
    )
    .await;

    assert!(text.contains("exit_when"), "{text}");
    assert_one_remedy(&text);
    assert_no_collection_written(tmp.path(), &[dir]);

    // The same schema with its exit condition is a stream.
    schema["exit_when"] = json!("the campaign ships");
    call(&ctx, collection_at(&format!("{dir}/readme.md"), schema))
        .await
        .unwrap();
}

#[tokio::test]
async fn an_unknown_status_class_is_refused() {
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());
    let mut schema = ledger_schema();
    schema["statuses"] = json!({"open": "open", "done": "terminal", "odd": "finished"});

    let text = refusal(&ctx, new_ledger(schema)).await;

    assert!(text.contains("finished"), "{text}");
    assert_one_remedy(&text);
    assert_no_collection_written(tmp.path(), &[NEW_DIR]);
}

#[tokio::test]
async fn several_schema_problems_are_joined_into_one_text() {
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());
    let mut schema = ledger_schema();
    schema["statuses"] = json!({"open": "open", "odd": "finished"});
    schema["review_evry"] = json!("30d");

    let text = refusal(&ctx, new_ledger(schema)).await;

    assert!(text.contains("review_evry"), "{text}");
    assert!(text.contains("finished"), "{text}");
    assert!(text.contains(" | "), "{text}");
    assert_one_remedy(&text);
    assert_no_collection_written(tmp.path(), &[NEW_DIR]);
}

#[tokio::test]
async fn a_nested_path_is_refused() {
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());
    for rel in [
        "docs/boxes/frictions/frictions/files/k/readme.md",
        "docs/boxes/frictions/frictions/notes.md",
        "docs/boxes/frictions/frictions/README.md",
    ] {
        let text = refusal(&ctx, collection_at(rel, ledger_schema())).await;
        assert!(text.contains(rel), "{text}");
        assert_one_remedy(&text);
        assert_no_collection_written(tmp.path(), &[NEW_DIR]);
    }
}

#[tokio::test]
async fn a_collection_inside_a_collection_is_refused() {
    let parent = "docs/boxes/work/frictions/readme.md";
    let tmp = checkout(&[(parent, &ledger())]);
    let ctx = mk_ctx(tmp.path());
    for rel in [
        "docs/boxes/work/frictions/sub/readme.md",
        "docs/boxes/work/frictions/sub/deeper/readme.md",
    ] {
        let text = refusal(&ctx, collection_at(rel, ledger_schema())).await;
        assert!(text.contains("work/frictions"), "{text}");
        assert!(
            text.contains("a collection or a group, never both"),
            "{text}"
        );
        assert_one_remedy(&text);
        assert!(!tmp.path().join(rel).exists(), "{rel} was written");
    }
}

// A collection folder named `files` or `scripts` is placed by no verb: the door refuses it, with the
// reserved-name clause, and writes nothing.
// mutation: drop the reserved-segment arm of `place`.
#[tokio::test]
async fn a_collection_folder_named_files_is_refused() {
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());
    for rel in [
        "docs/boxes/b/files/readme.md",
        "docs/boxes/b/files/c/readme.md",
    ] {
        let text = refusal(&ctx, collection_at(rel, ledger_schema())).await;
        assert!(text.contains(rel), "{text}");
        assert!(
            text.contains("\"files\", a folder name reserved for a box's support files"),
            "{text}"
        );
        assert_one_remedy(&text);
        assert!(!tmp.path().join("docs/boxes/b").exists(), "{rel} wrote");
    }
}

#[tokio::test]
async fn a_readme_in_a_fresh_group_folder_is_accepted() {
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());
    let rel = "docs/boxes/work/evals/cm/readme.md";

    let v = call(&ctx, collection_at(rel, ledger_schema()))
        .await
        .unwrap();

    assert_eq!(v["collection"], json!("work/evals/cm"), "{v}");
    assert_eq!(v["key"], json!("work-evals-cm"), "{v}");
    assert!(tmp.path().join(rel).is_file());
    // A second collection beside it, in the same group, is accepted too.
    let beside = "docs/boxes/work/evals/cl/readme.md";
    call(&ctx, collection_at(beside, ledger_schema()))
        .await
        .unwrap();
    assert!(tmp.path().join(beside).is_file());
}

#[tokio::test]
async fn a_folder_that_already_holds_files_is_refused() {
    let notes = format!("{NEW_DIR}/notes.md");
    let tmp = checkout(&[(&notes, "# Notes\n")]);
    let ctx = mk_ctx(tmp.path());

    let text = refusal(&ctx, new_ledger(ledger_schema())).await;

    assert!(text.contains(NEW_DIR), "{text}");
    assert_one_remedy(&text);
    assert!(!tmp.path().join(NEW_README).exists());
    assert_eq!(
        std::fs::read_to_string(tmp.path().join(&notes)).unwrap(),
        "# Notes\n"
    );
}

#[tokio::test]
async fn an_empty_existing_folder_takes_the_collection() {
    let tmp = checkout(&[]);
    std::fs::create_dir_all(tmp.path().join(NEW_DIR)).unwrap();
    let ctx = mk_ctx(tmp.path());

    call(&ctx, new_ledger(ledger_schema())).await.unwrap();

    assert!(tmp.path().join(NEW_README).is_file());
}

#[tokio::test]
async fn a_path_that_is_not_a_collection_readme_is_refused() {
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());
    for (rel, dir) in [
        // The old layout is no place for a collection.
        ("docs/trackers/ledgers/frictions/readme.md", "docs/trackers"),
        ("docs/frictions/readme.md", "docs/frictions"),
        ("docs/boxes/readme.md", "docs/boxes"),
        // A box readme is made with kind "box".
        ("docs/boxes/work/readme.md", "docs/boxes/work"),
        ("docs/boxes/Bad_Name/frictions/readme.md", "docs/boxes"),
        ("docs/boxes/work/Bad_Name/readme.md", "docs/boxes"),
    ] {
        let text = refusal(&ctx, collection_at(rel, ledger_schema())).await;
        assert!(text.contains(rel), "{text}");
        assert!(text.contains(READMES_AT), "{text}");
        assert_one_remedy(&text);
        assert_no_collection_written(tmp.path(), &[dir]);
    }
}

// ---------------------------------------------------------------------------------------------
// Box mode: `kind: "box"` and a `rel_path` make a box readme.
// ---------------------------------------------------------------------------------------------

const READMES_AT: &str = "docs/boxes/<box>/<collection>/readme.md";
const BOX_README: &str = "docs/boxes/work/readme.md";

fn new_box(extra: Value) -> Value {
    json!({"kind": "box", "rel_path": BOX_README, "title": "Work", "extra": extra})
}

// mutation: drop the old-layout check from `checked_collection` or `box_mode`.
#[tokio::test]
async fn a_collection_or_box_create_on_the_old_layout_is_refused_and_writes_nothing() {
    use crate::librarian::lifecycle::layout::OLD_LAYOUT;
    let tmp = checkout(&[("docs/trackers/ledgers/bugs/readme.md", "x\n")]);
    let ctx = mk_ctx(tmp.path());

    for args in [new_ledger(ledger_schema()), new_box(json!({}))] {
        let text = refusal(&ctx, args).await;
        assert!(text.contains(OLD_LAYOUT), "{text}");
    }

    assert!(
        !tmp.path().join("docs/boxes").exists(),
        "docs/boxes was made"
    );
}

// mutation: render the box readme with an id, another kind or no summary; skip the key check; set
// another catalog kind.
#[tokio::test]
async fn creates_a_box_readme_that_the_box_tree_reads() {
    use crate::librarian::identity::key::Key;
    use crate::librarian::lifecycle::box_folder::parse_box_readme;
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());

    let v = call(&ctx, new_box(json!({"summary": "What we do."})))
        .await
        .unwrap();

    assert_eq!(v["key"], json!("work"), "{v}");
    assert_eq!(v["box"], json!("work"), "{v}");
    assert_eq!(v["rel_path"], json!(BOX_README), "{v}");
    let text = std::fs::read_to_string(tmp.path().join(BOX_README)).unwrap();
    let parsed = parse_box_readme(Key::parse("work").unwrap(), &text)
        .unwrap_or_else(|e| panic!("{e}: {text}"));
    assert_eq!(parsed.title, "Work");
    assert_eq!(parsed.summary.as_deref(), Some("What we do."));
    assert!(!text.contains("\nid:"), "{text}");
}

/// The box key is checked against every key of the checkout, as a collection's is.
#[tokio::test]
async fn a_box_key_another_document_holds_is_refused() {
    let held = "docs/notes/work.md";
    let tmp = checkout(&[(held, "# Work\n")]);
    let ctx = mk_ctx(tmp.path());

    let text = refusal(&ctx, new_box(json!({}))).await;

    assert!(text.contains(held), "names the holder: {text}");
    assert!(text.contains(BOX_README), "names the new path: {text}");
    assert_one_remedy(&text);
    assert!(!tmp.path().join(BOX_README).exists());
}

#[tokio::test]
async fn a_box_call_refuses_what_a_box_readme_has_no_place_for() {
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());
    let at = |rel: &str| {
        let mut args = new_box(json!({}));
        args["rel_path"] = json!(rel);
        args
    };
    for (args, says) in [
        (at(NEW_README), NEW_README),
        (at("docs/boxes/Bad_Name/readme.md"), "Bad_Name"),
        (at("docs/work/readme.md"), "docs/boxes/<box>/readme.md"),
        (new_box(json!({"lifetime": "ledger"})), "lifetime"),
        (new_box(json!({"summary": "two\nlines"})), "summary"),
        (new_box(json!({"summary": ["a"]})), "summary"),
    ] {
        let text = refusal(&ctx, args.clone()).await;
        assert!(text.contains(says), "{args} -> {text}");
        assert_one_remedy(&text);
    }
    assert!(!tmp.path().join("docs").exists());
    // `body` is optional, and a call with no title is refused before anything is read.
    let pre = format!(
        "{:#}",
        preflight(&json!({"action": "create", "kind": "box", "rel_path": BOX_README})).unwrap_err()
    );
    assert!(
        pre.contains("`title`") && !pre.contains("missing field"),
        "{pre}"
    );
}

/// A box that has a readme keeps it: the call is refused and the file is unchanged.
#[tokio::test]
async fn a_box_that_has_a_readme_is_refused() {
    let mine = "---\nkind: box\ntitle: Mine\n---\n";
    let tmp = checkout(&[("docs/boxes/work/README.md", mine)]);
    let ctx = mk_ctx(tmp.path());

    let text = refusal(&ctx, new_box(json!({}))).await;

    assert!(text.contains("readme already"), "{text}");
    assert_one_remedy(&text);
    assert!(!tmp.path().join(BOX_README).exists());
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("docs/boxes/work/README.md")).unwrap(),
        mine
    );
}

#[tokio::test]
async fn a_path_with_a_parent_component_is_refused() {
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());

    let text = refusal(
        &ctx,
        collection_at(
            "docs/boxes/work/../work/frictions/readme.md",
            ledger_schema(),
        ),
    )
    .await;

    assert!(text.contains(".."), "{text}");
    assert_no_collection_written(tmp.path(), &[NEW_DIR]);
}

#[tokio::test]
async fn a_readme_key_equal_to_an_existing_stem_is_refused() {
    let issue = "docs/issues/work-frictions.md";
    let tmp = checkout(&[(issue, "# BUG: x\n")]);
    let ctx = mk_ctx(tmp.path());

    let text = refusal(&ctx, new_ledger(ledger_schema())).await;

    assert!(text.contains(issue), "names the other path: {text}");
    assert!(text.contains(NEW_README), "names the new path: {text}");
    assert_one_remedy(&text);
    assert_no_collection_written(tmp.path(), &[NEW_DIR]);
}

const KEY_SPACE: &str = ".codescout/key-space.toml";
const TEMPLATE_FILE: &str = ".codescout/box/templates/work-frictions.md";

/// A path under an excluded subtree holds no key (`.codescout/key-space.toml`, the rule the key gate
/// reads), so a collection may take the stem of a template file.
#[tokio::test]
async fn a_key_equal_to_a_stem_under_an_excluded_subtree_is_allowed() {
    let tmp = checkout(&[
        (KEY_SPACE, "exclude = [\".codescout/box/templates\"]\n"),
        (TEMPLATE_FILE, "---\nlifetime: ledger\n---\n"),
    ]);
    let ctx = mk_ctx(tmp.path());

    call(&ctx, new_ledger(ledger_schema())).await.unwrap();

    assert!(tmp.path().join(NEW_README).is_file());
    assert!(tmp.path().join(TEMPLATE_FILE).is_file());
}

/// The exclusion is by subtree: the same stem anywhere else still holds the key.
#[tokio::test]
async fn the_same_stem_outside_the_excluded_subtree_is_still_refused() {
    let other = "docs/notes/work-frictions.md";
    let tmp = checkout(&[
        (KEY_SPACE, "exclude = [\".codescout/box/templates\"]\n"),
        (TEMPLATE_FILE, "---\nlifetime: ledger\n---\n"),
        (other, "# Notes\n"),
    ]);
    let ctx = mk_ctx(tmp.path());

    let text = refusal(&ctx, new_ledger(ledger_schema())).await;

    assert!(text.contains(other), "names the holder: {text}");
    assert!(!text.contains(TEMPLATE_FILE), "{text}");
    assert_no_collection_written(tmp.path(), &[NEW_DIR]);
}

/// With no `key-space.toml` nothing is outside the key space: the template file holds its key.
#[tokio::test]
async fn without_a_key_space_file_a_template_stem_still_holds_its_key() {
    let tmp = checkout(&[(TEMPLATE_FILE, "---\nlifetime: ledger\n---\n")]);
    let ctx = mk_ctx(tmp.path());

    let text = refusal(&ctx, new_ledger(ledger_schema())).await;

    assert!(text.contains(TEMPLATE_FILE), "names the holder: {text}");
    assert_one_remedy(&text);
    assert_no_collection_written(tmp.path(), &[NEW_DIR]);
}

/// A key-space file that does not parse is read as an empty key space (operator ruling
/// 2026-11-22): every path then counts, so the door is only stricter than the gate. With no other
/// document holding the key, the create goes through, so a half-edited file of a peer does not
/// stop every create in a shared checkout.
#[tokio::test]
async fn a_malformed_key_space_file_with_no_holder_does_not_stop_a_create() {
    let tmp = checkout(&[(KEY_SPACE, "exclude = [\n")]);
    let ctx = mk_ctx(tmp.path());

    call(&ctx, new_ledger(ledger_schema())).await.unwrap();

    assert!(tmp.path().join(NEW_README).is_file());
}

/// With the same malformed file, a path the valid file would exclude counts as a holder, so the
/// door refuses. The refusal names the holder and the file that could not be read.
#[tokio::test]
async fn a_malformed_key_space_file_names_itself_when_a_holder_stops_the_create() {
    let tmp = checkout(&[
        (KEY_SPACE, "exclude = [\n"),
        (TEMPLATE_FILE, "---\nlifetime: ledger\n---\n"),
    ]);
    let ctx = mk_ctx(tmp.path());

    let text = refusal(&ctx, new_ledger(ledger_schema())).await;

    assert!(text.contains(TEMPLATE_FILE), "names the holder: {text}");
    assert!(
        text.contains(KEY_SPACE),
        "names the unreadable file: {text}"
    );
    assert_one_remedy(&text);
    assert_no_collection_written(tmp.path(), &[NEW_DIR]);
}

#[tokio::test]
async fn a_title_with_a_newline_or_no_text_is_refused() {
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());
    for title in ["Frictions\nand more", "Frictions\r", "   "] {
        let mut args = new_ledger(ledger_schema());
        args["title"] = json!(title);
        let text = refusal(&ctx, args.clone()).await;
        assert!(text.contains("title"), "{title:?}: {text}");
        assert_one_remedy(&text);
        args["action"] = json!("create");
        let pre = format!("{:#}", preflight(&args).unwrap_err());
        assert_eq!(pre, text, "preflight gives the same refusal");
        assert_no_collection_written(tmp.path(), &[NEW_DIR]);
    }
}

#[tokio::test]
async fn title_id_and_kind_in_extra_name_their_own_remedy() {
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());
    for key in ["title", "id", "kind"] {
        let mut schema = ledger_schema();
        schema[key] = json!("x");
        let text = refusal(&ctx, new_ledger(schema)).await;
        assert!(text.contains(&format!("extra.{key}")), "{key}: {text}");
        assert_one_remedy(&text);
        assert_no_collection_written(tmp.path(), &[NEW_DIR]);
    }
}

#[tokio::test]
async fn a_collection_takes_no_owners_topic_time_scope_augment_status_or_tags() {
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());
    for (key, value) in [
        ("owners", json!(["me"])),
        ("topic", json!("t")),
        ("time_scope", json!("2026-W46")),
        ("augment", json!({"prompt": "p"})),
        ("status", json!("done")),
        ("tags", json!(["t"])),
    ] {
        let mut args = new_ledger(ledger_schema());
        args[key] = value;
        let text = refusal(&ctx, args.clone()).await;
        assert!(text.contains(key), "{key}: {text}");
        assert_one_remedy(&text);
        args["action"] = json!("create");
        let pre = format!("{:#}", preflight(&args).unwrap_err());
        assert_eq!(pre, text, "preflight gives the same refusal");
    }
    assert_no_collection_written(tmp.path(), &[NEW_DIR]);
}

#[test]
fn a_collection_call_without_rel_path_or_title_is_refused_by_preflight() {
    for (args, says) in [
        (
            json!({"action": "create", "kind": "collection", "title": "T"}),
            "`rel_path`",
        ),
        (
            json!({"action": "create", "kind": "collection", "rel_path": NEW_README}),
            "`title`",
        ),
    ] {
        let text = format!("{:#}", preflight(&args).unwrap_err());
        assert!(text.contains(says), "{args} -> {text}");
        assert!(!text.contains("missing field"), "{args} -> {text}");
        assert_one_remedy(&text);
    }
    // `body` is optional: the readme prose may be empty.
    preflight(&json!({
        "action": "create", "kind": "collection", "rel_path": NEW_README, "title": "T"
    }))
    .unwrap();
}

#[tokio::test]
async fn a_collection_create_obeys_requirements_toml() {
    let tmp = checkout(&[(
        ".codescout/requirements.toml",
        "[[require]]\nkind = \"collection\"\nsections = [\"Purpose\"]\nmin_section_chars = 40\n",
    )]);
    let ctx = mk_ctx(tmp.path());

    let text = refusal(&ctx, new_ledger(ledger_schema())).await;

    assert!(text.contains("## Purpose"), "{text}");
    assert_no_collection_written(tmp.path(), &[NEW_DIR]);
}

#[tokio::test]
async fn a_root_below_the_git_top_level_refuses_a_collection() {
    let tmp = checkout(&[]);
    let sub = tmp.path().join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    let ctx = mk_ctx_below(tmp.path(), &sub);

    let text = refusal(&ctx, new_ledger(ledger_schema())).await;

    assert!(text.contains("top level"), "{text}");
    assert_one_remedy(&text);
    assert_no_collection_written(&sub, &[NEW_DIR]);
}

#[tokio::test]
async fn a_collection_with_tags_is_refused_and_names_doc_update() {
    let tmp = checkout(&[]);
    let ctx = mk_ctx(tmp.path());
    let mut args = new_ledger(ledger_schema());
    args["tags"] = json!(["cluster/friction"]);

    let text = refusal(&ctx, args).await;

    assert!(text.contains("tags"), "{text}");
    assert!(text.contains("doc(update)"), "names the remedy: {text}");
    assert_one_remedy(&text);
    assert_no_collection_written(tmp.path(), &[NEW_DIR]);
}

/// The remedy the tags refusal names works: `doc(update)` on a created collection's readme sets
/// the tags in the file, and the readme still loads as the same collection.
#[tokio::test]
async fn doc_update_sets_tags_on_a_created_collection() {
    use crate::librarian::lifecycle::collection::load_collection_dir;
    let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
    let ctx = derived_ctx(plain(&root));
    call(&ctx, new_ledger(ledger_schema())).await.unwrap();
    let id = crate::librarian::identity::key::key_of(NEW_README)
        .unwrap()
        .as_str()
        .to_string();

    super::update::call(
        &ctx,
        json!({"id": id, "patch": {"tags": ["cluster/friction"]}}),
    )
    .await
    .unwrap();

    let text = std::fs::read_to_string(root.join(NEW_README)).unwrap();
    let (fm, _) = frontmatter::parse(&text).unwrap();
    assert_eq!(fm.unwrap().tags, ["cluster/friction"], "{text}");
    let loaded = load_collection_dir(&root, NEW_DIR).unwrap();
    assert_eq!(loaded.schema().entry_kinds, ["friction"]);
}

#[tokio::test]
async fn a_created_entry_carries_one_created_log_item() {
    let tmp = checkout(&[(README, &ledger())]);
    let ctx = mk_ctx(tmp.path());

    call(&ctx, pick_x(json!({}))).await.unwrap();

    let text = std::fs::read_to_string(tmp.path().join(pick_x_rel())).unwrap();
    let fm = frontmatter::parse(&text).unwrap().0.unwrap();
    let log = fm
        .extra
        .get("log")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("no log list: {text}"));
    assert_eq!(log.len(), 1, "{text}");
    let item = log[0].as_str().unwrap();
    assert!(
        item.starts_with(&format!("{} open created codescout:", today())),
        "{item}"
    );
}

// ---- the `ref` gate --------------------------------------------------------------------------

/// The ledger `d` whose field `case` is a `ref` to the collection `cases`.
const REF_LEDGER: &str = "---\ntitle: Decisions\nlifetime: ledger\nentry_kinds: [decision]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nfields:\n  case: {type: ref, to: cases}\n---\n\n# Decisions\n";
const CASES_README: &str = "docs/boxes/d/cases/readme.md";
const CASES: &str = "---\ntitle: Cases\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n";
/// The one entry of `cases`, key `2026-11-01-a`.
const CASE_A: &str = "docs/boxes/d/cases/2026-11-01-a.md";
const CASE_A_TEXT: &str = "---\nentry_kind: f\ntitle: A\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\n---\n";

/// The refusal of a `case` value that names no entry of `cases`: the one `RefProblem` text.
const NO_ENTRY: &str = "case: \"2026-11-09-nope\" is no entry of collection cases; give the key of an entry of cases, as `codescout box cases list` shows it";

fn ref_checkout() -> TempDir {
    checkout(&[
        (README, REF_LEDGER),
        (CASES_README, CASES),
        (CASE_A, CASE_A_TEXT),
    ])
}

// mutation: drop the ref gate from `entry_mode`, or run it after `write_new`.
#[tokio::test]
async fn entry_mode_refuses_a_ref_that_names_no_entry_and_writes_nothing() {
    let tmp = ref_checkout();
    let ctx = mk_ctx(tmp.path());

    let text = refusal(&ctx, pick_x(json!({"case": "2026-11-09-nope"}))).await;

    assert_eq!(text, NO_ENTRY);
    assert_nothing_written(tmp.path());
}

// mutation: store the value as sent instead of `Evaluated.fields`; leave `understood` out of the
// answer, or add it when it is empty.
#[tokio::test]
async fn entry_mode_stores_the_bare_key_of_a_wrapped_one() {
    let tmp = ref_checkout();
    let ctx = mk_ctx(tmp.path());

    let v = call(&ctx, pick_x(json!({"case": "[[2026-11-01-a]]"})))
        .await
        .unwrap();

    assert_eq!(
        v["understood"],
        json!(["case: [[2026-11-01-a]] read as 2026-11-01-a"]),
        "{v}"
    );
    let text = std::fs::read_to_string(tmp.path().join(pick_x_rel())).unwrap();
    let fm = frontmatter::parse(&text).unwrap().0.unwrap();
    assert_eq!(fm.extra.get("case"), Some(&json!("2026-11-01-a")), "{text}");

    // A bare key holds and the answer says nothing more.
    let v = call(
        &ctx,
        json!({
            "collection": "d", "kind": "decision", "title": "Pick Y",
            "extra": {"case": "2026-11-01-a"}
        }),
    )
    .await
    .unwrap();
    assert!(v.get("understood").is_none(), "{v}");
}
