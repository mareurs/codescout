//! A document key where `doc` takes a document id.
//!
//! `id`, `src_id` and `dst_id` take a 16-hex id, a bare key (`conventions`) or a key in the
//! citation grammar (`[[conventions]]`). [`resolve_doc_refs`] turns the second and third into the
//! id before any verb runs, so a verb only ever sees an id and a hex id is read exactly as it
//! was. The key is resolved in the repository of the session's current project, from the old
//! catalog's rows (`cite_text::document_id_of`); nothing here reads the derived index.

use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::cite_text::document_id_of;
use crate::librarian::identity::grammar::{parse_target, Reference};
use crate::librarian::identity::key::Key;
use crate::librarian::identity::repo_name::{is_hex16, RepoName};
use anyhow::Result;
use serde_json::Value;

/// The top-level `doc` arguments that name a document and so take a key.
pub(crate) const DOC_REF_FIELDS: [&str; 3] = ["id", "src_id", "dst_id"];

/// Replace each key in [`DOC_REF_FIELDS`] of `args` by the id of the document it names.
///
/// A field is read only when it is a non-empty string; a missing field, a value of another type
/// and `""` are left for the verb's own error. Outer ASCII whitespace is trimmed, and a 16-hex id
/// comes back trimmed with the catalog not read. Otherwise one `[[` ... `]]` pair is removed if
/// there is one and the rest is read as a citation target:
///
/// - a document key resolves in the session's repository: for a plain session in its git root,
///   for a linked-worktree session in the main checkout overlaid by the worktree (so the id is the
///   one `find` lists there, see `document_id_of`);
/// - an entry (`[[key:TOKEN]]`), anything the grammar does not read, and a key with no active
///   project to resolve it in are refused, each with the correction.
///
/// A refusal is a [`LibrarianRecoverableError`] that names the field and does not start with
/// "cite refused:". `args` is changed only when every field resolves.
///
/// The catalog lock is held only inside the resolver and released before this returns: the verbs
/// lock the catalog themselves and the mutex is not reentrant.
pub(crate) fn resolve_doc_refs(ctx: &ToolContext, args: &mut Value) -> Result<()> {
    let Some(fields) = args.as_object_mut() else {
        return Ok(());
    };
    let mut resolved: Vec<(&str, String)> = Vec::new();
    for field in DOC_REF_FIELDS {
        let Some(text) = fields.get(field).and_then(Value::as_str) else {
            continue;
        };
        if text.is_empty() {
            continue;
        }
        resolved.push((field, resolve_one(ctx, field, text)?));
    }
    for (field, id) in resolved {
        fields.insert(field.to_string(), Value::String(id));
    }
    Ok(())
}

/// The id `text` names, for the argument `field`.
fn resolve_one(ctx: &ToolContext, field: &str, text: &str) -> Result<String> {
    let trimmed = text.trim_matches(|c: char| c.is_ascii_whitespace());
    if is_hex16(trimmed) {
        return Ok(trimmed.to_string());
    }
    let inner = trimmed
        .strip_prefix("[[")
        .and_then(|rest| rest.strip_suffix("]]"))
        .unwrap_or(trimmed);
    let reference = parse_target(inner);
    match &reference {
        Reference::File { .. } => {}
        Reference::Entry { repo, key, token } => {
            let document = qualified(repo.as_ref(), key);
            return Err(refused(format!(
                "`{field}` is {trimmed:?}, which names entry `{token}` of `[[{document}]]`, not a \
                 document. Pass {field}=\"[[{document}]]\" for the document, and for \
                 doc(action=\"update_entry\") pass the entry in entry_id=\"{token}\"."
            )));
        }
        Reference::Bare { .. } | Reference::Malformed { .. } => {
            let lowercase = inner.trim().to_ascii_lowercase();
            let did_you_mean = match Key::parse(&lowercase) {
                Ok(key) if lowercase != inner.trim() => {
                    format!(" A key is lowercase: did you mean `{key}`?")
                }
                _ => String::new(),
            };
            return Err(refused(format!(
                "`{field}` is {trimmed:?}, which is neither a document key nor a 16-hex id. Paths \
                 are not accepted: doc(action=\"find\", rel_path=\"...\") returns the id of the \
                 document at a path.{did_you_mean}"
            )));
        }
    }
    let Some(project) = ctx.current_project.as_deref() else {
        return Err(refused(format!(
            "`{field}` is {trimmed:?}, a document key, but there is no active project, so there \
             is no repository to resolve it in. Pass the 16-hex id, or activate the project."
        )));
    };
    // The lock is taken for the resolver alone: the block ends before anything else runs.
    let resolved = {
        let cat = ctx.catalog.lock();
        match project.main_root.as_deref() {
            None => document_id_of(&cat.conn, &project.git_root, None, &reference),
            Some(main_root) => {
                document_id_of(&cat.conn, main_root, Some(&project.git_root), &reference)
            }
        }
    };
    resolved.map_err(|e| name_the_field(field, e))
}

