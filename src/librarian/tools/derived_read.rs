//! The subject of a derived read that takes a document key (E4b-2 Task 3).
//!
//! The actions listed in `DERIVED_READ_ACTIONS` take a document `id` that is a 16-hex id or a key, and
//! `resolve_doc_refs` leaves it as given when the call reads the checkout's derived index
//! (E4a-R14). [`with_subject`] is where those actions resolve it: one door that
//! opens the index once, resolves the id over it ([`resolve_for_read`], E4b2-R3), and runs the
//! tool's read over the open index with the subject and the old ids.

use anyhow::Result;
use rusqlite::Connection;

use super::doc_ref::{old_id_for, old_ids, resolve_for_read, OldIds, ReadResolution, ReadTarget};
use super::get_derived::{read_fresh, refuse_unless_recoverable};
use super::ToolContext;
use crate::librarian::derived::build::NAME_COMMITTED;
use crate::librarian::derived::query;
use crate::librarian::derived::reader::Fresh;
use crate::librarian::identity::grammar::{parse_target, Reference};

/// What [`with_subject`] gives back.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Read<T> {
    /// The read ran over the derived index: its value, and the document it read.
    Derived { value: T, target: ReadTarget },
    /// The old catalog's row with this id serves the call: the context does not read the derived
    /// index (the id is as given).
    OldCatalog(String),
}

/// `read` over the derived index, for the document `id` names.
///
/// With no derived checkout ([`derived_checkout`] is `None`), [`Read::OldCatalog`] with `id` as
/// given, and `read` does not run. Otherwise the index is opened and refreshed once
/// ([`read_fresh`], on a blocking thread and with no catalog lock held, E4a-R20), `id` is resolved
/// over it ([`resolve_for_read`]; its refusals never name `reindex`) and the old ids are read
/// ([`old_ids`]), both on this side of the second hop because they take `&ToolContext`, which is
/// not `'static`. `read` then runs on a second blocking thread, which owns the open index.
///
/// A refusal of either hop is passed on; any other error of `read` becomes a recoverable refusal
/// that carries its outermost message only, and its full chain is logged at `warn`. A panic of
/// the thread stays a plain error.
pub(super) async fn with_subject<T: Send + 'static>(
    ctx: &ToolContext,
    id: &str,
    read: impl FnOnce(&Fresh, &ReadTarget, &OldIds) -> Result<T> + Send + 'static,
) -> Result<Read<T>> {
    let Some(project) = super::derived_checkout_for_read(ctx)? else {
        return Ok(Read::OldCatalog(id.to_string()));
    };
    let fresh = read_fresh(project, Ok).await?;
    let ReadResolution::Checkout(target) = resolve_for_read(ctx, project, &fresh, "id", id)?;
    let ids = old_ids(ctx, project)?;
    tokio::task::spawn_blocking(move || {
        let value = read(&fresh, &target, &ids)?;
        Ok(Read::Derived { value, target })
    })
    .await
    .map_err(|e| anyhow::anyhow!("reading the derived index of this checkout failed: {e}"))?
    .map_err(refuse_unless_recoverable)
}

/// The key of the one document of the index that a form `[[key]]` (or `[[repo/key]]` of this
/// checkout's committed name) names; `None` when the form names a document the index lacks or
/// shares the key of, another repository, or an entry `[[key:TOKEN]]`.
fn sole_holder(conn: &Connection, form: &str) -> Result<Option<String>> {
    let inner = form
        .strip_prefix("[[")
        .and_then(|rest| rest.strip_suffix("]]"))
        .unwrap_or(form);
    let Reference::File { repo, key } = parse_target(inner) else {
        return Ok(None);
    };
    if let Some(qualifier) = repo {
        let (name, source) = query::checkout_name(conn)?;
        if source != NAME_COMMITTED || name != qualifier.as_str() {
            return Ok(None);
        }
    }
    let holders = query::documents_with_key(conn, key.as_str())?;
    Ok((holders.len() == 1).then(|| key.as_str().to_owned()))
}

