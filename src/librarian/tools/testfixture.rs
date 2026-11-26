//! Git fixtures shared by the librarian tool tests: a real repository with one commit, and one
//! with a registered linked worktree, both made by git itself rather than faked; and the context
//! of a session that reads an opted-in checkout's derived index (`plain`, `derived_ctx`).

use std::path::PathBuf;
use tempfile::TempDir;

/// A real git repo with one real commit, so resolution is genuine rather than mocked.
pub(crate) fn git_fixture_with_commit() -> (TempDir, PathBuf, String) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("repo");
    std::fs::create_dir_all(&root).unwrap();
    let repo = git2::Repository::init(&root).unwrap();
    let mut config = repo.config().unwrap();
    config.set_str("user.name", "Test").unwrap();
    config.set_str("user.email", "test@test.com").unwrap();
    std::fs::write(root.join("a.txt"), "hello").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(std::path::Path::new("a.txt")).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let sig = repo.signature().unwrap();
    let sha = repo
        .commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
        .unwrap()
        .to_string();
    (tmp, root, sha)
}

/// A real repo (one commit, so a worktree can be added) whose `.worktrees/` holds one
/// REGISTERED linked worktree, `registered`, made by git itself rather than faked, so the
/// registration a reader sees is the one `git worktree add` writes. Returns the temp dir, the
/// main checkout and the worktree.
pub(crate) fn repo_with_worktree() -> (TempDir, PathBuf, PathBuf) {
    let (tmp, root, _sha) = git_fixture_with_commit();
    let wt_parent = root.join(".worktrees");
    std::fs::create_dir_all(&wt_parent).unwrap();
    let worktree = wt_parent.join("registered");
    let repo = git2::Repository::open(&root).unwrap();
    repo.worktree("registered", &worktree, None).unwrap();
    (tmp, root, worktree)
}

/// [`repo_with_worktree`] without the worktree's path.
pub(crate) fn repo_with_registered_worktree() -> (TempDir, PathBuf) {
    let (tmp, root, _worktree) = repo_with_worktree();
    (tmp, root)
}
/// The session's project in a plain checkout at `root`: the project is the git root, with no
/// main checkout and no umbrella.
pub(crate) fn plain(root: &std::path::Path) -> crate::librarian::current_project::CurrentProject {
    crate::librarian::current_project::CurrentProject {
        abs_path: root.to_path_buf(),
        git_root: root.to_path_buf(),
        main_root: None,
        umbrella: None,
    }
}

/// A context that reads `project`'s derived index, its old catalog holding `rows`, with the git
/// root as the one catalog root `r` (`doc(create)` names it). `project` must be a temp directory
/// that is its own opted-in repository (`derived::testkit::opted_in`).
pub(crate) fn derived_ctx(
    project: crate::librarian::current_project::CurrentProject,
    rows: &[crate::librarian::catalog::artifact::ArtifactRow],
) -> super::ToolContext {
    let cat = crate::librarian::catalog::Catalog::open_in_memory().unwrap();
    for row in rows {
        crate::librarian::catalog::artifact::upsert(&cat, row).unwrap();
    }
    let ctx = super::TestToolContextBuilder::new(cat)
        .with_root(crate::librarian::workspace::Root {
            name: "r".into(),
            path: project.git_root.clone(),
        })
        .with_current_project(std::sync::Arc::new(project))
        .with_derived_reads()
        .build();
    assert!(
        super::derived_checkout(&ctx).unwrap().is_some(),
        "precondition: the context reads the checkout's derived index"
    );
    ctx
}
/// The id E3's rule gives the file `rel` under `root`.
pub(crate) fn id_at(root: &std::path::Path, rel: &str) -> String {
    crate::librarian::ids::artifact_id_from_abs(&root.join(rel))
}

