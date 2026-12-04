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
    rows: &[crate::librarian::preview::row::ArtifactRow],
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
) -> crate::librarian::preview::row::ArtifactRow {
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
    .build();
    (tmp, root, ctx)
}

/// An umbrella `u` of the checkout at `root` and a second member that has no git repository (a path
/// that does not exist), with no directory to hold. For a test that has no temp dir to give a
/// sibling member.
pub(crate) fn umbrella_with_a_missing_member(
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

/// The old-catalog rows the old indexer made for every markdown file below `root` (the walk's
/// standard filters, so hidden paths and ignored files get none), as a seed for a test whose
/// subject is not the walk: each row has the id `artifact_id_from_abs` of the file's path and the
/// kind, status, title, owners, tags, topic and time scope `derive_metadata` gives it under
/// `rules` (the indexer's formula), source `repo`, the file's hash and mtime, and a minted slug.
/// No chunks, as the walk made none with no embedder. A row already at the path keeps its
/// `created_at` and is refreshed. Returns the number of rows that were new.
///
/// A seed, not a replica of the walk: the owners and tags are sorted, no `force_include` glob is
/// read, a symlink is not skipped, and nothing is reclaimed or marked `missing_since`.
pub(crate) fn seed_indexed_rows(
    cat: &crate::librarian::catalog::Catalog,
    rules: &[crate::librarian::classify::CompiledRule],
    root: &std::path::Path,
) -> usize {
    use crate::librarian::catalog::artifact;
    let mut added = 0;
    for entry in ignore::WalkBuilder::new(root)
        .standard_filters(true)
        .build()
        .flatten()
    {
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let rel = crate::librarian::util::normalize_rel_path(
            &path.strip_prefix(root).unwrap().to_string_lossy(),
        );
        let bytes = std::fs::read(path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        let (fm, body) = crate::librarian::frontmatter::parse(&text).unwrap_or((None, ""));
        let facts = super::old_row::OldRowFacts {
            abs_path: path.to_path_buf(),
            rel_path: rel.clone(),
            meta: crate::librarian::derived::build::derive_metadata(&rel, fm.as_ref(), body, rules),
            sha256: crate::librarian::util::sha_of_bytes(&bytes),
            mtime_ms: std::fs::metadata(path)
                .unwrap()
                .modified()
                .unwrap()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64,
            source: "repo",
        };
        let mut row = facts.new_row();
        match artifact::get(cat, &row.id).unwrap() {
            Some(existing) => row.created_at = existing.created_at,
            None => added += 1,
        }
        artifact::upsert_and_mint_slug(cat, &row).unwrap();
    }
    added
}

/// An old catalog file (`catalog.db`, `VACUUM INTO`, no side file) filled by `fill`, alone in a
/// new temporary directory: the file `doctor fix=export_augmentations` reads through
/// `ToolContext::old_catalog_path`. Returns the directory (keep it alive) and the file's path.
pub(crate) fn old_catalog_seeded(
    fill: impl FnOnce(&crate::librarian::catalog::Catalog),
) -> (TempDir, PathBuf) {
    let machine = tempfile::tempdir().unwrap();
    let path = machine.path().join("catalog.db");
    crate::librarian::cutover::testkit::old_catalog_file(&path, fill);
    (machine, path)
}

/// `create`, then the old-catalog row of the file it wrote, as a typed write that needs one
/// makes it: a seed for a test whose subject is a writer that still reads or writes that row.
pub(crate) async fn create_with_old_row(
    ctx: &super::ToolContext,
    args: serde_json::Value,
) -> anyhow::Result<serde_json::Value> {
    let out = super::create::call(ctx, args).await?;
    let project = ctx
        .current_project
        .as_deref()
        .expect("a seed runs in a session with a project");
    let rel = out["rel_path"]
        .as_str()
        .expect("a create names rel_path")
        .to_string();
    let facts =
        super::old_row::OldRowFacts::read(ctx, &project.git_root.join(&rel), &rel, "generated")?;
    super::old_row::ensure_old_row(&mut ctx.catalog.lock(), ctx, &facts)?;
    Ok(out)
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
        let row =
            crate::librarian::preview::row::TestArtifactRowBuilder::new(&id_at(root, "docs/t.md"))
                .with_abs_path(root.join("docs/t.md"))
                .build();
        artifact::upsert(&cat, &row).unwrap();
        augmentation::upsert(
            &cat,
            &AugmentationRow {
                artifact_id: row.id.clone(),
                prompt: "p".into(),
                params: "{}".into(),
                created_at: created_at.into(),
                updated_at: "2026-01-01T00:00:00.000Z".into(),
                params_schema: None,
                append_mode: false,
                history_cap: None,
                entry_collection: None,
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

/// Make `root` a git checkout that has opted in to the derived read, in place: when it is not
/// a repository yet it is made one (the directory is created; an empty `.git` directory, the
/// stand-in a test leaves for a repository, makes way for one); when its `HEAD` does not
/// carry the catalog's ignore line, the one `.gitignore` is committed with it. No other file is
/// committed; the derived index lays the working tree over `HEAD`.
pub(crate) fn opt_in_in_place(root: &std::path::Path) {
    use crate::librarian::derived::guard::{opted_in, IGNORE_LINE};
    use crate::librarian::derived::testkit::git;
    // `remove_dir` removes only an empty directory: a real repository's `.git` stays.
    let _ = std::fs::remove_dir(root.join(".git"));
    if !root.join(".git").exists() {
        std::fs::create_dir_all(root).unwrap();
        git(root, &["init", "--quiet"]);
        git(root, &["config", "core.autocrlf", "false"]);
        git(root, &["config", "core.excludesFile", "/dev/null"]);
    }
    if matches!(opted_in(root), Ok(true)) {
        return;
    }
    let ignore = root.join(".gitignore");
    let mut text = std::fs::read_to_string(&ignore).unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(IGNORE_LINE);
    text.push('\n');
    std::fs::write(&ignore, text).unwrap();
    git(root, &["add", "--", ".gitignore"]);
    git(
        root,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "opt in",
        ],
    );
}