/// What names the document a `find` item, a `get` head, a `create` result or a graph artifact node
/// stands for, in the one string a follow-up call takes as `id` (E4c2-R3): the item's `id` when it
/// is a non-empty string, else its `key` when that is a non-empty string, else `None`.
///
/// An object a derived read emits carries `id` only where the key cannot address the document
/// ([`DocNames`]), and one of the old path carries `id` always, so this gives the key wherever a
/// derived read let the key address the document, and the id elsewhere. A consumer that names a
/// document reads this and keeps no `["id"]` of its own. It applies to an object that names a
/// document, not to an `id` that is an entry token, an event id or an observation id (E4c2 Global
/// Constraints).
pub(crate) fn reference_of(item: &serde_json::Value) -> Option<String> {
    ["id", "key"]
        .iter()
        .filter_map(|field| item.get(*field).and_then(serde_json::Value::as_str))
        .find(|text| !text.is_empty())
        .map(str::to_owned)
}

/// The old id (the 16-hex id the old catalog's rows are keyed by) of the document a `find` item or a
/// `create` result stands for: its `id` when it has one, else the old id the session gives the
/// document at its `rel_path` ([`old_id_for`], E4c2-R4). `None` when it has neither an `id` nor a
/// `rel_path`, or the session has no project.
///
/// For a caller that reads or writes the old catalog (`audit_doc_refs`, `legibility_scan`: a
/// tracker's augmentation lives there) and so needs the hex id even when the item names the
/// document by its key. [`reference_of`] is for a caller that only passes the name on.
pub(crate) fn old_id_of_item(
    ctx: &ToolContext,
    item: &serde_json::Value,
) -> Result<Option<String>> {
    let named = |field: &str| {
        item.get(field)
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.is_empty())
    };
    if let Some(id) = named("id") {
        return Ok(Some(id.to_owned()));
    }
    match (named("rel_path"), ctx.current_project.as_deref()) {
        (Some(rel_path), Some(project)) => old_id_for(ctx, project, rel_path).map(Some),
        _ => Ok(None),
    }
}

/// The names a derived read shows for one document: its `key` (`None` when the file name gives
/// none) and its `rel_path`, relative to the document's own git root with forward slashes
/// (E4c1-R4), and whether the output also carries the old `id` (E4c2-R3). `get`, `find` and
/// `workspace_state_at` put them in their items through [`DocNames::put`], so the fields have one
/// shape in every derived read.
///
/// The reference rule (E4c2-R3, R4): an object that names a document carries `key` and `rel_path`,
/// never `abs_path`, and carries `id` exactly when the key cannot address the document: (a) the key
/// is `None` ([`DocNames::new`]); (b) another document of the same checkout holds it
/// ([`DocNames::shared`]); (c) the document belongs to another repository than the session's
/// ([`DocNames::foreign`]); (d) the check could not run, or could not tell that the key addresses
/// this document ([`DocNames::unsure`]). "Addressable" is judged against the derived index, which
/// the reads resolve over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DocNames {
    pub key: Option<String>,
    pub rel_path: String,
    /// The output keeps `id`: the key cannot address the document.
    pub needs_id: bool,
}

impl DocNames {
    /// The names of the document at `rel_path` with `key`; it needs its `id` when `key` is `None`.
    pub(crate) fn new(rel_path: String, key: Option<String>) -> DocNames {
        let needs_id = key.is_none();
        DocNames {
            key,
            rel_path,
            needs_id,
        }
    }

    pub(crate) fn from_row(row: &query::DocumentRow) -> DocNames {
        DocNames::new(row.rel_path.clone(), row.key.clone())
    }

    /// `holders` documents of the checkout hold the key (this one among them): with more than
    /// one, the key names none of them alone, so the output keeps `id` (E4c2-R3 (b)).
    pub(crate) fn shared(mut self, holders: usize) -> DocNames {
        self.needs_id |= holders > 1;
        self
    }