/// The commit time of `HEAD` in `root`, in milliseconds.
pub(crate) fn head_ms(root: &std::path::Path) -> i64 {
    let seconds: i64 =
        crate::librarian::derived::testkit::git(root, &["log", "-1", "--format=%ct"])
            .trim()
            .parse()
            .unwrap();
    seconds * 1000
}
/// Make the derived index of the checkout at `root` refuse every open, deterministically: its side
/// files removed and the catalog path holding bytes that are not a database, so `open_fresh` refuses
/// with "the derived index of this checkout cannot be opened: ..." (`schema::open` answers
/// `NotADatabase`). Returns the bytes written.
pub(crate) fn break_derived_index(root: &std::path::Path) -> Vec<u8> {
    use crate::librarian::derived::guard::CATALOG_NAMES;
    for name in CATALOG_NAMES {
        match std::fs::remove_file(root.join(name)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => panic!("removing {name}: {e}"),
        }
    }
    let path = crate::librarian::derived::schema::derived_catalog_in(root);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let bytes = vec![b'x'; 4096];
    std::fs::write(&path, &bytes).unwrap();
    bytes
}

/// The text every call over a [`break_derived_index`]-ed checkout is refused with.
pub(crate) const BROKEN_INDEX_REFUSAL: &str = "the derived index of this checkout cannot be opened";

/// The row the old indexer makes for the file `rel` under `root` (`OldRowFacts`), not inserted.
pub(crate) fn indexed_row(
    root: &std::path::Path,
    rel: &str,
) -> crate::librarian::catalog::artifact::ArtifactRow {
    let reader = super::TestToolContextBuilder::new(
        crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
    )
    .with_current_project(std::sync::Arc::new(plain(root)))
    .build();
    super::old_row::OldRowFacts::read(&reader, &root.join(rel), rel, "repo")
        .unwrap()
        .new_row()
}

/// No text names `reindex`, a temp directory, or any of `paths` in either spelling.
pub(crate) fn assert_names_no_path(texts: &[String], paths: &[&std::path::Path]) {
    for msg in texts {
        assert!(!msg.contains("reindex"), "{msg}");
        for path in paths {
            for spelled in [
                path.display().to_string(),
                crate::util::fs::to_forward_slash(path),
            ] {
                assert!(!msg.contains(&spelled), "names a path: {msg}");
            }
        }
        assert!(!msg.contains("/tmp") && !msg.contains("/dev/shm"), "{msg}");
    }
}

/// Make the file at `path` read-only; `false` when this user can write it anyway (root), so a
/// refused write cannot be set up, the file then made writable again.
pub(crate) fn make_read_only(path: &std::path::Path) -> bool {
    let mut perms = std::fs::metadata(path).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(path, perms).unwrap();
    if std::fs::OpenOptions::new().write(true).open(path).is_ok() {
        make_writable(path);
        return false;
    }
    true
}

/// Undo [`make_read_only`].
#[allow(clippy::permissions_set_readonly_false)]
pub(crate) fn make_writable(path: &std::path::Path) {
    let mut perms = std::fs::metadata(path).unwrap().permissions();
    perms.set_readonly(false);
    std::fs::set_permissions(path, perms).unwrap();
}

/// One way a write takes the old arm ([`old_arm_legs`]): its label, the temp dir that holds it, the
/// checkout whose files the old catalog holds rows for (the main checkout for the worktree leg),
/// and the session's context. The worktree leg's session root is `ctx.current_project`'s git root.
pub(crate) struct OldArmLeg {
    pub label: &'static str,
    /// Held so the leg's directories live as long as the leg.
    #[allow(dead_code)]
    pub tmp: TempDir,
    pub root: PathBuf,
    pub ctx: super::ToolContext,
}