/// `repo/key` for a qualified reference, `key` otherwise.
fn qualified(repo: Option<&RepoName>, key: &Key) -> String {
    match repo {
        Some(repo) => format!("{}/{key}", repo.as_str()),
        None => key.to_string(),
    }
}

fn refused(message: String) -> anyhow::Error {
    LibrarianRecoverableError::new(message)
}

/// A recoverable refusal from the resolver, led by the argument it is about; any other error
/// (an internal one) passes through unchanged.
fn name_the_field(field: &str, e: anyhow::Error) -> anyhow::Error {
    match e.downcast::<LibrarianRecoverableError>() {
        Ok(refusal) => {
            let message = format!("`{field}`: {}", refusal.message);
            match refusal.hint {
                Some(hint) => LibrarianRecoverableError::with_hint(message, hint),
                None => LibrarianRecoverableError::new(message),
            }
        }
        Err(other) => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::{upsert, TestArtifactRowBuilder};
    use crate::librarian::catalog::Catalog;
    use crate::librarian::current_project::CurrentProject;
    use crate::librarian::tools::artifact::Artifact;
    use crate::librarian::tools::{LibrarianRecoverableError, TestToolContextBuilder};
    use crate::librarian::tools::{Tool, ToolContext};
    use crate::librarian::workspace::Root;
    use serde_json::json;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    const HEX: &str = "0123456789abcdef";

    /// A git root (it holds `.git/`) under `base`.
    fn git_root(base: &Path, name: &str) -> PathBuf {
        let root = base.join(name);
        std::fs::create_dir_all(root.join(".git")).unwrap();
        root
    }

    fn plain(root: &Path) -> CurrentProject {
        CurrentProject {
            abs_path: root.to_path_buf(),
            git_root: root.to_path_buf(),
            main_root: None,
            umbrella: None,
        }
    }

    /// A catalog with one row per `(id, rel)` under `root`, and a context whose session is plain
    /// in `root` (no active project when `project` is false).
    fn ctx_with_rows(root: &Path, rows: &[(&str, &str)], project: bool) -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();
        for (id, rel) in rows {
            upsert(
                &cat,
                &TestArtifactRowBuilder::new(id)
                    .with_abs_path(format!("{}/{rel}", root.display()))
                    .build(),
            )
            .unwrap();
        }
        let builder = TestToolContextBuilder::new(cat);
        if project {
            builder.with_current_project(Arc::new(plain(root))).build()
        } else {
            builder.build()
        }
    }

    fn resolved(ctx: &ToolContext, mut args: Value) -> Result<Value> {
        resolve_doc_refs(ctx, &mut args).map(|()| args)
    }

    /// The message of the recoverable refusal `resolve_doc_refs` gave.
    fn refusal(ctx: &ToolContext, args: Value) -> String {
        let err = resolved(ctx, args).expect_err("the reference must be refused");
        err.downcast::<LibrarianRecoverableError>()
            .unwrap_or_else(|e| panic!("a refusal must be recoverable, got: {e:#}"))
            .message
    }

    #[test]
    fn hex_passes_through_without_a_catalog_read() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        // No row at all, and (second pass) no active project: only a hex id can pass.
        for project in [true, false] {
            let ctx = ctx_with_rows(&root, &[], project);
            let out = resolved(
                &ctx,
                json!({"action": "link", "src_id": HEX, "dst_id": format!(" {HEX}\n"), "id": HEX}),
            )
            .unwrap();
            assert_eq!(out["id"], HEX);
            assert_eq!(out["src_id"], HEX);
            assert_eq!(
                out["dst_id"], HEX,
                "the outer whitespace is trimmed off a hex id"
            );
        }
    }

    #[test]
    fn a_bare_key_and_its_grammar_form_resolve_alike() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(
            &root,
            &[
                ("id-conv", "docs/conventions.md"),
                ("id-other", "docs/other.md"),
            ],
            true,
        );

        for text in ["conventions", "[[conventions]]"] {
            let out = resolved(&ctx, json!({"action": "get", "id": text})).unwrap();
            assert_eq!(out["id"], "id-conv", "{text}");
        }
        let out = resolved(
            &ctx,
            json!({"action": "link", "src_id": "other", "dst_id": "[[conventions]]", "rel": "x"}),
        )
        .unwrap();
        assert_eq!(
            (
                out["src_id"].as_str(),
                out["dst_id"].as_str(),
                out["rel"].as_str()
            ),
            (Some("id-other"), Some("id-conv"), Some("x")),
            "src_id and dst_id resolve, and nothing else is touched"
        );
    }

    #[test]
    fn an_entry_reference_is_refused_naming_entry_id() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        for text in ["[[conventions:F-3]]", "conventions:F-3"] {
            let msg = refusal(&ctx, json!({"action": "update_entry", "id": text}));
            assert!(
                msg.contains("`id`")
                    && msg.contains("entry_id=\"F-3\"")
                    && msg.contains("id=\"[[conventions]]\""),
                "{msg}"
            );
        }
    }

    #[test]
    fn a_path_is_refused_naming_find() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        for text in [
            "docs/conventions.md",
            "/abs/docs/conventions.md",
            "F-3",
            "[[a b]]",
        ] {
            let msg = refusal(&ctx, json!({"action": "get", "id": text}));
            assert!(
                msg.contains("`id`") && msg.contains("neither a document key nor a 16-hex id"),
                "{text}: {msg}"
            );
            assert!(
                msg.contains("Paths are not accepted")
                    && msg.contains("doc(action=\"find\", rel_path="),
                "{text}: {msg}"
            );
        }
    }

    #[test]
    fn an_uppercase_key_is_refused_naming_the_lowercase_key() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        for text in ["Conventions", "[[CONVENTIONS]]"] {
            let msg = refusal(&ctx, json!({"action": "get", "id": text}));
            assert!(msg.contains("`conventions`"), "{text}: {msg}");
        }
    }

    #[test]
    fn outer_and_inner_whitespace_is_trimmed() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        for text in [
            " [[ conventions ]] ",
            "\tconventions\n",
            "[[conventions]]  ",
        ] {
            let out = resolved(&ctx, json!({"id": text})).unwrap();
            assert_eq!(out["id"], "id-conv", "{text:?}");
        }
    }

    #[test]
    fn no_active_project_refuses_a_key_and_passes_hex() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], false);

        let msg = refusal(&ctx, json!({"action": "get", "id": "conventions"}));
        assert!(
            msg.contains("no active project") && msg.contains("16-hex id"),
            "{msg}"
        );
        assert_eq!(resolved(&ctx, json!({"id": HEX})).unwrap()["id"], HEX);
    }

    #[test]
    fn missing_and_non_string_fields_are_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[], true);

        for args in [
            json!({"action": "get"}),
            json!({"action": "get", "id": 7}),
            json!({"action": "get", "id": null}),
            json!({"action": "get", "id": ""}),
            json!({"action": "get", "id": ["conventions"]}),
            json!("not an object"),
        ] {
            assert_eq!(resolved(&ctx, args.clone()).unwrap(), args);
        }
    }

    #[test]
    fn a_refused_key_names_its_field_and_does_not_say_cite_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        // A key no document has, another repository's qualifier, an entry, a path.
        let cases = [
            ("dst_id", "nothing-has-this-key"),
            ("src_id", "[[other/conventions]]"),
            ("id", "[[conventions:F-3]]"),
            ("id", "docs/conventions.md"),
        ];
        for (field, text) in cases {
            let msg = refusal(&ctx, json!({ field: text }));
            assert!(msg.starts_with(&format!("`{field}`")), "{msg}");
            assert!(!msg.contains("cite refused"), "{msg}");
        }
        let unknown = refusal(&ctx, json!({"id": "nothing-has-this-key"}));
        assert!(
            unknown.contains("catalog") && unknown.contains("16-hex"),
            "{unknown}"
        );

        // A key two documents share.
        let shared = ctx_with_rows(
            &root,
            &[("id-a", "docs/a/notes.md"), ("id-b", "docs/b/notes.md")],
            true,
        );
        let msg = refusal(&shared, json!({"id": "notes"}));
        assert!(
            msg.contains("docs/a/notes.md") && !msg.contains("cite refused"),
            "{msg}"
        );
    }

    #[test]
    fn the_catalog_lock_is_free_when_resolution_returns() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        resolved(&ctx, json!({"id": "conventions"})).unwrap();
        assert!(ctx.catalog.try_lock().is_some(), "held after a resolution");
        resolved(&ctx, json!({"id": "nothing-has-this-key"})).unwrap_err();
        assert!(ctx.catalog.try_lock().is_some(), "held after a refusal");
    }

    #[test]
    fn a_failed_field_leaves_the_others_unresolved() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        let mut args = json!({"src_id": "conventions", "dst_id": "nothing-has-this-key"});
        let msg = resolve_doc_refs(&ctx, &mut args).unwrap_err().to_string();
        assert!(msg.starts_with("`dst_id`"), "{msg}");
        assert_eq!(args["src_id"], "conventions", "no half-resolved arguments");
    }

    // ---- through `Artifact::call` -------------------------------------------------------

    /// A plain session in `root`, which is also the one catalog root `r`.
    fn session_ctx(root: &Path) -> ToolContext {
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: root.to_path_buf(),
            })
            .with_current_project(Arc::new(plain(root)))
            .build()
    }

    /// Create `rel` (kind note) and return its id.
    async fn make(ctx: &ToolContext, rel: &str, body: &str) -> String {
        let made = Artifact
            .call(
                ctx,
                json!({"action": "create", "repo": "r", "rel_path": rel, "kind": "note",
                       "title": rel, "body": body}),
            )
            .await
            .unwrap_or_else(|e| panic!("create {rel}: {e:#}"));
        made["id"].as_str().unwrap().to_string()
    }

    fn fixture() -> (tempfile::TempDir, PathBuf, ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = session_ctx(&root);
        (tmp, root, ctx)
    }

    #[tokio::test]
    async fn get_by_key_equals_get_by_hex() {
        let (_tmp, _root, ctx) = fixture();
        let id = make(&ctx, "probe.md", "## Probe\n\noriginal\n").await;

        let by_hex = Artifact
            .call(
                &ctx,
                json!({"action": "get", "id": id, "include_links": true}),
            )
            .await
            .unwrap();
        for text in ["probe", "[[probe]]", " [[ probe ]] "] {
            let by_key = Artifact
                .call(
                    &ctx,
                    json!({"action": "get", "id": text, "include_links": true}),
                )
                .await
                .unwrap();
            assert_eq!(by_key, by_hex, "{text}");
        }
        assert_eq!(by_hex["id"], json!(id));
    }

    /// Two documents in a fresh directory; returns the context and both ids.
    async fn two_docs() -> (tempfile::TempDir, PathBuf, ToolContext, String, String) {
        let (tmp, root, ctx) = fixture();
        let src = make(&ctx, "src.md", "## Src\n\nsource\n").await;
        let dst = make(&ctx, "dst.md", "## Dst\n\ndestination\n").await;
        (tmp, root, ctx, src, dst)
    }

    /// `(src path, dst path, rel)` of every link row, paths relative to `root`.
    fn link_rows(ctx: &ToolContext, root: &Path) -> Vec<(String, String, String)> {
        let cat = ctx.catalog.lock();
        let mut stmt = cat
            .conn
            .prepare(
                "SELECT s.abs_path, d.abs_path, l.rel FROM artifact_link l \
                 JOIN artifact s ON s.id = l.src_id JOIN artifact d ON d.id = l.dst_id \
                 ORDER BY 1, 2, 3",
            )
            .unwrap();
        let prefix = format!("{}/", root.display());
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?.replace(&prefix, ""),
                    r.get::<_, String>(1)?.replace(&prefix, ""),
                    r.get::<_, String>(2)?,
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        rows
    }

    #[tokio::test]
    async fn link_by_keys_equals_link_by_hex() {
        for rel in ["implements", "supersedes"] {
            let (_a, root_a, ctx_a, src_a, dst_a) = two_docs().await;
            let (_b, root_b, ctx_b, _src_b, dst_b) = two_docs().await;

            let by_hex = Artifact
                .call(
                    &ctx_a,
                    json!({"action": "link", "src_id": src_a, "dst_id": dst_a, "rel": rel}),
                )
                .await
                .unwrap();
            let by_key = Artifact
                .call(
                    &ctx_b,
                    json!({"action": "link", "src_id": "src", "dst_id": "[[dst]]", "rel": rel}),
                )
                .await
                .unwrap();
            // The answer names the file written and, for `supersedes`, the document it changed:
            // a directory and an id that belong to this fixture.
            let in_fixture = |answer: &Value, root: &Path, dst: &str| {
                answer
                    .to_string()
                    .replace(&root.display().to_string(), "<root>")
                    .replace(dst, "<dst>")
            };
            assert_eq!(
                in_fixture(&by_key, &root_b, &dst_b),
                in_fixture(&by_hex, &root_a, &dst_a),
                "{rel}: the answer"
            );
            // The frontmatter carries the id, which is derived from the path: the two fixtures'
            // ids differ, and nothing else may.
            let without_id = |text: String| {
                text.lines()
                    .filter(|line| !line.starts_with("id:"))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            for file in ["src.md", "dst.md"] {
                assert_eq!(
                    without_id(std::fs::read_to_string(root_b.join(file)).unwrap()),
                    without_id(std::fs::read_to_string(root_a.join(file)).unwrap()),
                    "{rel}: {file} bytes"
                );
            }
            let rows = link_rows(&ctx_a, &root_a);
            assert!(!rows.is_empty(), "{rel}: the link left no row");
            assert_eq!(link_rows(&ctx_b, &root_b), rows, "{rel}: link rows");
        }
    }

    #[tokio::test]
    async fn update_by_key_writes_the_same_file_as_by_hex() {
        let (_a, root_a, ctx_a) = fixture();
        let (_b, root_b, ctx_b) = fixture();
        let id_a = make(&ctx_a, "probe.md", "## Probe\n\noriginal\n").await;
        make(&ctx_b, "probe.md", "## Probe\n\noriginal\n").await;
        let patch = json!({"status": "done", "body_edits": [
            {"action": "replace", "heading": "## Probe", "content": "CHANGED"}
        ]});

        let by_hex = Artifact
            .call(
                &ctx_a,
                json!({"action": "update", "id": id_a, "patch": patch}),
            )
            .await
            .unwrap();
        let by_key = Artifact
            .call(
                &ctx_b,
                json!({"action": "update", "id": "[[probe]]", "patch": patch}),
            )
            .await
            .unwrap();
        // The frontmatter carries the id, which is derived from the path, so it differs between the
        // two directories; everything else must be byte-identical.
        let without_id = |text: String| {
            text.lines()
                .filter(|line| !line.starts_with("id:"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let (text_a, text_b) = (
            std::fs::read_to_string(root_a.join("probe.md")).unwrap(),
            std::fs::read_to_string(root_b.join("probe.md")).unwrap(),
        );
        assert!(
            text_a.contains("CHANGED"),
            "the hex update did not write: {text_a}"
        );
        assert_eq!(without_id(text_b), without_id(text_a), "file bytes");
        assert_eq!(by_key["updated"], by_hex["updated"]);
    }

    #[tokio::test]
    async fn event_create_and_event_list_accept_a_key() {
        let (_tmp, _root, ctx) = fixture();
        let id = make(&ctx, "probe.md", "## Probe\n\noriginal\n").await;

        Artifact
            .call(
                &ctx,
                json!({"action": "event_create", "id": "[[probe]]",
                       "event": {"kind": "note", "payload": {"text": "by-key-marker"}}}),
            )
            .await
            .unwrap();
        for text in ["probe", id.as_str()] {
            let listed = Artifact
                .call(&ctx, json!({"action": "event_list", "id": text}))
                .await
                .unwrap();
            assert!(
                listed.to_string().contains("by-key-marker"),
                "{text}: {listed}"
            );
        }
    }

    /// Everything a refused write must leave alone: the file, the artifact rows, the audit rows
    /// and the audit verb.
    fn trace(ctx: &ToolContext, file: &Path) -> (String, String, i64, String) {
        let cat = ctx.catalog.lock();
        let mut stmt = cat
            .conn
            .prepare(
                "SELECT id, abs_path, status, title, updated_at, file_sha256 \
                 FROM artifact ORDER BY id",
            )
            .unwrap();
        let rows = stmt
            .query_map([], |r| {
                Ok(format!(
                    "{:?}",
                    (
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, Option<String>>(5)?,
                    )
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
            .join("\n");
        let audit: i64 = cat
            .conn
            .query_row("SELECT count(*) FROM catalog_audit", [], |r| r.get(0))
            .unwrap();
        let verb: String = cat
            .conn
            .query_row("SELECT coalesce(verb, '') FROM audit_ctx", [], |r| r.get(0))
            .unwrap();
        (std::fs::read_to_string(file).unwrap(), rows, audit, verb)
    }

    #[tokio::test]
    async fn a_refused_key_on_a_write_changes_nothing() {
        let (_tmp, root, ctx) = fixture();
        make(&ctx, "probe.md", "## Probe\n\noriginal\n").await;
        ctx.catalog.lock().set_audit_verb("sentinel").unwrap();
        let before = trace(&ctx, &root.join("probe.md"));
        assert_eq!(before.3, "sentinel");

        let edit =
            json!({"body_edits": [{"action": "replace", "heading": "## Probe", "content": "X"}]});
        for args in [
            json!({"action": "update", "id": "nothing-has-this-key", "patch": edit}),
            json!({"action": "update", "id": "probe", "patch": edit,
                   "dst_id": "docs/not-a-key.md"}),
            json!({"action": "link", "src_id": "probe", "dst_id": "nothing-has-this-key",
                   "rel": "implements"}),
            json!({"action": "event_create", "id": "[[probe:F-1]]",
                   "event": {"kind": "note", "payload": {"text": "x"}}}),
        ] {
            let err = Artifact
                .call(&ctx, args.clone())
                .await
                .expect_err("must refuse");
            let rec = err
                .downcast_ref::<LibrarianRecoverableError>()
                .unwrap_or_else(|| panic!("not recoverable: {err:#}"));
            assert!(!rec.message.contains("cite refused"), "{}", rec.message);
            assert_eq!(trace(&ctx, &root.join("probe.md")), before, "{args}");
        }
    }
    /// The ids `doc(find)` lists for the document at `rel`, in a session.
    async fn found_ids(ctx: &ToolContext, rel: &str) -> Vec<String> {
        let out = Artifact
            .call(ctx, json!({"action": "find", "rel_path": rel}))
            .await
            .unwrap_or_else(|e| panic!("find {rel}: {e:#}"));
        out["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|item| item["id"].as_str().unwrap().to_string())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The id a key resolves to in the session of `ctx`.
    fn key_id(ctx: &ToolContext, key: &str) -> Result<String> {
        resolved(ctx, json!({"id": key})).map(|args| args["id"].as_str().unwrap().to_string())
    }

    /// A main checkout `repo`, one linked worktree of it (`repo/.worktrees/feat`), and a session
    /// that is first plain in `repo` (to create documents there) and then moved into the worktree
    /// by [`enter_the_worktree`]. Documents in `rels` exist in both checkouts, as a worktree
    /// holds git's checkout copy of each file.
    async fn worktree_fixture(
        rels: &[&str],
    ) -> (
        tempfile::TempDir,
        PathBuf,
        PathBuf,
        ToolContext,
        Vec<String>,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = git_root(tmp.path(), "repo");
        std::fs::create_dir_all(repo.join(".git/worktrees/feat")).unwrap();
        let wt = repo.join(".worktrees/feat");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}/.git/worktrees/feat\n", repo.display()),
        )
        .unwrap();
        let mut ctx = session_ctx(&repo);
        let mut ids = Vec::new();
        for rel in rels {
            ids.push(make(&ctx, rel, "## Probe\n\noriginal\n").await);
            let copy = wt.join(rel);
            std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
            std::fs::copy(repo.join(rel), copy).unwrap();
        }
        ctx.current_project = Some(Arc::new(CurrentProject {
            abs_path: wt.clone(),
            git_root: wt.clone(),
            main_root: Some(repo.clone()),
            umbrella: None,
        }));
        (tmp, repo, wt, ctx, ids)
    }

    /// In a linked-worktree session a key and `doc(find, rel_path=...)` name the same row. The
    /// session reads the main checkout's rows overlaid by its own; `find` drops a main row that
    /// has a shadow by lineage link. Before a write the key gives the main id; one `update` by
    /// key forks the row, after which `find` lists the shadow and the key gives that shadow; a
    /// document created in the session is found by its key. The one case where the two readings
    /// part is `a_key_of_a_document_the_worktree_deleted_gives_the_main_id_and_the_write_is_refused`.
    #[tokio::test]
    async fn a_key_in_a_worktree_session_resolves_to_the_id_find_returns_there() {
        let (_tmp, _repo, _wt, ctx, ids) = worktree_fixture(&["docs/plan.md"]).await;
        let plan_main = ids[0].clone();

        // Before any write: the main row, from both readings.
        assert_eq!(
            found_ids(&ctx, "docs/plan.md").await,
            vec![plan_main.clone()]
        );
        assert_eq!(key_id(&ctx, "plan").unwrap(), plan_main);

        // One update by key forks the row; the shadow is what both readings give after it.
        let updated = Artifact
            .call(
                &ctx,
                json!({"action": "update", "id": "[[plan]]", "patch": {"status": "done"}}),
            )
            .await
            .unwrap_or_else(|e| panic!("update by key: {e:#}"));
        assert_eq!(updated["updated"], true, "{updated}");
        let listed = found_ids(&ctx, "docs/plan.md").await;
        assert_eq!(
            listed.len(),
            1,
            "find lists one row for the forked document: {listed:?}"
        );
        let shadow = key_id(&ctx, "plan").unwrap();
        assert_ne!(
            shadow, plan_main,
            "the key still gives the main row after the fork"
        );
        assert_eq!(
            listed,
            vec![shadow.clone()],
            "key and find disagree after a fork"
        );
        let again = Artifact
            .call(
                &ctx,
                json!({"action": "update", "id": "plan", "patch": {"status": "open"}}),
            )
            .await
            .unwrap();
        assert_eq!(again["updated"], true, "{again}");
        assert_eq!(
            key_id(&ctx, "plan").unwrap(),
            shadow,
            "a second write forks nothing new"
        );

        // A document created in the session is found by its key, and find lists the same id.
        let fresh = make(&ctx, "docs/fresh.md", "## Fresh\n\nnew\n").await;
        assert_eq!(key_id(&ctx, "fresh").unwrap(), fresh);
        assert_eq!(found_ids(&ctx, "docs/fresh.md").await, vec![fresh]);
    }

    /// Where the key and `doc(find)` part in a worktree session (ruling R6: accepted for E3).
    ///
    /// The worktree forked `gone.md`, then deleted it; a reindex marks the shadow missing.
    /// `find` hides the missing shadow and the main row it shadows, so it lists nothing. The key
    /// reads the main row, which still exists on main, so it gives the main id: the id the hex id
    /// of the main twin addresses. A write by that key lands on the shadow, whose file is gone:
    /// a recoverable refusal, and the main checkout's file is untouched. (`move` of a main
    /// document is refused from a worktree session, so a rename reaches the catalog only as this
    /// deletion plus a new worktree-born row.)
    #[tokio::test]
    async fn a_key_of_a_document_the_worktree_deleted_gives_the_main_id_and_the_write_is_refused() {
        let (_tmp, repo, wt, ctx, ids) = worktree_fixture(&["docs/gone.md"]).await;
        let gone_main = ids[0].clone();

        Artifact
            .call(
                &ctx,
                json!({"action": "update", "id": "gone", "patch": {"status": "done"}}),
            )
            .await
            .unwrap();
        let gone_shadow = key_id(&ctx, "gone").unwrap();
        assert_ne!(gone_shadow, gone_main);
        std::fs::remove_file(wt.join("docs/gone.md")).unwrap();
        ctx.catalog
            .lock()
            .conn
            .execute(
                "UPDATE artifact SET missing_since = 1 WHERE id = ?1",
                [&gone_shadow],
            )
            .unwrap();

        assert_eq!(found_ids(&ctx, "docs/gone.md").await, Vec::<String>::new());
        assert_eq!(key_id(&ctx, "gone").unwrap(), gone_main);
        let main_file = std::fs::read_to_string(repo.join("docs/gone.md")).unwrap();
        let err = Artifact
            .call(
                &ctx,
                json!({"action": "update", "id": "gone", "patch": {"status": "open"}}),
            )
            .await
            .expect_err("the shadow's file is gone");
        assert!(
            err.downcast_ref::<LibrarianRecoverableError>().is_some(),
            "{err:#}"
        );
        assert_eq!(
            std::fs::read_to_string(repo.join("docs/gone.md")).unwrap(),
            main_file,
            "a write from the worktree session reached the main checkout"
        );
    }
}