    /// The document belongs to another repository than the session's (`yes`): a key of another
    /// repository addresses nothing, so the output keeps `id` (E4c2-R3 (c)).
    pub(crate) fn foreign(mut self, yes: bool) -> DocNames {
        self.needs_id |= yes;
        self
    }

    /// Whether the key addresses the document could not be told: the check could not run, or it
    /// ran and the index the key resolves over holds no document at this path under this key (a
    /// path of a past tree deleted or renamed since: the key names no document, or another one).
    /// The output keeps `id` (E4c2-R3 (d)).
    pub(crate) fn unsure(mut self) -> DocNames {
        self.needs_id = true;
        self
    }

    /// Insert `"key"` (the key, or `null`) and `"rel_path"` into `obj`, remove its `"abs_path"`,
    /// and remove its `"id"` unless the key cannot address the document ([`DocNames::needs_id`]).
    pub(crate) fn put(&self, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("key".into(), serde_json::json!(self.key));
        obj.insert("rel_path".into(), serde_json::json!(self.rel_path));
        obj.remove("abs_path");
        if !self.needs_id {
            obj.remove("id");
        }
    }

    /// The one string that names the document where a field holds references (E4c2-R7): the key
    /// when the output drops `id` for it, else `old_id`. `graph` fills its edges and event nodes
    /// with it, `state_at` and `workspace_state_at` their `supersession_chain`.
    pub(crate) fn reference(&self, old_id: &str) -> String {
        match (&self.key, self.needs_id) {
            (Some(key), false) => key.clone(),
            _ => old_id.to_owned(),
        }
    }

    /// What a `mutates` or `supersedes` form names, as one reference string (E4c2-R7): the bare
    /// key when exactly one document of the index holds it (`[[key]]`, or `[[repo/key]]` of this
    /// checkout's committed name), else the form's own text (a document the index lacks or shares
    /// the key of, another repository, an entry `[[key:TOKEN]]`). `graph` fills its `mutates`
    /// edges with it, `event_list` its `mutates_artifacts`.
    pub(crate) fn reference_of_form(conn: &Connection, form: &str) -> Result<String> {
        Ok(sole_holder(conn, form)?.unwrap_or_else(|| form.to_owned()))
    }
}

/// The [`DocNames`] of the documents one derived read names, each read once from the index, with
/// the keys more than one document holds read once per read ([`query::shared_keys`]) (E4c2-R3,
/// R7). `graph` names its nodes and edges with it, `get` its links and `link_scan` its findings.
pub(super) struct NodeNames<'c> {
    conn: &'c Connection,
    ids: &'c OldIds,
    shared: std::collections::BTreeSet<String>,
    seen: std::collections::HashMap<String, DocNames>,
}

impl<'c> NodeNames<'c> {
    pub(super) fn new(conn: &'c Connection, ids: &'c OldIds) -> Result<Self> {
        Ok(NodeNames {
            conn,
            ids,
            shared: query::shared_keys(conn)?,
            seen: std::collections::HashMap::new(),
        })
    }

    /// The names of the document at `rel_path`. A path the index does not hold has no key, so it
    /// keeps its old id.
    pub(super) fn names(&mut self, rel_path: &str) -> Result<&DocNames> {
        if !self.seen.contains_key(rel_path) {
            let doc = match query::document_at(self.conn, rel_path)? {
                Some(row) => {
                    let names = DocNames::from_row(&row);
                    // A key in `shared` has two or more holders; any other key has this one.
                    let holders = match &names.key {
                        Some(key) if self.shared.contains(key) => 2,
                        _ => 1,
                    };
                    names.shared(holders)
                }
                None => DocNames::new(rel_path.to_owned(), None),
            };
            self.seen.insert(rel_path.to_owned(), doc);
        }
        Ok(&self.seen[rel_path])
    }