/// The three ways a write takes the old arm, each with `files` committed and a row per file as the
/// old indexer makes it (`OldRowFacts`, a minted slug): a checkout that has not opted in; an
/// opted-in one with the rollback switch set; a linked worktree of an opted-in repository with the
/// switch set, its rows those of the main checkout. Each context reads derived as production does
/// and holds an in-memory vector store.
pub(crate) fn old_arm_legs(files: &[(&str, &str)]) -> [OldArmLeg; 3] {
    use crate::librarian::derived::testkit::{committed_checkout, linked_worktree, opted_in};

    let not_opted = {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        committed_checkout(&root, files);
        let project = plain(&root);
        old_arm_leg("not opted in", tmp, root, project, false, files)
    };
    let switch = {
        let (tmp, root) = opted_in(files);
        let project = plain(&root);
        old_arm_leg("opted in, writes off", tmp, root, project, true, files)
    };
    let worktree = {
        let (tmp, main, _wt, project) = linked_worktree(files);
        old_arm_leg(
            "linked worktree, writes off",
            tmp,
            main,
            project,
            true,
            files,
        )
    };
    [not_opted, switch, worktree]
}

fn old_arm_leg(
    label: &'static str,
    tmp: TempDir,
    root: PathBuf,
    project: crate::librarian::current_project::CurrentProject,
    writes_off: bool,
    files: &[(&str, &str)],
) -> OldArmLeg {
    use crate::librarian::catalog::{artifact, Catalog};

    let cat = Catalog::open_in_memory().unwrap();
    let reader = super::TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_current_project(std::sync::Arc::new(plain(&root)))
        .build();
    for (rel, _) in files {
        let facts =
            super::old_row::OldRowFacts::read(&reader, &root.join(rel), rel, "repo").unwrap();
        let row = facts.new_row();
        artifact::insert_new(&cat, &row).unwrap();
        artifact::ensure_slug(&cat.conn, &row.id).unwrap();
    }
    let mut builder = super::TestToolContextBuilder::new(cat)
        .with_root(crate::librarian::workspace::Root {
            name: "r".into(),
            path: project.git_root.clone(),
        })
        .with_current_project(std::sync::Arc::new(project))
        .with_derived_reads()
        .with_artifact_store(std::sync::Arc::new(
            crate::librarian::artifact_store::test_support::InMemoryArtifactStore::default(),
        ));
    if writes_off {
        builder = builder.with_derived_writes_off();
    }
    let ctx = builder.build();
    assert!(
        super::derived_writes_open(&ctx).unwrap().is_none(),
        "precondition ({label}): the write takes the old arm"
    );
    OldArmLeg {
        label,
        tmp,
        root,
        ctx,
    }
}

/// The old-catalog tables a document write can touch.
const SNAPSHOT_TABLES: [&str; 7] = [
    "artifact",
    "events",
    "event_edges",
    "artifact_link",
    "artifact_augmentation",
    "entry_reservation",
    "entry_cite",
];

/// Every row of the tables a document write can touch, one line per row, sorted per table, so two
/// checkouts' catalogs compare as text: `root` is `<root>`, a row id is `<id:path>` with the row's
/// path (root replaced), a ULID is `<ulid>`, and a time column (`*_at`, `*_ms`, `*_since`,
/// `file_mtime`) is `<t>`, whether it stores a number or text (`artifact_augmentation`'s times are
/// ISO text).
pub(crate) fn catalog_snapshot(ctx: &super::ToolContext, root: &std::path::Path) -> String {
    let cat = ctx.catalog.lock();
    let root_s = root.display().to_string();
    let ids: Vec<(String, String)> = {
        let mut stmt = cat
            .conn
            .prepare("SELECT id, abs_path FROM artifact")
            .unwrap();
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        rows.into_iter()
            .map(|(id, path)| (id, format!("<id:{}>", path.replace(&root_s, "<root>"))))
            .collect()
    };
    let ulid = regex::Regex::new(r"\b[0-9A-HJKMNP-TV-Z]{26}\b").unwrap();
    let mask = |text: &str| -> String {
        let mut text = text.to_string();
        for (id, label) in &ids {
            text = text.replace(id, label);
        }
        let text = text.replace(&root_s, "<root>");
        ulid.replace_all(&text, "<ulid>").into_owned()
    };
    let is_time = |name: &str| {
        name.ends_with("_at")
            || name.ends_with("_ms")
            || name.ends_with("_since")
            || name == "file_mtime"
    };
    let mut out = String::new();
    for table in SNAPSHOT_TABLES {
        let mut stmt = cat.conn.prepare(&format!("SELECT * FROM {table}")).unwrap();
        let names: Vec<String> = stmt.column_names().iter().map(|n| n.to_string()).collect();
        let mut rows = stmt
            .query_map([], |r| {
                let mut cells = Vec::with_capacity(names.len());
                for (i, name) in names.iter().enumerate() {
                    use rusqlite::types::ValueRef;
                    let value = match r.get_ref(i)? {
                        ValueRef::Null => "null".to_string(),
                        ValueRef::Integer(_) | ValueRef::Real(_) | ValueRef::Text(_)
                            if is_time(name) =>
                        {
                            "<t>".to_string()
                        }
                        ValueRef::Integer(n) => n.to_string(),
                        ValueRef::Real(f) => f.to_string(),
                        ValueRef::Text(t) => mask(&String::from_utf8_lossy(t)),
                        ValueRef::Blob(b) => format!("<blob {}>", b.len()),
                    };
                    cells.push(format!("{name}={value}"));
                }
                Ok(cells.join(", "))
            })
            .unwrap()
            .collect::<Result<Vec<String>, _>>()
            .unwrap();
        rows.sort();
        out.push_str(&format!("[{table}]\n"));
        for row in rows {
            out.push_str(&row);
            out.push('\n');
        }
    }
    out
}