    /// The one string that names the document at `rel_path` where a field holds references: the
    /// one its node shows.
    pub(super) fn reference(&mut self, rel_path: &str) -> Result<String> {
        let old_id = self.ids.id_for(rel_path);
        Ok(self.names(rel_path)?.reference(&old_id))
    }

    /// An object that names the document at `rel_path` (E4c2-R3): its `key` (or `null`) and
    /// `rel_path`, and its old `id` only where the key cannot address it.
    pub(super) fn object(
        &mut self,
        rel_path: &str,
    ) -> Result<serde_json::Map<String, serde_json::Value>> {
        let old_id = self.ids.id_for(rel_path);
        let names = self.names(rel_path)?;
        let mut obj = serde_json::Map::new();
        if names.needs_id {
            obj.insert("id".into(), serde_json::json!(old_id));
        }
        names.put(&mut obj);
        Ok(obj)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::TestArtifactRowBuilder;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::derived::testkit::{linked_worktree, opted_in};
    use crate::librarian::tools::get_derived::opens_of;
    use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};
    use crate::librarian::tools::{LibrarianRecoverableError, TestToolContextBuilder};
    use std::path::Path;
    use std::sync::Arc;

    fn row(id: &str, abs_path: String) -> crate::librarian::catalog::artifact::ArtifactRow {
        TestArtifactRowBuilder::new(id)
            .with_abs_path(abs_path)
            .build()
    }

    fn abs(root: &Path, rel: &str) -> String {
        format!("{}/{rel}", root.display())
    }
    /// An item names its document by `id` when it has one, else by `key`; an empty or non-string
    /// field is not a name, and an item with neither has none.
    #[test]
    fn reference_of_takes_the_id_when_present_else_the_key() {
        use serde_json::json;
        let cases = [
            (
                json!({"id": "0123456789abcdef", "key": "plan"}),
                Some("0123456789abcdef"),
            ),
            (
                json!({"id": "0123456789abcdef", "key": null}),
                Some("0123456789abcdef"),
            ),
            (
                json!({"key": "plan", "rel_path": "docs/plan.md"}),
                Some("plan"),
            ),
            (json!({"id": "", "key": "plan"}), Some("plan")),
            (json!({"id": null, "key": "plan"}), Some("plan")),
            (json!({"id": 7, "key": "plan"}), Some("plan")),
            (json!({"key": null, "rel_path": "docs/PLAN.md"}), None),
            (json!({"id": "", "key": ""}), None),
            (json!({}), None),
            (json!("plan"), None),
        ];
        for (item, want) in cases {
            assert_eq!(reference_of(&item).as_deref(), want, "{item}");
        }
    }

    /// E4c2-R3: `id` is needed exactly when the key cannot address the document: a `None` key, more
    /// than one holder, another repository, or an unsure check; each condition only adds.
    // mutation: `new` ignores a `None` key; `shared` ignores `holders` or counts `>= 1`; `foreign`
    // ignores `yes`; `shared`/`foreign` assign instead of or-ing.
    #[test]
    fn doc_names_needs_id_exactly_when_the_key_cannot_address_the_document() {
        let keyed = || DocNames::new("docs/plan.md".into(), Some("plan".into()));
        assert!(!keyed().needs_id);
        assert!(DocNames::new("docs/Bad.md".into(), None).needs_id);
        assert!(!keyed().shared(0).needs_id, "no holder is not two");
        assert!(!keyed().shared(1).needs_id);
        assert!(keyed().shared(2).needs_id);
        assert!(!keyed().foreign(false).needs_id);
        assert!(keyed().foreign(true).needs_id);
        assert!(keyed().unsure().needs_id);
        assert!(
            keyed().shared(2).foreign(false).needs_id,
            "foreign(false) clears nothing"
        );
        assert!(
            keyed().foreign(true).shared(1).needs_id,
            "shared(1) clears nothing"
        );
        assert!(
            DocNames::new("docs/Bad.md".into(), None)
                .shared(1)
                .foreign(false)
                .needs_id
        );
    }

    /// `put` inserts `key` and `rel_path`, removes `abs_path` always and `id` unless it is needed;
    /// every other field stays.
    // mutation: `put` keeps `abs_path`; `put` drops `id` whatever `needs_id`.
    #[test]
    fn put_drops_abs_path_and_drops_id_unless_it_is_needed() {
        use serde_json::json;
        let item = || {
            json!({"id": "0123456789abcdef", "abs_path": "/r/docs/plan.md", "kind": "spec"})
                .as_object()
                .unwrap()
                .clone()
        };
        let mut unique = item();
        DocNames::new("docs/plan.md".into(), Some("plan".into())).put(&mut unique);
        assert_eq!(
            serde_json::Value::Object(unique),
            json!({"key": "plan", "rel_path": "docs/plan.md", "kind": "spec"})
        );
        let mut shared = item();
        DocNames::new("docs/plan.md".into(), Some("plan".into()))
            .shared(2)
            .put(&mut shared);
        assert_eq!(
            serde_json::Value::Object(shared),
            json!({"id": "0123456789abcdef", "key": "plan", "rel_path": "docs/plan.md",
                   "kind": "spec"})
        );
        let mut keyless = item();
        DocNames::new("docs/Bad.md".into(), None).put(&mut keyless);
        assert_eq!(
            serde_json::Value::Object(keyless),
            json!({"id": "0123456789abcdef", "key": null, "rel_path": "docs/Bad.md",
                   "kind": "spec"})
        );
    }

    /// E4c2-R7: the reference is the key when the output drops `id`, else the old id.
    // mutation: `reference` returns the key whatever `needs_id`.
    #[test]
    fn reference_is_the_key_unless_the_id_is_needed() {
        let keyed = || DocNames::new("docs/plan.md".into(), Some("plan".into()));
        assert_eq!(keyed().reference("0123456789abcdef"), "plan");
        assert_eq!(
            keyed().shared(2).reference("0123456789abcdef"),
            "0123456789abcdef"
        );
        assert_eq!(
            keyed().foreign(true).reference("0123456789abcdef"),
            "0123456789abcdef"
        );
        assert_eq!(
            DocNames::new("docs/Bad.md".into(), None).reference("0123456789abcdef"),
            "0123456789abcdef"
        );
    }

    /// E4c2-R7: a form gives the bare key when exactly one document of the index holds it (also
    /// qualified by this checkout's committed name), else its own text.
    // mutation: return the key of a shared form; accept any repo qualifier.
    #[test]
    fn reference_of_form_is_the_key_of_a_sole_holder_else_the_form() {
        let (_tmp, root) = opted_in(&[
            (".codescout/repo.toml", "name = \"alpha\"\n"),
            ("docs/plan.md", "# Plan\n"),
            ("docs/agents/cursor.md", "# A\n"),
            ("docs/manual/agents/cursor.md", "# B\n"),
        ]);
        let fresh = crate::librarian::derived::reader::open_fresh(&root).unwrap();
        for (form, want) in [
            ("[[plan]]", "plan"),
            ("[[alpha/plan]]", "plan"),
            ("[[beta/plan]]", "[[beta/plan]]"),
            ("[[cursor]]", "[[cursor]]"),
            ("[[nothing]]", "[[nothing]]"),
            ("[[plan:BUG-1]]", "[[plan:BUG-1]]"),
        ] {
            assert_eq!(
                DocNames::reference_of_form(&fresh.conn, form).unwrap(),
                want,
                "{form}"
            );
        }
    }