/// An umbrella of two checkouts under one temp dir: `checkout`, opted in with `files` committed,
/// and `sibling`, a repository that has not opted in. Returns the temp dir, the opted-in root and
/// a context whose session is the opted-in checkout, reading derived, its old catalog empty.
pub(crate) fn mixed_umbrella(files: &[(&str, &str)]) -> (TempDir, PathBuf, super::ToolContext) {
    use crate::librarian::derived::guard::IGNORE_LINE;
    use crate::librarian::derived::testkit::committed_checkout;

    let tmp = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(tmp.path()).unwrap();
    let root = base.join("checkout");
    let sibling = base.join("sibling");
    let ignore = format!("{IGNORE_LINE}\n");
    let mut all = vec![(".gitignore", ignore.as_str())];
    all.extend_from_slice(files);
    committed_checkout(&root, &all);
    committed_checkout(&sibling, &[("docs/sibling.md", "# Sibling\n")]);
    let project = crate::librarian::current_project::CurrentProject {
        umbrella: Some("u".into()),
        ..plain(&root)
    };
    let ctx = super::TestToolContextBuilder::new(
        crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
    )
    .with_root(crate::librarian::workspace::Root {
        name: "r".into(),
        path: root.clone(),
    })
    .with_umbrellas(vec![crate::librarian::workspace::Umbrella {
        name: "u".into(),
        members: vec![root.clone(), sibling],
    }])
    .with_current_project(std::sync::Arc::new(project))
    .with_derived_reads()
    .build();
    (tmp, root, ctx)
}

/// A repository that has not opted in, `<temp dir>/sibling` with one document committed: the other
/// member of a mixed umbrella ([`in_mixed_umbrella`]).
pub(crate) fn sibling_repo() -> (TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let sibling = std::fs::canonicalize(tmp.path()).unwrap().join("sibling");
    crate::librarian::derived::testkit::committed_checkout(
        &sibling,
        &[("docs/sibling.md", "# Sibling\n")],
    );
    (tmp, sibling)
}

/// An umbrella `u` of the checkout at `root` and a second member that has no git repository (a path
/// that does not exist), so the checkout's old-catalog rows are kept (`old_rows_maintained`: a
/// member with no repository keeps them, E6b-R18), with no directory to hold. For a test that has
/// no temp dir to give [`in_mixed_umbrella`]'s sibling.
pub(crate) fn rows_kept_umbrella(
    root: &std::path::Path,
) -> Vec<crate::librarian::workspace::Umbrella> {
    vec![crate::librarian::workspace::Umbrella {
        name: "u".into(),
        members: vec![
            root.to_path_buf(),
            PathBuf::from("/no-such-member-of-an-umbrella"),
        ],
    }]
}