    /// A context in `root` that does NOT read the derived index, its old catalog holding `rows`.
    fn old_only_ctx(root: &Path) -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();
        TestToolContextBuilder::new(cat)
            .with_current_project(Arc::new(plain(root)))
            .build()
    }

    /// With no derived checkout the subject is the old catalog's, `id` as given, and the closure
    /// does not run: the path is not even opened as a derived index.
    #[tokio::test]
    async fn with_subject_with_no_derived_checkout_is_the_old_catalog() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let ctx = old_only_ctx(&root);
        assert!(
            crate::librarian::tools::derived_checkout(&ctx)
                .unwrap()
                .is_none(),
            "precondition: the context does not read the derived index"
        );
        for text in ["plan", " [[plan]]", "0123456789abcdef"] {
            let before = opens_of(&root);
            let got = with_subject(&ctx, text, |_, _, _| -> Result<()> {
                panic!("the closure must not run on the old catalog's path")
            })
            .await
            .unwrap();
            assert_eq!(got, Read::OldCatalog(text.to_string()), "{text:?}");
            assert_eq!(opens_of(&root), before, "{text:?}: the index was opened");
        }
    }

    /// One call opens the index once, for the resolution and the read together; a second call
    /// opens it once more.
    #[tokio::test]
    async fn with_subject_opens_the_index_once_per_call() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let ctx = derived_ctx(plain(&root), &[]);
        assert_eq!(opens_of(&root), 0, "precondition: nothing has opened it");

        let got = with_subject(&ctx, "plan", |fresh, target, _| {
            Ok((
                target.rel_path.clone(),
                crate::librarian::derived::query::documents(&fresh.conn)?.len(),
            ))
        })
        .await
        .unwrap();
        assert_eq!(
            got,
            Read::Derived {
                value: ("docs/plan.md".to_string(), 1),
                target: ReadTarget {
                    rel_path: "docs/plan.md".to_string(),
                    old_id: id_at(&root, "docs/plan.md"),
                    hex_input: false,
                },
            }
        );
        assert_eq!(opens_of(&root), 1, "one call, one open");

        with_subject(&ctx, "[[plan]]", |_, _, _| Ok(()))
            .await
            .unwrap();
        assert_eq!(opens_of(&root), 2, "the next call opens its own");
    }

    /// The closure gets the old ids of the session, read once: in a linked-worktree session the
    /// worktree's row where the old catalog holds one, else the main checkout's id.
    #[tokio::test]
    async fn with_subject_hands_the_closure_the_old_ids() {
        let (_tmp, main, wt, project) =
            linked_worktree(&[("docs/plan.md", "# Plan\n"), ("docs/b.md", "# B\n")]);
        let b_wt = id_at(&wt, "docs/b.md");
        let ctx = derived_ctx(project, &[row(&b_wt, abs(&wt, "docs/b.md"))]);

        let got = with_subject(&ctx, "plan", |_, target, ids| {
            Ok((
                target.old_id.clone(),
                ids.id_for("docs/plan.md"),
                ids.id_for("docs/b.md"),
            ))
        })
        .await
        .unwrap();
        let Read::Derived { value, target } = got else {
            panic!("a key of the index reads the index: {got:?}");
        };
        assert_eq!(
            value,
            (
                id_at(&main, "docs/plan.md"),
                id_at(&main, "docs/plan.md"),
                b_wt,
            ),
            "the worktree's row for a forked document, the main checkout's id for the rest"
        );
        assert_eq!(target.rel_path, "docs/plan.md");
    }

    /// An error of the closure is a recoverable refusal carrying its outermost message only; a
    /// refusal of the closure passes through unchanged.
    #[tokio::test]
    async fn with_subject_turns_a_closure_error_into_a_refusal_with_the_outer_message() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let ctx = derived_ctx(plain(&root), &[]);

        let err = with_subject(&ctx, "plan", |_, _, _| -> Result<()> {
            Err(anyhow::anyhow!("an inner cause at /abs/path").context("reading the rows failed"))
        })
        .await
        .expect_err("the closure failed");
        let refusal = err
            .downcast_ref::<LibrarianRecoverableError>()
            .unwrap_or_else(|| panic!("a recoverable refusal, got: {err:#}"));
        assert!(
            refusal.message.contains("reading the rows failed"),
            "{}",
            refusal.message
        );
        assert!(
            !refusal.message.contains("/abs/path"),
            "the inner cause leaked: {}",
            refusal.message
        );

        let err = with_subject(&ctx, "plan", |_, _, _| -> Result<()> {
            Err(LibrarianRecoverableError::new("my own refusal"))
        })
        .await
        .expect_err("the closure refused");
        assert_eq!(
            err.downcast_ref::<LibrarianRecoverableError>()
                .unwrap()
                .message,
            "my own refusal"
        );
    }

    /// A 16-hex id follows `resolve_for_read`, not the old resolver: `resolve_doc_refs` passes a hex
    /// id through for both, but over the index a hex id with no old row and no derived match, a
    /// row inside the checkout the index neither holds nor skips, or a row outside both roots is
    /// refused naming the checkout; a row of a document of the index resolves with `hex_input` set.
    #[tokio::test]
    async fn a_hex_id_follows_resolve_for_read_not_the_old_resolver() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let plan = id_at(&root, "docs/plan.md");
        let gone = id_at(&root, "docs/gone.md");
        let elsewhere = tempfile::tempdir().unwrap();
        let outside = id_at(elsewhere.path(), "docs/x.md");
        let unknown = "0123456789abcdef";
        let ctx = derived_ctx(
            plain(&root),
            &[
                row(&plan, abs(&root, "docs/plan.md")),
                row(&gone, abs(&root, "docs/gone.md")),
                row(&outside, abs(elsewhere.path(), "docs/x.md")),
            ],
        );

        // The old resolver reads a hex id as it is, so it cannot refuse any of them.
        let old = old_only_ctx(&root);
        for hex in [plan.as_str(), gone.as_str(), outside.as_str(), unknown] {
            let mut args = serde_json::json!({"action": "event_list", "id": hex});
            super::super::doc_ref::resolve_doc_refs(&old, &mut args).unwrap();
            assert_eq!(args["id"], hex, "the old resolver passes a hex id through");
        }

        match with_subject(&ctx, &plan, |_, _, _| Ok(())).await.unwrap() {
            Read::Derived { target, .. } => {
                assert_eq!(target.rel_path, "docs/plan.md");
                assert!(target.hex_input);
                assert_eq!(target.old_id, plan);
            }
            other => panic!("a hex id of a document of the index reads the index: {other:?}"),
        }
        let outside_err = with_subject(&ctx, &outside, |_, _, _| Ok(()))
            .await
            .expect_err("a row outside both roots is not in this checkout's index");
        assert_eq!(
            outside_err
                .downcast_ref::<LibrarianRecoverableError>()
                .unwrap_or_else(|| panic!("a recoverable refusal, got: {outside_err:#}"))
                .message,
            crate::librarian::tools::doc_ref::hex_not_in_index_refusal(
                &outside,
                &crate::librarian::tools::doc_ref::hex_not_held_where_instead()
            ),
        );
        for (hex, instead) in [
            (
                gone.as_str(),
                crate::librarian::tools::doc_ref::HEX_FILE_NOT_INDEXED_WHERE_INSTEAD.to_string(),
            ),
            (
                unknown,
                crate::librarian::tools::doc_ref::hex_not_held_where_instead(),
            ),
        ] {
            let err = with_subject(&ctx, hex, |_, _, _| Ok(()))
                .await
                .expect_err("the checkout does not hold it");
            let refusal = err
                .downcast_ref::<LibrarianRecoverableError>()
                .unwrap_or_else(|| panic!("a recoverable refusal, got: {err:#}"));
            assert_eq!(
                refusal.message,
                crate::librarian::tools::doc_ref::hex_not_in_index_refusal(hex, &instead)
            );
            // A row for a file of this checkout names no other checkout that could hold it.
            assert_eq!(
                refusal.message.contains("workspace="),
                hex == unknown,
                "{}",
                refusal.message
            );
        }
    }
}