/// [`derived_ctx`] in an umbrella `u` whose other member ([`sibling_repo`], in the returned temp
/// dir) has not opted in, so the checkout's old-catalog rows are kept (E6b-R18), as in
/// [`mixed_umbrella`]. The member is the main checkout of a linked-worktree `project`, else its git
/// root.
pub(crate) fn in_mixed_umbrella(
    project: crate::librarian::current_project::CurrentProject,
    rows: &[crate::librarian::catalog::artifact::ArtifactRow],
) -> (TempDir, super::ToolContext) {
    let (tmp, sibling) = sibling_repo();
    let member = project
        .main_root
        .clone()
        .unwrap_or_else(|| project.git_root.clone());
    let project = crate::librarian::current_project::CurrentProject {
        umbrella: Some("u".into()),
        ..project
    };
    let cat = crate::librarian::catalog::Catalog::open_in_memory().unwrap();
    for row in rows {
        crate::librarian::catalog::artifact::upsert(&cat, row).unwrap();
    }
    let git_root = project.git_root.clone();
    let ctx = super::TestToolContextBuilder::new(cat)
        .with_root(crate::librarian::workspace::Root {
            name: "r".into(),
            path: git_root.clone(),
        })
        .with_umbrellas(vec![crate::librarian::workspace::Umbrella {
            name: "u".into(),
            members: vec![member, sibling],
        }])
        .with_current_project(std::sync::Arc::new(project))
        .with_derived_reads()
        .build();
    assert!(
        super::row_upkeep::old_rows_maintained(&ctx, &git_root),
        "precondition: a mixed umbrella keeps the checkout's rows"
    );
    (tmp, ctx)
}

#[test]
fn repo_with_worktree_gives_a_worktree_git_has_registered() {
    let (_tmp, main, worktree) = repo_with_worktree();
    let repo = git2::Repository::open(&main).unwrap();
    let names = repo.worktrees().unwrap();
    assert_eq!(
        names.iter().flatten().collect::<Vec<_>>(),
        vec!["registered"]
    );
    assert_eq!(
        repo.find_worktree("registered")
            .unwrap()
            .path()
            .canonicalize()
            .unwrap(),
        worktree.canonicalize().unwrap()
    );
    assert!(
        worktree.join("a.txt").is_file(),
        "the worktree is checked out"
    );
}

#[test]
fn catalog_snapshot_masks_a_time_column_stored_as_text() {
    use crate::librarian::catalog::augmentation::{self, AugmentationRow};
    use crate::librarian::catalog::{artifact, Catalog};

    let root = std::path::Path::new("/checkout");
    let snapshot_with = |created_at: &str| {
        let cat = Catalog::open_in_memory().unwrap();
        let row = artifact::TestArtifactRowBuilder::new(&id_at(root, "docs/t.md"))
            .with_abs_path(root.join("docs/t.md"))
            .build();
        artifact::upsert(&cat, &row).unwrap();
        augmentation::upsert(
            &cat,
            &AugmentationRow {
                artifact_id: row.id.clone(),
                prompt: "p".into(),
                params: "{}".into(),
                last_refreshed_at: None,
                refresh_count: 0,
                created_at: created_at.into(),
                updated_at: "2026-01-01T00:00:00.000Z".into(),
                render_template: None,
                params_schema: None,
                append_mode: false,
                history_cap: None,
                entry_collection: None,
                refreshed_at_commit: None,
            },
        )
        .unwrap();
        let ctx = super::TestToolContextBuilder::new(cat).build();
        catalog_snapshot(&ctx, root)
    };

    let first = snapshot_with("2026-01-01T00:00:00.000Z");
    let second = snapshot_with("2026-11-23T12:34:56.789Z");

    assert!(first.contains("created_at=<t>"), "{first}");
    assert_eq!(first, second);
}
