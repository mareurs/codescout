//! Librarian (markdown artifact registry) integration.
//!
//! Codescout embeds the librarian crate and exposes its tools through the
//! same MCP server, so the agent sees one server with both code-symbol
//! tools and artifact tools. The adapter bridges librarian's sync `Tool`
//! trait (blocking rusqlite + parking_lot) to codescout's async trait
//! via `spawn_blocking`.
//!
//! Builder is fallible and best-effort: when no workspace.toml is
//! discoverable from cwd the librarian tools are simply absent — codescout
//! continues to serve its own tools.

use std::sync::Arc;

use anyhow::Result;
use serde_json::Value;

use crate::librarian::tools::{all_tools as lib_all_tools, ToolContext as LibToolContext};
use crate::util::librarian_response::names_path_containing;

/// Build the librarian runtime, with the environment inputs supplied explicitly so
/// tests can point it at a tempdir workspace/db without `set_var`. See
/// [`crate::librarian::LibrarianEnv`].
///
/// There was an env-reading `try_build_runtime` wrapper beside this; it had zero
/// callers and was deleted 2026-08-16. Every caller already has a `LibrarianEnv`.
pub async fn try_build_runtime_with(
    lsp: Arc<dyn crate::lsp::LspProvider>,
    env: &crate::librarian::LibrarianEnv,
) -> Option<Arc<LibToolContext>> {
    match crate::librarian::build_tool_context_with(lsp, env).await {
        Ok(ctx) => Some(Arc::new(ctx)),
        Err(err) => {
            tracing::info!("librarian disabled: {err:#}");
            None
        }
    }
}

/// Answers the markdown guard's question "is this file only a rendered snapshot?"
/// by asking the catalog whether the path carries an augmentation.
///
/// Catalog identity is `id == artifact_id_from_abs(abs_path)` (stated in
/// `src/librarian/tools/doctor.rs`), so the lookup is a primary-key hit, not a scan.
struct CatalogAugmentationOracle {
    catalog: Arc<parking_lot::Mutex<crate::librarian::catalog::Catalog>>,
}

impl crate::util::librarian_guard::AugmentedArtifactOracle for CatalogAugmentationOracle {
    fn is_augmented(&self, abs_path: &std::path::Path) -> bool {
        // Canonicalize: the catalog stores canonical absolute paths, and a caller's
        // resolved path may still carry a symlinked prefix. A path that cannot be
        // canonicalized (deleted mid-call) simply does not match.
        let Ok(abs) = std::fs::canonicalize(abs_path) else {
            return false;
        };
        let id = crate::librarian::ids::artifact_id_from_abs(&abs);
        // Plain `lock()` is safe here despite `parking_lot::Mutex` being
        // non-reentrant: the guard is only ever called from the core markdown
        // tools (`read_file`, `edit_file`), none of which
        // hold the catalog lock — no librarian tool calls the guard.
        let cat = self.catalog.lock();
        matches!(
            crate::librarian::catalog::augmentation::get(&cat, &id),
            Ok(Some(_))
        )
    }
}

/// Wire the catalog into the markdown guard, once, at server construction.
pub fn install_augmentation_guard_oracle(ctx: &LibToolContext) {
    crate::util::librarian_guard::install_augmented_oracle(Arc::new(CatalogAugmentationOracle {
        catalog: Arc::clone(&ctx.catalog),
    }));
}

/// Writes a file's catalog row back into step after a direct frontmatter edit.
///
/// The write-side twin of [`CatalogAugmentationOracle`], and deliberately its neighbour:
/// the guard reads the catalog to decide whether to REFUSE an edit; this writes the
/// catalog after one it allowed. The guard lets a plain catalogued file through on
/// purpose (`a_catalogued_but_unaugmented_file_stays_directly_editable`), and that
/// population is exactly the one whose row could silently contradict its own file.
/// `open-issue-work-queue:BL-48`.
struct CatalogFrontmatterSyncer {
    catalog: Arc<parking_lot::Mutex<crate::librarian::catalog::Catalog>>,
}

impl crate::util::librarian_sync::CatalogFrontmatterSync for CatalogFrontmatterSyncer {
    fn sync_frontmatter(&self, abs_path: &std::path::Path) -> bool {
        // Canonicalize for the same reason the oracle does: the catalog stores canonical
        // absolute paths, and a resolved path may still carry a symlinked prefix.
        let Ok(abs) = std::fs::canonicalize(abs_path) else {
            return false;
        };
        // Through the read door. `abs` is already canonical (no link left to judge), so no roots
        // are needed: the door judges it against the repository it spells.
        let Ok(content) = crate::librarian::read_door::ReadDoor::new(Vec::new()).text(&abs) else {
            return false;
        };
        // No frontmatter block at all means nothing indexed can have moved.
        let Ok((Some(fm), _)) = crate::librarian::frontmatter::parse(&content) else {
            return false;
        };

        let id = crate::librarian::ids::artifact_id_from_abs(&abs);

        // Plain `lock()` is safe for the reason stated on the oracle: this is only ever
        // reached from the core markdown tools, none of which hold the catalog lock.
        let cat = self.catalog.lock();

        // NEVER create a row. A path the catalog does not know is ordinary markdown, and
        // inventing an artifact for it would turn every `edit_file` on a stray `.md`
        // into a catalog write. `false` here is the normal answer, not a failure.
        let Ok(Some(row)) = crate::librarian::catalog::artifact::get(&cat, &id) else {
            return false;
        };

        let now = chrono::Utc::now().timestamp_millis();
        let file_mtime = std::fs::metadata(&abs)
            .ok()
            .and_then(|m| {
                m.modified().ok().and_then(|t| {
                    t.duration_since(std::time::UNIX_EPOCH)
                        .ok()
                        .map(|d| d.as_millis() as i64)
                })
            })
            .unwrap_or(now);

        // File wins where it speaks, row survives where the file is silent. The
        // conservative direction on purpose: this runs after an edit that may have
        // touched one key, and a frontmatter block that omits `tags` is far more likely
        // to mean "not my business" than "delete the tags". A full re-derivation is
        // `librarian(action="reindex")`'s job, not a per-edit hook's.
        let updated = crate::librarian::catalog::artifact::ArtifactRow {
            id: row.id.clone(),
            abs_path: row.abs_path.clone(),
            kind: fm.kind.clone().unwrap_or(row.kind),
            status: fm.status.clone().unwrap_or(row.status),
            title: fm.title.clone().or(row.title),
            owners: if fm.owners.is_empty() {
                row.owners
            } else {
                fm.owners.clone()
            },
            tags: if fm.tags.is_empty() {
                row.tags
            } else {
                fm.tags.clone()
            },
            topic: fm.topic.clone().or(row.topic),
            time_scope: fm.time_scope.clone().or(row.time_scope),
            source: row.source,
            created_at: row.created_at,
            updated_at: now,
            file_mtime,
            file_sha256: crate::librarian::util::sha_of_bytes(content.as_bytes()),
            confidence: row.confidence,
        };

        crate::librarian::catalog::artifact::upsert_and_mint_slug(&cat, &updated).is_ok()
    }
}

/// Wire the catalog into the markdown frontmatter sync, once, at server construction.
pub fn install_catalog_frontmatter_sync(ctx: &LibToolContext) {
    crate::util::librarian_sync::install_catalog_sync(Arc::new(CatalogFrontmatterSyncer {
        catalog: Arc::clone(&ctx.catalog),
    }));
}

pub fn adapters_for(ctx: Arc<LibToolContext>) -> Vec<Arc<dyn crate::tools::Tool>> {
    lib_all_tools()
        .into_iter()
        .map(|t| {
            let adapter: Arc<dyn crate::tools::Tool> = Arc::new(LibrarianAdapter {
                inner: t,
                ctx: Arc::clone(&ctx),
            });
            adapter
        })
        .collect()
}

/// The server's own bound on a librarian call, read as `dispatch_tool_call` reads it: the
/// `tool_timeout_secs` of the project the call resolves to (its `workspace=` pin, else the active
/// project). A fan-out over member checkouts waits half of it (E4b2-R10). The default where no
/// project resolves.
async fn call_tool_timeout_secs(ctx: &crate::tools::ToolContext) -> u64 {
    ctx.agent
        .with_project_at(ctx.workspace_override.as_deref(), |p| {
            Ok(p.config.project.tool_timeout_secs)
        })
        .await
        .unwrap_or(crate::config::project::DEFAULT_TOOL_TIMEOUT_SECS)
}

/// The `security.write_lock_timeout_secs` of the project a librarian call resolves to (its
/// `workspace=` pin, else the active project), the value the server's project lock of the call
/// waits (`server.rs`, `with_project_at` on the same pin): a `doc` write's checkout lock waits it
/// too (E6b-R27). The default where no project resolves.
async fn call_write_lock_timeout_secs(ctx: &crate::tools::ToolContext) -> u64 {
    ctx.agent
        .with_project_at(ctx.workspace_override.as_deref(), |p| {
            Ok(p.config.security.write_lock_timeout_secs)
        })
        .await
        .unwrap_or(crate::config::project::DEFAULT_WRITE_LOCK_TIMEOUT_SECS)
}

/// `Some("$.body")` when a buffered librarian result is a **scoped** read, `None` to leave
/// the general heuristic in place.
///
/// `default_json_path_hint` picks the largest array within a bounded depth. That is the
/// right rule for the results that usually overflow — lists of records — and the wrong one
/// for a scoped read: `doc(action="get", heading=…)` answers with a `body` **string**,
/// and a string is never a candidate for an array-selecting heuristic. So the hint named
/// `$.preview.headings[*]` — the heading map, which the caller already had and had not
/// asked for — while the section they requested sat at `$.body`. Following it costs a
/// wasted call, which is the exact cost `default_json_path_hint`'s own docs give as the
/// reason it exists: "a hint that cannot work for the result it is attached to … converts a
/// lookup into a failed call."
///
/// **Keyed on `body_meta`, not on `body` alone, and that is the whole discrimination.**
/// `body` appears on a *full* artifact read too, where the largest-array rule is still the
/// better answer because the caller asked for the whole row — an augmented tracker's
/// `$.augmentation.params.<collection>[*]` is worth far more there than a body they already
/// have in full. `body_meta` is emitted only when the server *scoped* the read (`heading`,
/// `headings`, or a line slice), so it is the narrowest available signal for "the caller
/// named a part, and this is that part".
///
/// Scoped to the librarian adapter rather than changed inside `default_json_path_hint`:
/// that heuristic is right for `find`, `graph`, `state_at`, `link_scan` and the rest, and
/// one action's shape is not a reason to move a rule the others depend on.
/// docs/issues/archive/2026-09-01-heading-scoped-get-overflow-hint-points-at-metadata.md
fn scoped_body_hint(val: &Value) -> Option<String> {
    let scoped = val.get("body_meta").is_some_and(Value::is_object);
    (scoped && val.get("body").is_some()).then(|| "$.body".to_string())
}
/// `Some("$.<key>")` when a buffered librarian result is mostly **text** and its only arrays are
/// indexes, `None` to leave the general heuristic in place.
///
/// `default_json_path_hint` picks the largest array by element COUNT. A string is never a
/// candidate for it, so `librarian(action="context")` — `{markdown, included_ids[21], scope}`,
/// 48,839 B measured 2026-10-05 — advertised `$.included_ids[*]`: 21 opaque ids, while the packed
/// artifacts the caller asked for sat at `$.markdown`. The envelope's own summary line even
/// said `$.markdown starts: …`, so the summary and the hint disagreed about where the content
/// was.
///
/// **The rule: an array of scalars is an index, and a text field that outweighs it is the
/// payload.** It is deliberately not "prefer strings over arrays". An array of RECORDS is a
/// result set, and projecting a field across it is worth more than a prose blob beside it, so
/// the presence of any array of records anywhere within the default's own depth bound keeps
/// the default — an augmented tracker's `$.augmentation.params.tasks[*]` still wins over its
/// `body`. And a string that does not outweigh the index (a short note beside 200 ids) keeps
/// it too, because then the ids ARE the bulk.
///
/// **Bulk decides, on purpose, even when the index is a list of useful strings.** A 12,000 B
/// `report` beside 200 file paths hints `$.report`, where the default said `$.paths[*]`. The rule
/// cannot know which of the two the caller wants, so it follows the bytes: the field that holds
/// most of the buffer is the one an agent is least able to reach by line-slicing it. Neither is
/// lost: both are one `json_path` away by key, and a wrong guess is answered by an error that
/// lists the keys. Pinned by `bulk_decides_between_a_report_and_a_list_of_paths`, on both sides.
///
/// Scoped to the librarian adapter, like [`scoped_body_hint`] and for the same reason: the
/// default is right for `find`, `graph`, `state_at`, `link_scan` and the rest.
fn dominant_text_hint(val: &Value) -> Option<String> {
    let obj = val.as_object()?;
    let (key, text) = obj
        .iter()
        .filter_map(|(k, v)| v.as_str().map(|s| (k.as_str(), s)))
        .max_by_key(|(_, s)| s.len())?;
    // `$.key` can only be written for a plain identifier; anything else is left to the
    // default rather than guessed at. (An empty string needs no guard of its own: its length
    // is 0, which never outweighs the index, so the size check below already declines it.)
    if !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let mut has_records = false;
    let mut largest_index_bytes = 0;
    scan_arrays(val, 0, &mut has_records, &mut largest_index_bytes);
    if has_records || text.len() <= largest_index_bytes {
        return None;
    }
    Some(format!("$.{key}"))
}

/// What arrays does `v` hold, within the depth `default_json_path_hint` itself searches?
///
/// Records the presence of any array whose elements are objects or arrays (`has_records`) and
/// the serialized size of the largest array of scalars (`largest_index_bytes`). Descends through
/// objects only, never into arrays, and stops at `ARRAY_SEARCH_MAX_DEPTH` — the SAME constant
/// `find_largest_array` in `core/types.rs` uses, so this rule and the default it defers to cannot
/// disagree about which arrays exist.
fn scan_arrays(v: &Value, depth: usize, has_records: &mut bool, largest_index_bytes: &mut usize) {
    let Some(map) = v.as_object() else {
        return;
    };
    for child in map.values() {
        match child {
            Value::Array(items) => {
                if items.iter().any(|e| e.is_object() || e.is_array()) {
                    *has_records = true;
                } else {
                    *largest_index_bytes = (*largest_index_bytes).max(child.to_string().len());
                }
            }
            Value::Object(_) if depth < crate::tools::ARRAY_SEARCH_MAX_DEPTH => {
                scan_arrays(child, depth + 1, has_records, largest_index_bytes)
            }
            _ => {}
        }
    }
}

struct LibrarianAdapter {
    inner: Arc<dyn crate::librarian::tools::Tool>,
    ctx: Arc<LibToolContext>,
}

/// The `doc` parameter aliases (`query` and `q` mean `semantic`); none for any other tool.
pub(crate) fn librarian_param_aliases(tool_name: &str) -> crate::tools::param_alias::AliasMap {
    // `crate::librarian::tools::Tool` (the inner trait) has no `param_aliases`
    // method of its own — normalization is a `crate::tools::Tool` (the outer,
    // dispatch-facing trait) concern, and `LibrarianAdapter` is the one impl of
    // that trait every librarian tool shares. So per-tool aliases are declared
    // HERE, keyed on the tool name, rather than on the inner tool structs.
    //
    // `doc`'s `find` action's natural-language search parameter is `semantic`,
    // not `query` — agents habitually reach for `query`/`q` anyway (verified
    // live: `doc(find, kind="tracker", query="zzz-nonexistent")` returned
    // unfiltered results with no warning, because `query` is not a schema
    // property and silently no-ops rather than erroring). No OTHER `doc` action
    // reads `args["query"]` for a different concept — `topic` (create/update's
    // stored frontmatter field) and `filter`/`kind`/`status`
    // (structured/exact-match) are distinct properties this alias does not
    // touch — so it is safe to declare tool-wide rather than scoped to `find`.
    match tool_name {
        "doc" => &[("query", "semantic"), ("q", "semantic")],
        _ => &[],
    }
}

/// Does this call mutate anything the cross-process write guard protects?
///
/// **Reads are the closed set; everything else is a write.** The inverse —
/// enumerating the writes — is what got this wrong twice. The `artifact` arm
/// listed five mutating actions while the dispatcher routed three more
/// (`graft`, `append_entry`, `update_entry`), all unguarded; `append_entry`
/// exists *because* concurrent sessions race on entry-id allocation. The bug
/// report that found those three then missed `audit_log`, whose
/// `prune_before_ms` + `confirm=true` runs `DELETE FROM catalog_audit` and
/// whose `export=true` appends to a committed shard. Two independent
/// enumerations of one small set, both short.
///
/// The asymmetry settles the direction. An unlisted **read** is merely
/// over-serialised — it takes a lock nobody was contending for. An unlisted
/// **write** races, on a checkout that routinely carries five or more
/// concurrent sessions. So a new action, and via the final arm a new
/// librarian *tool*, is guarded on the day it is added; opting out is a
/// deliberate edit to a read set right here.
///
/// **The exception is a long read, and it is not a softening of the rule.**
/// `doctor` and `audit_log` scan the whole catalog in their common form.
/// Guarding them unconditionally would hold the write lock for the length of
/// a diagnostic and block every other session's writes behind it — trading
/// this bug for an availability one. They get a read-default arm each,
/// keyed on their own schema-documented repair opt-in and over-approximated
/// (`doctor` on `fix` being present at all, so a dry run is guarded too).
///
/// docs/issues/archive/2026-09-02-is-write-omits-five-mutating-actions-so-the-write-guard-never-fires.md
///
/// Task 4 folded the `artifact_event` tool into `doc` (`event_create` /
/// `event_list`); `event_list` joins the doc read-set below, `event_create`
/// falls through the `doc` arm's default (write), same as every other
/// mutating `doc` action. Task 6 folded the standalone `artifact_refresh`
/// tool into `doc` as `gather` / `list_stale` — both read-only (`gather`
/// collects context without writing; `list_stale` only lists), so both join
/// the doc read-set below and the old `"artifact_refresh" => false` arm is
/// gone with the tool it guarded.
pub(crate) fn librarian_call_is_write(tool_name: &str, input: &Value) -> bool {
    let action = input.get("action").and_then(Value::as_str);
    match tool_name {
        // CRUD tool. find/get/graph/state_at/event_list/gather/list_stale are
        // the only reads; create, update, move, delete, link, graft,
        // append_entry, update_entry, event_create and augment all mutate, as
        // does any action added after this line.
        //
        // The exception is an action `doc` does not advertise, or none: the handler
        // refuses it before any arm runs (`artifact::is_unknown_action`), so it cannot
        // write. Calling it a write made a read-only activation answer
        // `doc(action="read")` with "File writes are disabled" instead of naming the
        // action, and took the write lock for nothing. The default above still holds
        // for every ADVERTISED action, which is where a new mutating one appears.
        // docs/issues/archive/2026-11-08-unknown-doc-action-is-refused-as-a-read-only-write.md
        "doc" => {
            action.is_some_and(|a| !crate::librarian::tools::artifact::is_unknown_action(a))
                && !matches!(
                    action,
                    Some(
                        "find"
                            | "get"
                            | "graph"
                            | "state_at"
                            | "event_list"
                            | "gather"
                            | "list_stale"
                    )
                )
        }
        "librarian" => match action {
            // An action `librarian` does not advertise, or none, is refused by the handler
            // before any arm runs (`librarian::is_unknown_action`), so it cannot write.
            // Calling it a write made a read-only activation answer
            // `librarian(action="frobnicate")` with "File writes are disabled" instead of
            // naming the action. The default at the bottom still holds for every ADVERTISED
            // action, which is where a new mutating one appears.
            // docs/issues/archive/2026-11-09-unknown-librarian-action-is-refused-as-a-read-only-write.md
            None => false,
            Some(a) if crate::librarian::tools::librarian::is_unknown_action(a) => false,
            // Unconditional reads.
            //
            // `status` is here for a reason stronger than "it happens not to
            // write": left to the `_ => true` default it would acquire the
            // cross-process write lock, which a running `reindex` holds — so
            // the call would block until the run it is asking about finished,
            // then truthfully report that nothing is running. That is a new
            // instrument reproducing the exact non-discrimination the bug it
            // fixes is about. Pinned by
            // `librarian_status_is_a_read_or_it_cannot_observe_a_running_reindex`.
            Some("context" | "tracker_design" | "workspace_state_at" | "status") => false,
            // Conditional arms, and the polarities are NOT uniform — do not
            // copy one onto another. audit_doc_refs and legibility_scan write
            // by default and opt out on an explicit flag; link_scan, doctor
            // and audit_log read by default and opt IN.
            Some("audit_doc_refs") => {
                input.get("emit_tracker").and_then(Value::as_bool) != Some(false)
            }
            Some("legibility_scan") => input.get("write").and_then(Value::as_bool) != Some(false),
            Some("link_scan") => input.get("write").and_then(Value::as_bool) == Some(true),
            // Read-default because both are long full-catalog scans — see the
            // doc comment. A write mode added to either that does not route
            // through these keys must update this arm; `fix` and
            // `export`/`confirm` are the schema's own repair opt-ins.
            Some("doctor") => input.get("fix").is_some(),
            Some("audit_log") => {
                input.get("export").and_then(Value::as_bool) == Some(true)
                    || input.get("confirm").and_then(Value::as_bool) == Some(true)
            }
            // reindex, merge_worktree, and anything added later.
            _ => true,
        },
        // Every librarian tool is wrapped by the blanket map over
        // `lib_all_tools()` above, so this arm catches tools added later. It
        // returns `true` for the reason the arms above default to write: an
        // unclassified tool that mutates is the failure mode, and an
        // unclassified tool that reads costs only serialisation.
        _ => true,
    }
}

#[async_trait::async_trait]
impl crate::tools::Tool for LibrarianAdapter {
    fn name(&self) -> &str {
        self.inner.name()
    }
    /// `doc` is advertised unless the project sets `[librarian] doc_over_mcp = false`. The other
    /// librarian tool (`librarian`) is always advertised. The gate only hides: `doc` stays callable
    /// by name, and the door (`codescout call doc`) does not read this list.
    fn availability(&self, _caps: &crate::tools::ToolCapabilities) -> crate::tools::Availability {
        if self.inner.name() == "doc" {
            crate::tools::Availability::RequiresDocOverMcp
        } else {
            crate::tools::Availability::Always
        }
    }

    fn description(&self) -> &str {
        self.inner.description()
    }
    fn description_cap(&self) -> usize {
        self.inner.description_cap()
    }

    fn input_schema(&self) -> Value {
        self.inner.input_schema()
    }

    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        librarian_param_aliases(self.inner.name())
    }

    async fn call(&self, input: Value, ctx: &crate::tools::ToolContext) -> Result<Value> {
        // `doc()` bundles read and write actions under one tool name. Only the
        // mutating ones need the same worktree-activation choice edit_file /
        // edit_code / edit_markdown / create_file / approve_write already
        // require — otherwise doc(append_entry) writes silently to a tree
        // edit_file on the same path would refuse. This is the one place that
        // sees BOTH the core ToolContext (`.agent`, which the guard reads) and
        // the tool's `action` argument. See
        // docs/issues/archive/2026-09-03-the-worktree-write-guard-covers-file-writes-and-no-doc-action.md.
        //
        // Keyed on whether THIS call can write, not on the action name: a dry-run
        // `delete`/`graft` preview writes nothing and must reach the tool. See
        // `doc_call_can_write`.
        //
        // A call that fails its own argument validation cannot write either, so it gets the
        // tool's corrected-call error rather than "Write blocked": `preflight` is the pure
        // parse each write tool begins with, run ahead of the guard. It never writes, so
        // running it first cannot let a write past the guard.
        if self.inner.name() == "doc" && doc_call_can_write(&input) {
            crate::librarian::tools::artifact::preflight(&input)
                .map_err(bridge_recoverable_error)?;
            crate::tools::guard_worktree_write(ctx)
                .await
                .map_err(bridge_recoverable_error)?;
        }

        // Honor the per-request `workspace=` pin the dispatcher stashed in
        // `ctx.workspace_override` — resolve the pinned workspace's focused root
        // (resident-on-demand) exactly as every other pinnable tool does, rather
        // than always reaching for the session-default active project. Without
        // this, a librarian call pinned to a foreign workspace silently scoped to
        // the session project and returned the wrong repo's rows (fails
        // silent-wrong). An unresolvable pin surfaces loudly instead of falling
        // back. See docs/issues/archive/2026-07-17-artifact-find-ignores-workspace-pin.md.
        let active_root = self.active_root(ctx).await?;
        let lib_ctx = self.derive_ctx(
            active_root.as_deref(),
            ctx.progress.clone(),
            call_tool_timeout_secs(ctx).await,
            call_write_lock_timeout_secs(ctx).await,
        );
        // Best-effort, throttled (24h) catalog GC reconcile — piggybacks on the
        // first librarian call per session/interval rather than the literal
        // `workspace(activate)` call, since the shared catalog handle only
        // exists here (inside the librarian adapter), not on the core
        // `ToolContext` that `ActivateProject`/`Workspace` receive. Uses a
        // non-blocking try_lock and swallows all errors — see
        // `gc::maybe_reconcile` for the full contract.
        crate::librarian::catalog::gc::maybe_reconcile(
            &lib_ctx.catalog,
            chrono::Utc::now().timestamp_millis(),
        );
        self.inner
            .call(&lib_ctx, input)
            .await
            .map_err(bridge_recoverable_error)
    }

    /// The write gate of this tool's context for the call `ctx` makes ([`derived_writes_open`]):
    /// the context [`LibrarianAdapter::derive_ctx`] builds for a call, over the root the call
    /// resolves to. `false` when the root cannot be resolved (no project, an unresolvable pin): the
    /// caller then keeps the refusal it has for a closed gate.
    ///
    /// [`derived_writes_open`]: crate::librarian::tools::derived_writes_open
    async fn derived_writes_open(&self, ctx: &crate::tools::ToolContext) -> bool {
        let Ok(active_root) = self.active_root(ctx).await else {
            return false;
        };
        let lib_ctx = self.derive_ctx(
            active_root.as_deref(),
            None,
            crate::config::project::DEFAULT_TOOL_TIMEOUT_SECS,
            crate::config::project::DEFAULT_WRITE_LOCK_TIMEOUT_SECS,
        );
        crate::librarian::tools::derived_writes_open(&lib_ctx).is_ok_and(|open| open.is_some())
    }

    fn is_write(&self, input: &Value) -> bool {
        librarian_call_is_write(self.inner.name(), input)
    }

    /// The call shapes whose FIRST occurrence in a session is held until the
    /// caller has read the guide section that warns about them
    /// ([`Tool::is_destructive`]). Decided on the EFFECT of the call, from `input`:
    ///
    /// - `doc` `move` mints a NEW artifact id (id = sha256 of the path), dangling
    ///   every citation of the old one, and is not a dry run.
    /// - `doc` `delete`/`graft`/`rekey_prefix` are dry runs until `force: true`, and
    ///   `doc` `update` is behind the >50% body-shrink guard until `force: true`: held
    ///   only WHEN forced. (A held call needs a declared section; `graft` and
    ///   `rekey_prefix` have none today, so the gate runs them: it never holds
    ///   without text to show.)
    /// - `librarian` `merge_worktree` folds a worktree's shadow rows onto main
    ///   (or, with `abandon`, deletes them) and is a dry run only when `dry_run`
    ///   is explicitly true.
    ///
    /// Not widened to dry-run-by-default calls: an unforced `delete`/`graft`/
    /// `rekey_prefix`, an unconfirmed `librarian` `fix`. Holding those would buy a
    /// stall and no protection.
    fn is_destructive(&self, input: &Value) -> bool {
        let action = input.get("action").and_then(Value::as_str);
        let forced = input.get("force").and_then(Value::as_bool) == Some(true);
        match (self.inner.name(), action) {
            ("doc", Some("move")) => true,
            // Decided on the EFFECT, as `merge_worktree`/`dry_run` below: these are
            // dry runs (or, for `update`, behind the body-shrink guard) until
            // `force: true`, and a forced one applies. An unforced call is harmless
            // on a first call and is not held.
            ("doc", Some("delete" | "graft" | "rekey_prefix" | "update")) => forced,
            ("librarian", Some("merge_worktree")) => {
                input.get("dry_run").and_then(Value::as_bool) != Some(true)
            }
            _ => false,
        }
    }

    fn relevant_guide_topic(&self, result: &Value) -> Option<&str> {
        // Three guides serve this tool and only one can be delivered per call.
        //
        // An overflowing result wins first. Unlike `symbols`/`references`/`call_graph`
        // (`Symbols::relevant_guide_topic`), which self-report their OWN truncation as
        // `result["overflow"]` before this is even called, `doc(find|get)` sets neither
        // `overflow` nor `output_id` on its raw pre-buffer value -- those two only exist
        // on the envelope `call_content` builds AFTER this function returns, from the
        // generic byte-threshold path. So `result.get("overflow").is_some() ||
        // result.get("output_id").is_some()` -- the check this adapter shipped with
        // first, copied from `Symbols` -- is dead code here: always false, on every
        // call, overflowing or not. It passed its own unit test only because that test
        // hand-inserted an `output_id` key no real `doc()` call ever produces at this
        // point in the pipeline; the test mutated its input rather than exercising the
        // production path. Caught live: rebuilding and reconnecting, the exact overflow
        // + tracker-path call from the T-33 investigation still routed to
        // `tracker-conventions`, proving the shipped condition never fires.
        //
        // The fix computes the SAME formula `call_content` uses for its independent
        // `PostCtx::overflowing` gate (`src/engines/coordinator.rs`) -- `overflowing` is
        // precomputed there because deciding it needs the serialised JSON, which the
        // coordinator does not hold, and `relevant_guide_topic` does not hold `json`
        // either, only `result`, so it is recomputed here. `emit_guide_sections` gates
        // `"progressive-disclosure"` on `ctx.overflowing` regardless of what this
        // function names, so if this ever drifts from that formula the topic silently
        // stops firing again rather than erroring -- keep the two in lockstep:
        // `response_fits` (`src/tools/core/response_fit.rs`) measures `result` compact and
        // without a cut record, as `call_content` measures its `json`, and `result` here has
        // already had its record stripped by `clip_prebuffered_envelope`.
        //
        // A response naming a path under `docs/trackers/` is a tracker operation, and
        // `tracker-conventions` (what a box is, the citation grammar, the two entry lines) is
        // what the caller is about to need. A bug file's own procedure is not here: it lives in
        // the repo's bug template, so a path under `docs/issues/` routes nowhere on its own and
        // a bug file's move is `librarian`'s. Nothing fired this before 2026-08-16 — it was
        // authored, pointed at, and never connected. `librarian` remains the default for
        // everything else.
        //
        // Result-based rather than input-based because `call_content` moves `input` into
        // `call()` before the hint is computed, while the result is in scope and already
        // carries `abs_path` on every artifact response. No clone, no plumbing.
        //
        // The ledger deduplicates per topic, so a session doing tracker work can receive
        // both over its lifetime — the two largest guides in the corpus, by a wide margin
        // (34.7 KB + 20.1 KB, measured 2026-08-27; the third-largest is 11.7 KB). That is
        // the byte tension BL-25 records; the corpus cut is the answer to it, not
        // withholding the guide.
        //
        // The RELATION is what carries the point and it survives growth; the figures are a
        // dated snapshot on purpose. An undated one here read "10.4 KB" for eleven days
        // while the file grew to 3.4x that — and the same sentence's other figure was
        // accurate to 1%, with nothing to tell a reader which was which. See
        // `claim-decay:DC-1`, which is also why the sibling claim in `server.rs` was
        // deleted outright rather than corrected: there the number did no work.
        //
        // See `docs/issues/archive/2026-08-16-cap-evicted-guidance-lands-in-guides-nothing-triggers.md`.
        let overflowing = !crate::tools::response_fits(result)
            || result
                .as_object()
                .and_then(|o| o.get("output_id"))
                .and_then(|v| v.as_str())
                .is_some();
        if overflowing {
            return Some("progressive-disclosure");
        }
        Some(librarian_content_topic(result))
    }

    /// Point a buffered `doc(get)` at its **body**, not at the largest array in the
    /// envelope. Decision extracted to [`scoped_body_hint`] so a test can reach it without
    /// building an adapter — the same shape `format_compact` uses for
    /// `librarian_compact_summary`.
    /// docs/issues/archive/2026-09-01-heading-scoped-get-overflow-hint-points-at-metadata.md
    fn json_path_hint(&self, val: &Value) -> String {
        scoped_body_hint(val)
            .or_else(|| dominant_text_hint(val))
            .unwrap_or_else(|| crate::tools::default_json_path_hint(val))
    }

    fn format_compact(&self, result: &Value) -> Option<String> {
        librarian_compact_summary(self.inner.name(), result)
    }
}

impl LibrarianAdapter {
    /// The root a call of this tool resolves against: the call's `workspace` pin (resolved the way
    /// every pinnable tool resolves it, so an unresolvable pin is a refusal and never a fall back to
    /// the session's project), else the active project's root, else `None`.
    async fn active_root(
        &self,
        ctx: &crate::tools::ToolContext,
    ) -> Result<Option<std::path::PathBuf>> {
        if let Some(pin) = ctx.workspace_override.as_deref() {
            return Ok(Some(
                ctx.agent
                    .require_project_root_for(Some(pin))
                    .await
                    .map_err(bridge_recoverable_error)?,
            ));
        }
        let inner = ctx.agent.inner.read().await;
        Ok(inner.active_project().map(|p| p.root.clone()))
    }

    /// Build a fresh `LibToolContext` for a single tool call, using the
    /// host's currently-active project to derive `current_project`. The
    /// catalog/workspace/rules/embedding stay shared with the boot-time ctx; `tool_timeout_secs` and
    /// `write_lock_timeout_secs` are the call's own ([`call_tool_timeout_secs`] and
    /// [`call_write_lock_timeout_secs`] in `call`), parameters so no caller can leave the boot
    /// context's in place.
    fn derive_ctx(
        &self,
        active: Option<&std::path::Path>,
        progress: Option<Arc<crate::tools::progress::ProgressReporter>>,
        tool_timeout_secs: u64,
        write_lock_timeout_secs: u64,
    ) -> LibToolContext {
        let current_project = active.and_then(|p| match std::fs::canonicalize(p) {
            Ok(abs_path) => {
                let git_root = crate::librarian::current_project::lookup_git_root(&abs_path)
                    .unwrap_or_else(|| abs_path.clone());
                let main_root = if crate::librarian::current_project::is_linked_worktree(&git_root)
                {
                    crate::librarian::current_project::worktree_main_root(&git_root)
                        .and_then(|p| std::fs::canonicalize(&p).ok().or(Some(p)))
                } else {
                    None
                };
                let project_local =
                    crate::librarian::current_project::load_project_umbrellas(&abs_path);
                // Umbrella membership is a property of the PROJECT, not the
                // checkout — resolve it against the main root (when present)
                // so worktree sessions keep umbrella scope.
                let umbrella = crate::librarian::current_project::resolve_umbrella(
                    main_root.as_deref().unwrap_or(&abs_path),
                    &project_local,
                    &self.ctx.workspace.umbrellas,
                );
                Some(Arc::new(
                    crate::librarian::current_project::CurrentProject {
                        abs_path,
                        git_root,
                        main_root,
                        umbrella,
                    },
                ))
            }
            Err(err) => {
                tracing::warn!("active project path unresolvable: {} ({err})", p.display());
                None
            }
        });

        LibToolContext {
            catalog: Arc::clone(&self.ctx.catalog),
            workspace: Arc::clone(&self.ctx.workspace),
            rules: Arc::clone(&self.ctx.rules),
            embedding: self.ctx.embedding.clone(),
            artifact_store: self.ctx.artifact_store.clone(),
            derived_vectors: self.ctx.derived_vectors.clone(),
            current_project,
            lsp: Arc::clone(&self.ctx.lsp),
            // Carried over rather than re-resolved: this rebuilds a per-call context from
            // the long-lived one, and re-reading the environment here would reintroduce
            // the ambient dependency the field exists to remove.
            temp_guard: self.ctx.temp_guard.clone(),
            // Comes from the CORE context, not `self.ctx` — this is the one place the two
            // context types meet, and the progress reporter is per-call state that only
            // the core side receives. `None` when the client sent no progress token.
            progress,
            // Carried over like `temp_guard`: a per-call context rebuilt without it would read
            // the old catalog on every MCP call while every test of the constructor passed.
            derived: self.ctx.derived,
            tool_timeout_secs,
            write_lock_timeout_secs,
            // Carried over like `derived`: the switch is resolved once at startup, never per call.
            derived_writes_off: self.ctx.derived_writes_off,
        }
    }
}

/// The guide a librarian result points at when it does not overflow: `tracker-conventions` for a
/// result that names a tracker path, `librarian` for everything else.
///
/// `relevant_guide_topic` (the MCP server) and the door (`codescout call`) both call it, so a `doc`
/// call is routed to the same topic on both paths and the two cannot drift.
pub(crate) fn librarian_content_topic(result: &Value) -> &'static str {
    if names_tracker_path(result) {
        "tracker-conventions"
    } else {
        "librarian"
    }
}

/// Whether a librarian response names a path under the tracker directory or the box directory
/// (`docs/boxes/`).
///
/// Scans `abs_path`/`rel_path` at the top level and one level into a `find`-style `items`
/// array, plus `path` inside a `doctor`-style `violations` array — deliberately shallow. A
/// deep walk over an arbitrarily large response to choose a guide would cost more than the
/// guide saves, and the shallow form covers the shapes that actually carry a path:
/// `get`/`create` return one at the top level, `find` returns them per item, `doctor`
/// returns them per violation under a differently-named key, and `move` returns the pair it
/// moved between as `old_abs_path`/`new_abs_path` (read since 2026-10-17, so an archive
/// reaches the archive sections).
///
/// **The writes that return only `{id, ...}` or the bare `"ok"` are given a path before they get
/// here** (`write_target_id`/`name_the_target`, `src/librarian/tools/artifact.rs`):
/// `append_entry`, `update_entry`, `augment` and `link`, each naming the row whose file it
/// wrote. Still unnamed, and so still `librarian`'s: EVERY `update`, status change included
/// (naming one delayed librarian's § *Choosing a mode* and § *The shrink guard*, the warnings
/// against wiping a body), `delete`, `rekey_prefix`, `state_at`, `event_*`, `graph`, `gather`. See
/// `docs/boxes/quality/bugs/2026-11-22-tracker-conventions-sections-that-a-write-needs-are-declared.md`.
///
/// Each shape is enumerated explicitly because a missing one fails as a *wrong guide*
/// rather than as an error — see
/// `docs/issues/archive/2026-08-20-doctor-entry-validity-rows-never-route-to-tracker-conventions.md`
/// for the case where `doctor` was the missing shape.
///
/// Separators are normalized before matching. This paragraph used to claim a forward-slash
/// comparison was safe — `rel_path` stored forward-slash, `abs_path` relativized before the
/// hint is computed. Neither guarantee holds on Windows, where a backslash-spelled response
/// path matched nothing and the caller silently got the general `librarian` guide. Measured
/// under wine 2026-08-26, once Git Bash was available there to separate this from the eight
/// no-POSIX-shell failures it had been hiding behind.
fn names_tracker_path(result: &Value) -> bool {
    // `list_stale` reuses `find`'s `items[].abs_path` shape, so the scan below matches it by
    // coincidence, and its caller needs the refresh cycle in `librarian` § Augmentation
    // Lifecycle (declared for `doc.list_stale`), not tracker conventions. `threshold_hours`
    // is carried by no other librarian result. See
    // `docs/issues/2026-10-17-doc-list-stale-on-an-augmented-tracker-routes-to-tracker-conventions-and-gets-only-the-preamble.md`.
    if result.get("threshold_hours").is_some() {
        return false;
    }
    names_path_containing(result, "docs/trackers/")
        || names_path_containing(
            result,
            &format!("{}/", crate::librarian::lifecycle::layout::BOXES_DIR),
        )
}

/// Compact summary shown in place of a buffered librarian response.
///
/// Ordered deliberately, because `truncate_compact` cuts from the **tail**: anything
/// below can be lost, so incompleteness signals lead.
///
/// 1. **Incompleteness.** First any **cut finding array** (`counts.truncated`), named as
///    `name[shown of total]` — see [`finding_truncation_summary`] for why the warning
///    cannot live in the emitting tool's own `hint`. Then `doctor`'s elided rows
///    ([`elided_rows_summary`]), the checks it did not run ([`not_run_summary`]) and the
///    checkouts it served from another store than their derived index ([`served_summary`]).
///    Then the `doc(get)` body cap
///    (`$.overflow.shown_lines`), then any other action's own `$.overflow.hint`. A body large enough to trip the cap also
///    exceeds the inline budget, so without promotion the warning is buffered away and an
///    agent extracts `$.body`, sees ~500 lines and never learns it was truncated — that
///    silent loss caused duplicate sections written from a short-read line count
///    (`docs/issues/archive/2026-07-09-artifact-get-full-true-body-silent-truncation.md`).
///    The generic hint half was found by measurement: `librarian(context)` returned 10 of
///    50 candidates with discovery capped, and the envelope said only "15357 bytes".
///
/// 2. **The answer the action was asked for** — matched titles for `find`, section
///    headings for `get`, and a head-preview of whichever field actually holds the prose.
///    Previously the body-cap warning was the *only* case, so every other response fell
///    through to the generic envelope and the call returned no payload at all: 104
///    `artifact` overflows in the live corpus, each a guaranteed wasted turn. BL-19.
///
/// 3. **The generic shape description**, appended rather than displaced. `format_compact`
///    *replaces* the fallback in `ToolContext::call_content` (`unwrap_or_else`), so
///    returning `Some` here would otherwise drop the top-level key list a `json_path` is
///    aimed with — trading one gap for another.
///
/// Returns `None` when there is nothing to add, leaving the generic describer in place
/// rather than replacing it with something worse.
fn librarian_compact_summary(inner_name: &str, result: &Value) -> Option<String> {
    let is_artifact = inner_name == "doc";
    let mut lines: Vec<String> = Vec::new();

    // Leads, per the ordering rule above: a cut finding array is the strongest
    // incompleteness signal a librarian result carries, because absence from a
    // truncated bucket reads as a clean answer rather than as a missing one.
    // Keyed on shape, not tool, so it is inert for artifact-shaped results.
    if let Some(cut) = finding_truncation_summary(result) {
        lines.push(cut);
    }
    if let Some(elided) = elided_rows_summary(result) {
        lines.push(elided);
    }
    if let Some(not_run) = not_run_summary(result) {
        lines.push(not_run);
    }
    if let Some(served) = served_summary(result) {
        lines.push(served);
    }

    // Tracks whether `$.overflow` has already been fully described by one of the two
    // dedicated renderers below, so the generic fallback at the end does not restate it.
    // `body_truncation_warning` and `overflow_hint` are mutually exclusive by construction
    // (the latter declines exactly when `shown_lines` is present, which is the former's
    // trigger), so at most one of them ever fires per result — but describe_payload_shape's
    // one-level object descent (bug fa1c5777998404d1) now surfaces `overflow`'s own scalar
    // fields too, and without this exclusion that duplicates whichever count the dedicated
    // line above already announced. See
    // `compact_summary_promotes_an_overflow_hint_from_any_librarian_tool`'s body-cap case.
    let mut overflow_already_described = false;

    // Artifact-shaped messages stay gated on the tool, so another librarian action
    // carrying a similar-looking field is never described as an artifact body.
    if is_artifact {
        if let Some(warning) = body_truncation_warning(result) {
            lines.push(warning);
            overflow_already_described = true;
        }
    }
    if let Some(hint) = overflow_hint(result) {
        lines.push(hint);
        overflow_already_described = true;
    }
    if is_artifact {
        if let Some(matched) = matched_items_summary(result) {
            lines.push(matched);
        } else if let Some(sections) = section_headings_summary(result) {
            lines.push(sections);
        }
    }
    if let Some(preview) = dominant_text_preview(result) {
        lines.push(preview);
    }

    if lines.is_empty() {
        return None;
    }

    // The generic shape describer runs over `result` unchanged UNLESS `overflow` was
    // already announced above — in which case it runs over a shallow copy with that one
    // key removed, so it still describes everything else (candidates_capped, a sibling
    // `scope`, whatever a future action adds) without repeating the count a louder,
    // more specific line already gave.
    let trimmed;
    let shape_source = if overflow_already_described {
        match result.as_object() {
            Some(map) if map.contains_key("overflow") => {
                let mut m = map.clone();
                m.remove("overflow");
                trimmed = Value::Object(m);
                &trimmed
            }
            _ => result,
        }
    } else {
        result
    };
    if let Some(shape) = crate::tools::format::describe_payload_shape(shape_source) {
        lines.push(shape);
    }
    Some(lines.join("\n  "))
}

/// The `get` body-cap warning, promoted out of `$.overflow` so it survives buffering.
fn body_truncation_warning(result: &Value) -> Option<String> {
    let overflow = result.get("overflow")?.as_object()?;
    let shown = overflow.get("shown_lines")?.as_u64()?;
    let total = overflow.get("total_lines")?.as_u64()?;
    Some(format!(
        "artifact body TRUNCATED — only {shown} of {total} lines are in $.body \
         (soft cap). $.body is NOT the complete body. Read the rest with a narrower \
         selector — doc(get, id=…, heading=\"<section>\") or start_line=N, \
         end_line=M — or see $.overflow for total_lines and top-level headings."
    ))
}

/// Any *other* action's incompleteness signal, promoted out of `$.overflow.hint`.
///
/// Each librarian action carries its own: `context` reports omitted candidates and
/// capped discovery, `find` reports more-in-scope. Buffered away, a partial answer reads
/// as a complete one — measured 2026-08-16, a `context` call returned 10 of 50 candidates
/// with discovery capped while its envelope said only `"15357 bytes … 4 keys"`.
///
/// Declines on the `doc(get)` body cap, which [`body_truncation_warning`] states
/// more loudly and more specifically just above.
fn overflow_hint(result: &Value) -> Option<String> {
    let overflow = result.get("overflow")?.as_object()?;
    if overflow.contains_key("shown_lines") {
        return None;
    }
    let hint = overflow.get("hint")?.as_str()?;
    Some(format!("INCOMPLETE — {hint}"))
}

/// Name every finding array that was **cut**, as `name[shown of total]`.
///
/// `link_scan` caps each finding array at 50, records the true totals in `counts`, and
/// keeps an accurate per-array `counts.truncated` map beside them. All three are correct
/// and none of them reaches the caller: once the payload overflows it is buffered, and
/// the envelope carries only the generic shape line, which renders every array as
/// `dangling[50]` — indistinguishable from fifty findings.
///
/// So a reader who searches a bucket for a token and does not find it has searched
/// **7.8%** of the population with nothing on the surface saying so. Measured 2026-08-30
/// on this repo: `dangling` 50 of 637, `ambiguous` 50 of 551 — the two buckets a reader
/// is most likely to interrogate are the two truncated hardest.
/// `docs/issues/archive/2026-08-30-link-scan-truncation-is-accurate-and-unreachable.md`.
///
/// **Why here and not in `link_scan`'s own `hint`,** which the bug file proposed as the
/// cheapest fix: that `hint` is a key *inside* the payload (`link_scan/mod.rs`), so it is
/// buffered away by the very overflow that creates the defect. Writing the warning there
/// would place it in the one location the caller demonstrably does not read — and a test
/// asserting on it would pass while the bug stayed live, which is the same shape as
/// asserting on `counts`.
///
/// Keyed on the **shape** rather than the tool name, so any librarian action adopting the
/// `counts.truncated` convention is covered without a second edit here. The shape is
/// specific enough not to collide: a `counts.truncated` object of booleans whose keys name
/// sibling arrays.
///
/// Reports only arrays flagged `true`. Naming untruncated ones too would teach the reader
/// that this line means *every* array, and the next genuinely cut bucket would read as
/// already accounted for.
fn finding_truncation_summary(result: &Value) -> Option<String> {
    let counts = result.get("counts")?.as_object()?;
    let truncated = counts.get("truncated")?.as_object()?;

    // The window the caller actually received. Without it a paged response renders
    // `dangling[37 of 637]` at offset 600 — a true-looking understatement of exactly the
    // kind this line exists to prevent, and one that gets MORE wrong the further a caller
    // has paged, i.e. the more work they did to be sure.
    //
    // Absent (any pre-window producer, or a non-link_scan action adopting `counts`) reads
    // as 0, which is what an unpaged response means and keeps that rendering unchanged.
    let offset = counts
        .get("findings_window")
        .and_then(|w| w.get("offset"))
        .and_then(Value::as_u64)
        .unwrap_or(0);

    let mut cut: Vec<String> = Vec::new();
    for (name, was_cut) in truncated {
        if was_cut.as_bool() != Some(true) {
            continue;
        }
        // A flag without its pair is not reportable as `N of M`. Skip rather than
        // abandon the whole summary: one malformed entry must not suppress the
        // warning for its siblings, which would be this defect again.
        let Some(shown) = result.get(name).and_then(Value::as_array).map(Vec::len) else {
            continue;
        };
        let Some(total) = counts.get(name).and_then(Value::as_u64) else {
            continue;
        };
        cut.push(match offset {
            0 => format!("{name}[{shown} of {total}]"),
            n => format!("{name}[{shown} from {n} of {total}]"),
        });
    }

    if cut.is_empty() {
        return None;
    }
    Some(format!(
        "TRUNCATED: {} — absence from a cut list is not evidence.",
        cut.join(", ")
    ))
}

/// The same incompleteness signal under `doctor`'s shape: `summary.shown` against
/// `summary.total`, with no per-array `counts.truncated` map.
///
/// Kept separate from [`finding_truncation_summary`] rather than folded into it, because
/// the two answer different questions. That one reports **which** arrays were cut, from a
/// map that names them; this one reports **how many** rows a single set lost, from a pair
/// of totals. Merging them would need a union shape that fits neither and would make each
/// branch harder to read than the two functions are.
///
/// **Latent, not live, and that is the argument for it.** Measured 2026-08-31 on this
/// repo: `total: 136, shown: 136` — nothing elided, because only 5 `abs_path_outside_
/// managed_roots` rows existed against a window of 10. Both of `doctor`'s `retain` passes
/// are deliberate and both can cut. When one does, the envelope will read `violations[N]`
/// exactly as it does on a complete run, so nothing prompts anyone to look; the bug file
/// records `417 of 1314` on another machine.
///
/// Names the array whose length matches `shown` so the reader knows which set shrank,
/// falling back to `rows` when no array matches — a wrong name would be worse than none,
/// and `shown`/`total` alone still carry the finding.
fn elided_rows_summary(result: &Value) -> Option<String> {
    let summary = result.get("summary")?.as_object()?;
    let total = summary.get("total")?.as_u64()?;
    let shown = summary.get("shown")?.as_u64()?;
    if shown >= total {
        return None;
    }

    let name = result
        .as_object()
        .into_iter()
        .flatten()
        .find(|(_, v)| v.as_array().is_some_and(|a| a.len() as u64 == shown))
        .map_or("rows", |(k, _)| k.as_str());

    Some(format!(
        "TRUNCATED: {name}[{shown} of {total}] — absence from a cut list is not evidence."
    ))
}

/// The checks a `doctor` report tried and could not run (`summary.not_run`, E4d-R14), named so
/// a buffered report still says so. An opted-in report whose derived index will not open runs
/// its catalog checks and lists the derived checks here; buffered away, the envelope reads like
/// a complete report, and "not_run says so" is the whole of R14's mitigation.
///
/// Silent on an absent or empty list (the old path, and a derived run where every check ran).
/// One line: each distinct check, then each distinct `scope: reason` once, so a report that lists
/// several checks for one checkout, or one check for several, stays short.
fn not_run_summary(result: &Value) -> Option<String> {
    fn field<'a>(entry: &'a Value, name: &str) -> &'a str {
        entry.get(name).and_then(Value::as_str).unwrap_or("?")
    }
    let entries = result.get("summary")?.get("not_run")?.as_array()?;
    if entries.is_empty() {
        return None;
    }
    let mut checks: Vec<&str> = Vec::new();
    for check in entries.iter().map(|e| field(e, "check")) {
        if !checks.contains(&check) {
            checks.push(check);
        }
    }
    let mut causes: Vec<String> = Vec::new();
    for e in entries {
        let cause = format!("{}: {}", field(e, "scope"), field(e, "reason"));
        if !causes.contains(&cause) {
            causes.push(cause);
        }
    }
    Some(format!(
        "NOT RUN: {} ({}) — a zero cannot come from a check that did not run; see $.summary.not_run.",
        checks.join(", "),
        causes.join("; ")
    ))
}

/// The member checkouts a `doctor` report served from somewhere other than their derived index
/// (`summary.served`, E4d-R16): each by name and source (`old_catalog`, `pending`, `failed`), so
/// a buffered report still says which counts read the old catalog. Silent when `served` is
/// absent (the old path) or every member was served from its index.
fn served_summary(result: &Value) -> Option<String> {
    let entries = result.get("summary")?.get("served")?.as_array()?;
    let source = |e: &Value| {
        e.get("source")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string()
    };
    let others: Vec<String> = entries
        .iter()
        .filter(|e| source(e) != "derived")
        .map(|e| {
            let member = e.get("member").and_then(Value::as_str).unwrap_or("?");
            format!("{member} ({})", source(e))
        })
        .collect();
    if others.is_empty() {
        return None;
    }
    Some(format!(
        "SERVED: {} of {} checkouts from their derived index; {} from the old catalog — see \
         $.summary.served.",
        entries.len() - others.len(),
        entries.len(),
        others.join(", ")
    ))
}

/// The largest string field, previewed by its head.
///
/// Shape alone is not an answer. `librarian(context)` described itself as
/// `"4 keys: markdown, included_ids, overflow, scope"` while `markdown` *was* the whole
/// answer — named, never shown. Naming the field and showing its opening is usually
/// enough to decide whether the buffer needs reading at all.
///
/// Bounded hard on both ends: below `MIN_LEN` the generic describer already prints the
/// value verbatim, so a preview would repeat it; above `PREVIEW_CHARS` we would be
/// inlining the payload and undoing the buffering that produced this envelope.
fn dominant_text_preview(result: &Value) -> Option<String> {
    /// `describe_payload_shape` prints strings up to 60 bytes verbatim; well clear of it.
    const MIN_LEN: usize = 200;
    const PREVIEW_CHARS: usize = 240;

    let (key, text) = result
        .as_object()?
        .iter()
        .filter_map(|(k, v)| v.as_str().map(|s| (k, s)))
        .filter(|(_, s)| s.len() >= MIN_LEN)
        .max_by_key(|(_, s)| s.len())?;

    // Newlines would break the one-line-per-part layout the caller reads this as.
    let head: String = text
        .chars()
        .take(PREVIEW_CHARS)
        .collect::<String>()
        .replace('\n', " ⏎ ");
    Some(format!("$.{key} starts: {head}…"))
}

/// `find` (and any action answering with `items`) summarised by what it matched.
///
/// The generic describer can only report the array's *length* — `items[50]` — which is
/// the one thing the caller did not ask. Titles are the answer; ids are what make the
/// follow-up call possible without a second lookup; status is what a triage query is
/// usually filtering on.
fn matched_items_summary(result: &Value) -> Option<String> {
    /// Eight rows is roughly 800 bytes — informative without crowding out the shape
    /// description below it, and well inside `COMPACT_SUMMARY_MAX_BYTES`.
    // cap-class: RESULT_CAP librarian.summary_items — probed
    const MAX_ITEMS: usize = 8;
    // cap-class: RESULT_CAP librarian.summary_title — probed
    const MAX_TITLE: usize = 72;

    let items = result.get("items")?.as_array()?;
    if items.is_empty() {
        return None;
    }

    let mut out = format!("{} matched:", items.len());
    for item in items.iter().take(MAX_ITEMS) {
        // The name a follow-up call takes: the item's `id`, else its `key` (the derived path
        // leaves `id` out where a key can address the document, E4c-2).
        let id = crate::librarian::tools::derived_read::reference_of(item)
            .unwrap_or_else(|| "?".to_string());
        let status = item.get("status").and_then(Value::as_str).unwrap_or("-");
        let title = item
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("<untitled>");
        out.push_str(&format!(
            "\n    {id} [{status}] {}",
            ellipsize(title, MAX_TITLE)
        ));
    }
    if items.len() > MAX_ITEMS {
        out.push_str(&format!(
            "\n    … +{} more — narrow the filter, or read them from the buffer",
            items.len() - MAX_ITEMS
        ));
    }
    Some(out)
}

/// `get` summarised by its section headings.
///
/// `title` and `status` already survive as short scalars in the generic description;
/// headings do not, and they are what tells the caller which narrower
/// `doc(get, heading="…")` call to make instead of pulling the whole body out of
/// the buffer. Rendered with their level markers so a heading can be passed straight
/// back as that argument.
///
/// This is one side of a cross-file contract with `stub_preview` (`src/librarian/tools/get.rs`):
/// this function reads `preview.headings` as an array via `.as_array()?` and early-returns
/// `None` the instant that fails. `stub_preview` replaces that array with a string note
/// (`HEADINGS_OMITTED_NOTE`) whenever `doc(get)`'s caller already selected a body — so a
/// body-selected `get` produces no "sections: …" line here, silently, for free. That is the
/// intended effect, not a bug in this function: the caller already picked a section, and a
/// redundant list of every section would answer a question they did not ask.
fn section_headings_summary(result: &Value) -> Option<String> {
    // cap-class: RESULT_CAP librarian.summary_headings — probed
    const MAX_HEADINGS: usize = 14;

    let headings = result.get("preview")?.get("headings")?.as_array()?;
    let rendered: Vec<String> = headings
        .iter()
        .take(MAX_HEADINGS)
        .filter_map(|h| {
            let text = h.get("text").and_then(Value::as_str)?;
            let level = h
                .get("level")
                .and_then(Value::as_u64)
                .unwrap_or(2)
                .clamp(1, 6);
            Some(format!("{} {text}", "#".repeat(level as usize)))
        })
        .collect();
    if rendered.is_empty() {
        return None;
    }

    let mut out = format!("sections: {}", rendered.join(" · "));
    if headings.len() > rendered.len() {
        out.push_str(&format!(" · … +{} more", headings.len() - rendered.len()));
    }
    Some(out)
}

/// Char-aware truncation — a byte slice would panic mid-codepoint, and artifact titles
/// carry em-dashes and arrows routinely.
fn ellipsize(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let kept: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{kept}…")
}

/// `doc()` actions that mutate the catalog or its backing files — the set
/// [`LibrarianAdapter::call`] must run `guard_worktree_write` against before
/// dispatch. Read actions (`find`, `get`, `graph`, `state_at`, `event_list`,
/// `gather`, `list_stale`) resolve the same tree regardless of activation and
/// are exempt.
fn is_mutating_doc_action(action: &str) -> bool {
    matches!(
        action,
        "create"
            | "update"
            | "move"
            | "delete"
            | "graft"
            | "link"
            | "append_entry"
            | "update_entry"
            | "rekey_prefix"
            | "event_create"
            | "augment"
    )
}
/// Whether THIS `doc()` call can write, which is what the worktree guard must be keyed on —
/// not the action name alone. [`is_mutating_doc_action`] is the superset of names;
/// this narrows it by the one argument that decides whether a call applies.
///
/// `delete` and `graft` are dry runs unless `force=true` (`tools/delete.rs`, `tools/graft.rs`:
/// `if !a.force.unwrap_or(false)` returns a preview built from catalog reads alone). A preview
/// writes nothing, so refusing it only hides the answer to "what would this do?" from the
/// caller who asked it before choosing a workspace.
///
/// Anything other than an absent, null or boolean-`false` `force` counts as applying: a
/// string `"true"`, a number, an object. The guard may refuse a call the tool would then have
/// rejected as malformed, and that is the safe direction — the guard must never be skipped for
/// a call that can write bytes. (`artifact::preflight` runs ahead of the guard and answers the
/// malformed ones with their own validation error, so in practice only a well-formed call that
/// can write reaches the guard.)
///
/// **`rekey_prefix` is deliberately NOT narrowed**, although it is also a dry run by default.
/// Its preview calls `worktree::resolve_write_target` first, which forks a main-checkout
/// artifact into a shadow row, a `worktree_fork` event and a lineage link when the session is
/// a worktree — catalog writes — before `RekeyMode::Preview` runs.
/// docs/issues/archive/2026-10-06-the-worktree-write-guard-keys-on-the-doc-action-name-and-refuses-previews-and-malformed-calls.md
fn doc_call_can_write(input: &Value) -> bool {
    let action = input.get("action").and_then(Value::as_str).unwrap_or("");
    if !is_mutating_doc_action(action) {
        return false;
    }
    if matches!(action, "delete" | "graft") {
        return !matches!(
            input.get("force"),
            None | Some(Value::Null) | Some(Value::Bool(false))
        );
    }
    true
}

/// Bridge a librarian-side `RecoverableError` into the host `RecoverableError`
/// so `route_tool_error`'s exact-type `downcast_ref` matches it (→ `isError:
/// false`, sibling parallel calls not aborted). The two types are distinct
/// (`crate::librarian::tools::RecoverableError` has `{message, hint}`;
/// `crate::tools::RecoverableError` has `{message, guidance, extra}`), and the
/// librarian tools construct the former. Without this bridge every librarian
/// recoverable condition falls through to the fatal branch in `route_tool_error`
/// and hard-fails, aborting sibling parallel calls — exactly what the type
/// exists to prevent. See
/// docs/issues/archive/2026-07-10-librarian-recoverable-error-downcast-never-matches.md.
///
/// `codescout call` (`src/cli/call.rs`) applies it too, so a script sees the body the MCP
/// caller sees.
pub(crate) fn bridge_recoverable_error(e: anyhow::Error) -> anyhow::Error {
    match e.downcast::<crate::librarian::tools::LibrarianRecoverableError>() {
        Ok(lib) => match lib.hint {
            Some(h) => crate::tools::RecoverableError::with_hint(lib.message, h).into(),
            None => crate::tools::RecoverableError::new(lib.message).into(),
        },
        Err(orig) => orig,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::project::{DEFAULT_TOOL_TIMEOUT_SECS, DEFAULT_WRITE_LOCK_TIMEOUT_SECS};
    use crate::tools::Tool as _;
    use serde_json::json;

    /// A heading-scoped `get` must be pointed at the section it returned, not at the
    /// heading map it did not ask for.
    ///
    /// Born red: before the override the hint came from `default_json_path_hint`, which
    /// selects the largest array within a bounded depth — `preview.headings` (20 objects
    /// on `issue-clusters.md`) beats a `body` string, which is not an array and so can
    /// never win an array-selecting rule.
    ///
    /// **Row 2 is the discriminator and must not be deleted as redundant.** A *full* read
    /// also carries `body`, and there the largest-array rule is still better — an
    /// augmented tracker's params collection is worth more than a body the caller already
    /// has whole. Without that row, a fix keyed on `body` alone (rather than on
    /// `body_meta`) passes, and every full read gets a worse hint. Row 3 pins the same
    /// boundary from the other side: `body_meta` present with no `body` is not a scoped
    /// body read.
    ///
    /// Mutations this kills: dropping the `body_meta` check → row 2 fails; dropping the
    /// `body` check → row 3 fails; returning `Some` unconditionally → rows 2 and 4 fail.
    /// docs/issues/archive/2026-09-01-heading-scoped-get-overflow-hint-points-at-metadata.md
    #[test]
    fn a_scoped_read_is_hinted_at_its_body_and_a_full_read_is_not() {
        for (label, payload, expect) in [
            (
                "heading-scoped get — the reported case",
                json!({
                    "id": "1b5a080fe2efcb6b",
                    "body": "## Index\n\n| id | class |\n",
                    "body_meta": { "heading": "## Index", "bytes": 25531, "line_count": 277 },
                    "preview": { "headings": [{"text": "a"}, {"text": "b"}, {"text": "c"}] },
                    "tags": ["one", "two", "three", "four", "five"],
                }),
                Some("$.body"),
            ),
            (
                "FULL get — body present, no body_meta: keep the array heuristic",
                json!({
                    "id": "x",
                    "body": "# Whole file\n",
                    "augmentation": { "params": { "tasks": [{"id": "T-1"}, {"id": "T-2"}] } },
                }),
                None,
            ),
            (
                "body_meta with no body — not a body read",
                json!({ "id": "x", "body_meta": { "heading": "## A" } }),
                None,
            ),
            (
                "find — neither field",
                json!({ "count": 2, "items": [{"id": "a"}, {"id": "b"}] }),
                None,
            ),
        ] {
            assert_eq!(scoped_body_hint(&payload).as_deref(), expect, "{label}");
        }
    }

    /// `librarian(action="status")` must classify as a **read**.
    ///
    /// Not a style preference, and not merely "it happens not to write".
    /// `is_write` gates the cross-process write lock, and a running `reindex`
    /// holds that lock for the length of its embed loop — tens of minutes on
    /// this repo's corpus. Left to the `_ => true` default, `status` would block
    /// for that entire time and then report, truthfully, that nothing is
    /// running: a brand-new instrument reproducing the exact non-discrimination
    /// it was built to remove.
    /// `docs/issues/archive/2026-09-03-a-long-reindex-cannot-be-distinguished-from-a-wedged-one.md`
    ///
    /// **The `reindex` and `link_scan` rows are discriminators and must not be
    /// deleted as redundant.** Without them, an arm rewritten to return `false`
    /// for everything passes — which would silently disarm the write guard the
    /// 2026-09-02 `is_write` bug installed. One row of each polarity is the
    /// minimum that distinguishes "status was added" from "the guard was
    /// removed".
    #[test]
    fn librarian_status_is_a_read_or_it_cannot_observe_a_running_reindex() {
        let ctx = Arc::new(
            crate::librarian::tools::TestToolContextBuilder::new(
                crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
            )
            .build(),
        );
        let inner = lib_all_tools()
            .into_iter()
            .find(|t| t.name() == "librarian")
            .expect("the `librarian` tool must be registered");
        let adapter = LibrarianAdapter { inner, ctx };

        for (action, expect_write, why) in [
            (
                "status",
                false,
                "must answer while a reindex holds the lock",
            ),
            ("reindex", true, "writes the catalog"),
            ("link_scan", false, "read-default, opts in via write=true"),
            ("merge_worktree", true, "moves rows between artifacts"),
        ] {
            assert_eq!(
                adapter.is_write(&json!({ "action": action })),
                expect_write,
                "librarian(action={action:?}) — {why}"
            );
        }
    }
    /// An action `doc` does not advertise, or none, is refused by the handler before any arm runs,
    /// so it cannot write and must not be classed as a write. If it is, a read-only activation
    /// answers `doc(action="read")` with "File writes are disabled" instead of naming the action.
    ///
    /// The other half is the one that guards: EVERY advertised action keeps the answer it had, a
    /// read for the seven reads and a write for the rest. The oracle for "advertised" is the schema
    /// enum, as in `every_mutating_doc_action_has_a_preflight_arm`, so a mutating action added to
    /// the enum is a write on the day it is added, whatever this test lists.
    /// docs/issues/archive/2026-11-08-unknown-doc-action-is-refused-as-a-read-only-write.md
    #[test]
    fn an_unadvertised_or_missing_doc_action_is_not_a_write_and_every_advertised_one_keeps_its_answer(
    ) {
        use crate::librarian::tools::Tool as _;
        let ctx = Arc::new(
            crate::librarian::tools::TestToolContextBuilder::new(
                crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
            )
            .build(),
        );
        let inner = lib_all_tools()
            .into_iter()
            .find(|t| t.name() == "doc")
            .expect("the `doc` tool must be registered");
        let adapter = LibrarianAdapter { inner, ctx };

        for input in [
            json!({ "action": "read" }),
            json!({ "action": "frobnicate" }),
            json!({ "action": "" }),
            json!({ "action": null }),
            json!({}),
        ] {
            assert!(
                !adapter.is_write(&input),
                "{input}: the handler refuses it before any arm runs, so it cannot write"
            );
        }

        let schema = crate::librarian::tools::artifact::Artifact.input_schema();
        let advertised: Vec<&str> = schema["properties"]["action"]["enum"]
            .as_array()
            .expect("the action enum is this test's oracle")
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert!(
            advertised.len() >= 18,
            "anti-vacuity floor: the advertised set should not shrink; got {advertised:?}"
        );
        let mut writes = 0usize;
        for action in advertised {
            let is_read = matches!(
                action,
                "find" | "get" | "graph" | "state_at" | "event_list" | "gather" | "list_stale"
            );
            let is_write = adapter.is_write(&json!({ "action": action }));
            assert_eq!(
                is_write, !is_read,
                "doc(action={action:?}) must keep its answer: an advertised action that is not a \
                 read is a write"
            );
            writes += usize::from(is_write);
        }
        assert!(writes >= 11, "anti-vacuity floor: the writes are {writes}");
    }
    /// The `librarian` twin of the `doc` test above. An action `librarian` does not advertise, or
    /// none, cannot write (the handler refuses it before any arm runs) and must not be classed as
    /// a write, or a read-only activation answers `librarian(action="frobnicate")` with "File
    /// writes are disabled" instead of naming the action.
    ///
    /// The half that guards is the table: EVERY advertised action is in it with the answer it had
    /// before this fix, and the table must cover the schema enum exactly. A new action is therefore
    /// a failing test until someone classifies it, and the `_ => true` default still guards it
    /// meanwhile, because the new action is advertised.
    /// docs/issues/archive/2026-11-09-unknown-librarian-action-is-refused-as-a-read-only-write.md
    #[test]
    fn an_unadvertised_or_missing_librarian_action_is_not_a_write_and_every_advertised_one_keeps_its_answer(
    ) {
        use crate::librarian::tools::Tool as _;
        let ctx = Arc::new(
            crate::librarian::tools::TestToolContextBuilder::new(
                crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
            )
            .build(),
        );
        let inner = lib_all_tools()
            .into_iter()
            .find(|t| t.name() == "librarian")
            .expect("the `librarian` tool must be registered");
        let adapter = LibrarianAdapter { inner, ctx };

        for input in [
            json!({ "action": "frobnicate" }),
            json!({ "action": "" }),
            json!({ "action": null }),
            json!({}),
        ] {
            assert!(
                !adapter.is_write(&input),
                "{input}: the handler refuses it before any arm runs, so it cannot write"
            );
        }

        // Each advertised action, called bare, with the answer it had before the fix.
        let table: [(&str, bool); 11] = [
            ("context", false),
            ("reindex", true),
            ("status", false),
            ("tracker_design", false),
            ("workspace_state_at", false),
            ("audit_doc_refs", true),
            ("legibility_scan", true),
            ("link_scan", false),
            ("doctor", false),
            ("merge_worktree", true),
            ("audit_log", false),
        ];
        let schema = crate::librarian::tools::librarian::Librarian.input_schema();
        let mut advertised = crate::librarian::tools::schema_actions(&schema);
        advertised.sort();
        let mut covered: Vec<String> = table.iter().map(|(a, _)| (*a).to_string()).collect();
        covered.sort();
        assert_eq!(
            advertised, covered,
            "an advertised librarian action is missing from this table, or the table lists one \
             that is not advertised: classify it here, as the write it is or the read it is"
        );
        for (action, expect_write) in table {
            assert_eq!(
                adapter.is_write(&json!({ "action": action })),
                expect_write,
                "librarian(action={action:?}) must keep its answer"
            );
        }
    }

    /// The pre-call gate's coverage, decided on the EFFECT of the call. The
    /// discriminators are the rows that must hold: a dry-run `merge_worktree` and every
    /// UNFORCED dry-run-by-default `doc` action are NOT held (a stall with no
    /// protection), while `move`, a real `merge_worktree` and a FORCED
    /// delete/graft/rekey_prefix/update are. A gate rewritten to return `true` for all
    /// of `doc` passes the second set and fails the first.
    #[test]
    fn the_gate_holds_exactly_the_applied_destructive_shapes() {
        let ctx = Arc::new(
            crate::librarian::tools::TestToolContextBuilder::new(
                crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
            )
            .build(),
        );
        let adapter_named = |name: &str| {
            let inner = lib_all_tools()
                .into_iter()
                .find(|t| t.name() == name)
                .unwrap_or_else(|| panic!("the `{name}` tool must be registered"));
            LibrarianAdapter {
                inner,
                ctx: ctx.clone(),
            }
        };
        let doc = adapter_named("doc");
        let lib = adapter_named("librarian");

        for (action, held) in [
            ("move", true),
            ("delete", false),
            ("graft", false),
            ("rekey_prefix", false),
            ("update", false),
            ("get", false),
            ("find", false),
        ] {
            assert_eq!(
                doc.is_destructive(&json!({ "action": action })),
                held,
                "doc(action={action:?}) unforced"
            );
        }
        // The same actions are decided on their EFFECT: `force: true` applies.
        for (action, held) in [
            ("delete", true),
            ("graft", true),
            ("rekey_prefix", true),
            ("update", true),
            // `force` means nothing to a read, so it never holds one.
            ("get", false),
            ("find", false),
        ] {
            assert_eq!(
                doc.is_destructive(&json!({ "action": action, "force": true })),
                held,
                "doc(action={action:?}, force=true)"
            );
            assert!(
                !doc.is_destructive(&json!({ "action": action, "force": false })),
                "doc(action={action:?}, force=false) is a dry run or guarded"
            );
        }
        assert!(lib.is_destructive(&json!({ "action": "merge_worktree", "root": "/w" })));
        assert!(
            !lib.is_destructive(
                &json!({ "action": "merge_worktree", "root": "/w", "dry_run": true })
            ),
            "a dry run is harmless on a first call"
        );
        assert!(
            !lib.is_destructive(&json!({ "action": "doctor" })),
            "an unrelated librarian action is never held"
        );
    }

    /// The end-to-end shape, at the trait method rather than the extracted decision, so
    /// the wiring is covered too: a scoped payload must not fall through to the array
    /// heuristic. Pinned against `default_json_path_hint` directly rather than against a
    /// hardcoded string, so this stays true if that heuristic's own answer changes.
    #[test]
    fn the_scoped_hint_overrides_what_the_default_heuristic_would_have_said() {
        let payload = json!({
            "body": "## Index\n",
            "body_meta": { "heading": "## Index" },
            "preview": { "headings": [{"text": "a"}, {"text": "b"}] },
        });
        let default = crate::tools::default_json_path_hint(&payload);
        assert_eq!(
            default, "$.preview.headings[*]",
            "precondition: the default must pick the heading map here, or this test is \
             not about the reported defect"
        );
        assert_eq!(
            scoped_body_hint(&payload).unwrap_or(default),
            "$.body",
            "the override must win for a scoped read"
        );
    }
    /// D2 of the hint-family sweep. One row per way the rule can be wrong, each built so only
    /// ITS condition decides the answer: the rows that must say `None` use a string that WOULD
    /// win on size, so a `None` proves the records / index check fired and not that the text
    /// was merely too short.
    #[test]
    fn a_text_field_that_outweighs_an_index_array_is_the_hinted_payload() {
        let ids: Vec<String> = (0..21).map(|i| format!("{i:016x}")).collect();
        let long = "packed artifact text\n".repeat(2_000);
        for (label, payload, expect) in [
            (
                "librarian(context) — the reported case: ids index, markdown payload",
                json!({ "markdown": long, "included_ids": ids, "scope": { "applied": "project" } }),
                Some("$.markdown"),
            ),
            (
                "no array at all, one large string",
                json!({ "markdown": long, "scope": { "applied": "project" } }),
                Some("$.markdown"),
            ),
            (
                "a full get with an index array (tags) and no records: the body is the payload",
                json!({ "id": "x", "body": long, "tags": ["a", "b", "c"] }),
                Some("$.body"),
            ),
            (
                "an array of RECORDS anywhere within depth: keep the default even though the \
                 string is far larger",
                json!({
                    "body": long,
                    "augmentation": { "params": { "tasks": [{ "id": "T-1" }, { "id": "T-2" }] } },
                }),
                None,
            ),
            (
                "find — records only",
                json!({ "count": 2, "items": [{ "id": "a" }, { "id": "b" }] }),
                None,
            ),
            (
                "a string SMALLER than the index it sits beside: the ids are the bulk",
                json!({ "note": "short", "ids": (0..300).map(|i| format!("{i:016x}")).collect::<Vec<_>>() }),
                None,
            ),
            (
                "the unit is BYTES, not items: 1,000 B of text beside 300 short ids. The ids \
                     are 300 items but ~2.1 KB, so by bytes they outweigh the text; compared by \
                     item count, 1,000 would beat 300 and hand the text the win",
                json!({
                    "note": "n".repeat(1_000),
                    "ids": (0..300).map(|i| format!("i{i:03}")).collect::<Vec<_>>(),
                }),
                None,
            ),
            (
                "no string field at all",
                json!({ "count": 3, "ids": ["a", "b", "c"] }),
                None,
            ),
            (
                "a key that cannot be written as `$.key` is not guessed at",
                json!({ "a.b": long, "ids": ["a"] }),
                None,
            ),
        ] {
            assert_eq!(dominant_text_hint(&payload).as_deref(), expect, "{label}");
        }
    }
    /// The comparison's edge, derived and not cited: the index is `["a","b","c"]` and its byte
    /// size is measured from the payload. A text that exactly TIES the index does not outweigh
    /// it (the ids stay the answer); one byte over does. The two rows either side keep a
    /// comparison written the wrong way round from passing on the tie alone.
    #[test]
    fn the_text_must_strictly_outweigh_the_index_at_a_tie() {
        let ids = json!(["a", "b", "c"]);
        let n = ids.to_string().len();
        for (label, text_len, expect) in [
            ("one byte under the index", n - 1, None),
            ("an exact tie: the index is not outweighed", n, None),
            (
                "one byte over: the text outweighs the index",
                n + 1,
                Some("$.note"),
            ),
        ] {
            let payload = json!({ "note": "n".repeat(text_len), "ids": ids });
            assert_eq!(dominant_text_hint(&payload).as_deref(), expect, "{label}");
        }
    }
    /// The reviewer's worse-hint case, decided and pinned instead of left accidental. A 12,000 B
    /// report beside 200 path strings (~8.4 KB serialized) hints the REPORT; make the paths the
    /// larger half and it hints the paths. Both sides, so neither a rule that always prefers the
    /// text nor one that never does can pass. The sizes are asserted, so a change to the fixture
    /// cannot silently move a row across the line it is there to test.
    #[test]
    fn bulk_decides_between_a_report_and_a_list_of_paths() {
        let paths = |len: usize| -> Value {
            json!((0..200)
                .map(|i| format!("{}{i:03}", "p".repeat(len)))
                .collect::<Vec<_>>())
        };
        let small_paths = paths(36); // ~200 * 43 B ≈ 8.6 KB
        let big_paths = paths(80); // ~200 * 87 B ≈ 17.4 KB
        let report = "r".repeat(12_000);
        assert!(
            small_paths.to_string().len() < report.len(),
            "fixture: paths must be the smaller half"
        );
        assert!(
            big_paths.to_string().len() > report.len(),
            "fixture: paths must be the larger half"
        );

        assert_eq!(
            dominant_text_hint(&json!({ "report": report, "paths": small_paths })).as_deref(),
            Some("$.report"),
            "the report holds the bulk, so it is hinted"
        );
        assert_eq!(
            dominant_text_hint(&json!({ "report": report, "paths": big_paths })),
            None,
            "the path list holds the bulk, so the default (`$.paths[*]`) stays"
        );
    }

    /// `scan_arrays` calls an array "records" when any element is an object OR an array. The
    /// table has object elements only, so the array half of that test was unguarded: a grid
    /// (`[[1, 2]]`) read as an index of scalars would hand the prose the win over a result set.
    /// The scalar rows prove the converse: an array of numbers is an index, not records.
    #[test]
    fn an_array_of_arrays_is_records_and_an_array_of_scalars_is_an_index() {
        let long = "packed artifact text\n".repeat(2_000);
        for (label, payload, expect) in [
            (
                "a grid: elements are arrays, so it is a result set",
                json!({ "body": long, "grid": [[1, 2], [3, 4]] }),
                None,
            ),
            (
                "a mixed array with one array element is still records",
                json!({ "body": long, "mixed": [1, [2]] }),
                None,
            ),
            (
                "an array of numbers is an index",
                json!({ "body": long, "nums": [1, 2, 3] }),
                Some("$.body"),
            ),
            (
                "an array of strings is an index",
                json!({ "body": long, "names": ["a", "b"] }),
                Some("$.body"),
            ),
        ] {
            assert_eq!(dominant_text_hint(&payload).as_deref(), expect, "{label}");
        }
    }
    /// `payload` with `objects` levels of nesting around a records array, beside a large `body`.
    fn nested_records(objects: usize) -> Value {
        let mut inner = json!({ "rows": [{ "id": 1 }, { "id": 2 }] });
        for level in 0..objects {
            inner = json!({ format!("o{level}"): inner });
        }
        let mut payload = json!({ "body": "packed artifact text\n".repeat(2_000) });
        payload["wrap"] = inner;
        payload
    }

    /// The text rule defers to the default whenever records exist "within the default's own
    /// depth", so the two must see the same arrays at EVERY depth, not at the one the doc
    /// comment names. `wrap` is one object, so `n` extra levels put the records `n + 1` objects
    /// deep. For each depth the default either finds the array (its hint ends in `[*]`) or falls
    /// to the placeholder; the text rule must say `None` exactly when the default found it.
    /// Shrinking or growing `scan_arrays`' bound alone breaks the agreement at the edge, which
    /// is what a hand-kept "keep the two equal" comment could not enforce.
    #[test]
    fn the_text_rule_and_the_default_agree_at_every_depth() {
        let mut saw_visible = false;
        let mut saw_hidden = false;
        for objects in 0..=8 {
            let payload = nested_records(objects);
            let default_sees = crate::tools::default_json_path_hint(&payload).ends_with("[*]");
            let rule_defers = dominant_text_hint(&payload).is_none();
            assert_eq!(
                rule_defers,
                default_sees,
                "at {objects} extra levels the default {} the records but the text rule {}",
                if default_sees { "sees" } else { "does not see" },
                if rule_defers {
                    "defers"
                } else {
                    "does not defer"
                },
            );
            saw_visible |= default_sees;
            saw_hidden |= !default_sees;
        }
        assert!(
            saw_visible && saw_hidden,
            "the sweep must cross the default's depth bound, or it checks no edge"
        );
    }

    /// The edge by name, so a failure reads as a depth and not as a loop index. Four nested
    /// objects around the array is what the default reaches (`$.a.b.c.d.rows[*]`); five is
    /// past it.
    #[test]
    fn records_at_the_defaults_depth_bound_keep_the_default() {
        let long = "packed artifact text\n".repeat(2_000);
        let at_bound =
            json!({ "body": long, "a": { "b": { "c": { "d": { "rows": [{ "id": 1 }] } } } } });
        assert_eq!(
            crate::tools::default_json_path_hint(&at_bound),
            "$.a.b.c.d.rows[*]",
            "precondition: the default reaches four nested objects"
        );
        assert_eq!(
            dominant_text_hint(&at_bound),
            None,
            "records at the bound keep the default"
        );

        let past_bound = json!({ "body": long, "a": { "b": { "c": { "d": { "e": { "rows": [{ "id": 1 }] } } } } } });
        assert_eq!(
            crate::tools::default_json_path_hint(&past_bound),
            "$.field",
            "precondition: the default does not reach five nested objects"
        );
        assert_eq!(
            dominant_text_hint(&past_bound).as_deref(),
            Some("$.body"),
            "records the default cannot see do not hold the rule back"
        );
    }

    /// A scoped read keeps `$.body` even when a larger string sits beside it. Asserted at the
    /// TRAIT METHOD: `scoped_body_hint` alone cannot tell which of the two rules
    /// `json_path_hint` consults first, and swapping them must fail here. The precondition
    /// proves the text rule WOULD have said something else, so the order is what is decided.
    #[test]
    fn the_scoped_body_hint_still_outranks_the_text_rule() {
        let payload = json!({
            "body": "## Index\n",
            "body_meta": { "heading": "## Index" },
            "markdown": "m".repeat(40_000),
        });
        assert_eq!(
            dominant_text_hint(&payload).as_deref(),
            Some("$.markdown"),
            "precondition: the text rule alone would name the larger string"
        );
        let adapter = adapter_for_test();
        assert_eq!(
            crate::tools::Tool::json_path_hint(&adapter, &payload),
            "$.body",
            "a scoped read's body must outrank the text rule"
        );
    }

    /// REACH and REMEDY for D2, through the REAL `librarian(action="context")`: the real tool over
    /// a real catalog of 40 artifacts on disk, wrapped in the real adapter, driven through
    /// `call_content`, with the hint then FOLLOWED by a real `read_file`. A test over a fixed
    /// payload would stay green if the real tool grew a record field that re-broke D2; this one
    /// reads whatever the tool actually returns. Before the fix the hint was
    /// `$.included_ids[*]` (ids), and following it returned ids, not the packed text.
    #[tokio::test]
    async fn an_overflowing_librarian_context_hints_the_markdown_and_it_returns_it() {
        use crate::librarian::catalog::artifact::{upsert, TestArtifactRowBuilder};
        use crate::tools::hint_probe::{envelope_of, follow_hint};
        let tmp = tempfile::TempDir::new().unwrap();
        // The catalog rows and the active project must spell the root one way, as they do when
        // both come from the same walk. The project is held canonical (`\\?\C:\…` on Windows),
        // so the rows are written under the canonical root too.
        let canonical_root = std::fs::canonicalize(tmp.path()).unwrap();
        let root = canonical_root.as_path();
        let core = core_ctx_for_guard(root).await;

        let cat = crate::librarian::catalog::Catalog::open_in_memory().unwrap();
        for i in 0..40 {
            let path = root.join(format!("auth_{i:02}.md"));
            std::fs::write(
                &path,
                format!(
                    "# Auth {i:02}\n{}",
                    format!("an artifact body line of artifact {i:02}\n").repeat(60)
                ),
            )
            .unwrap();
            upsert(
                &cat,
                &TestArtifactRowBuilder::new(&format!("r/auth_{i:02}.md"))
                    .with_abs_path(&path)
                    .with_title(format!("Auth {i:02}"))
                    .build(),
            )
            .unwrap();
        }
        let lib_ctx = Arc::new(
            crate::librarian::tools::TestToolContextBuilder::new(cat)
                .with_root(crate::librarian::workspace::Root {
                    name: "r".into(),
                    path: root.to_path_buf(),
                })
                .build(),
        );
        let adapter = LibrarianAdapter {
            inner: lib_all_tools()
                .into_iter()
                .find(|t| t.name() == "librarian")
                .expect("the `librarian` tool must be registered"),
            ctx: lib_ctx,
        };

        let content = crate::tools::Tool::call_content(
            &adapter,
            json!({ "action": "context", "topic": "auth", "max_tokens": 12000 }),
            &core,
        )
        .await
        .unwrap();
        let envelope = envelope_of(&content);
        assert!(
            envelope["output_id"]
                .as_str()
                .unwrap_or("")
                .starts_with("@tool_"),
            "the real context result must overflow, or this checks nothing: {envelope}"
        );

        // The shape D2 is about: an id index beside a markdown string. If the real tool stops
        // returning that, the precondition fails by name instead of the test passing on a
        // payload that no longer has the defect's shape.
        let handle = envelope["output_id"].as_str().unwrap();
        let ids = crate::tools::Tool::call(
            &crate::tools::read_file::ReadFile,
            json!({ "path": handle, "json_path": "$.included_ids" }),
            &core,
        )
        .await
        .unwrap_or_else(|e| panic!("the real result has no `included_ids`: {e}"));
        assert_eq!(ids["value_type"], "array", "precondition: {ids}");

        let (jp, followed) = follow_hint(&envelope, &core).await;
        assert_eq!(
            jp, "$.markdown",
            "the hint must name the packed text, not the id list"
        );
        let value =
            followed.unwrap_or_else(|e| panic!("following the hinted route {jp:?} failed: {e}"));
        assert_eq!(
            value["value_type"], "string",
            "{jp:?} must project the text: {value}"
        );
        // The text is over the inline budget, so it comes back as the first page of the value on
        // the SAME `@tool_*` handle: its first artifact is in that page, and the packing of the
        // others is reached by following `next`, which repeats the `json_path`.
        assert!(
            value.get("file_id").is_none(),
            "a read of a buffer mints no handle: {value}"
        );
        let page = value["content"].as_str().unwrap_or("");
        assert!(
            page.contains("an artifact body line of artifact 00"),
            "the first page must hold the first artifact: {value}"
        );
        let next = value["next"]
            .as_str()
            .unwrap_or_else(|| panic!("an oversized extraction must page: {value}"));
        let route = regex::Regex::new(&format!(
            r#"^read_file\("{}", json_path="\$\.markdown", start_line=(\d+), end_line=(\d+)\)$"#,
            regex::escape(handle)
        ))
        .unwrap();
        let c = route
            .captures(next)
            .unwrap_or_else(|| panic!("next must page the value on {handle}: {next}"));
        let rest = crate::tools::Tool::call(
            &crate::tools::read_file::ReadFile,
            json!({
                "path": handle,
                "json_path": "$.markdown",
                "start_line": c[1].parse::<u64>().unwrap(),
                "end_line": c[2].parse::<u64>().unwrap(),
            }),
            &core,
        )
        .await
        .unwrap_or_else(|e| panic!("following {next} failed: {e}"));
        let rest = rest["content"].as_str().unwrap_or("");
        assert!(
            rest.contains("an artifact body line of artifact")
                && !rest.contains("an artifact body line of artifact 00"),
            "the route {next} must return the packing of the other artifacts: {rest:.300}"
        );
    }

    #[test]
    fn compact_summary_surfaces_artifact_get_body_truncation() {
        // Mirrors the real bug: get(full=true) capped body + sibling overflow,
        // whole response buffered. The summary must announce the truncation.
        let result = json!({
            "id": "x",
            "body": "…capped body…",
            "overflow": { "shown_lines": 500, "total_lines": 1841, "hint": "…" },
        });
        let summary = librarian_compact_summary("doc", &result)
            .expect("an overflow object must yield a truncation summary");
        assert!(summary.contains("500"), "names shown lines: {summary}");
        assert!(summary.contains("1841"), "names total lines: {summary}");
        assert!(
            summary.to_uppercase().contains("TRUNCAT"),
            "must flag truncation loudly: {summary}"
        );
    }

    #[test]
    fn compact_summary_none_without_overflow() {
        // Body fit within the cap → no overflow field → generic fallback preserved.
        let result = json!({ "id": "x", "body": "short body" });
        assert!(librarian_compact_summary("doc", &result).is_none());
    }

    #[test]
    fn compact_summary_none_for_non_artifact_tools() {
        // Defensive: a different librarian tool emitting an overflow-shaped field
        // must not be hijacked into an artifact-body message.
        let result = json!({ "overflow": { "shown_lines": 1, "total_lines": 2 } });
        assert!(librarian_compact_summary("librarian", &result).is_none());
    }

    /// BL-19 fix 2. `find` answering "which artifacts matched?" with `items[50]` is the
    /// measured worst case: the envelope names the array's length and nothing in it, so
    /// the call cost a turn and returned no answer. The titles ARE the answer, and the
    /// ids are what makes the next call possible without a second lookup.
    #[test]
    fn compact_summary_lists_what_find_matched() {
        let result = json!({
            "count": 2,
            "items": [
                { "id": "0694a4a9946e10fe", "kind": "bug", "status": "mitigated",
                  "title": "BUG: append_entry writes catalog-only state, so a tracker's committed snapshot silently drifts",
                  "abs_path": "docs/issues/2026-08-16-append-entry.md", "updated_at": 1786902554589u64 },
                { "id": "e04115d9477d280b", "kind": "bug", "status": "open",
                  "title": "BUG: run_command passes the command to sh -c verbatim",
                  "abs_path": "docs/issues/2026-08-16-run-command.md", "updated_at": 1786897911709u64 },
            ],
            "scope": { "applied": "repo" },
            "hints": {},
        });

        let summary = librarian_compact_summary("doc", &result)
            .expect("a result carrying matched items must summarise them");

        assert!(
            summary.contains("0694a4a9946e10fe") && summary.contains("e04115d9477d280b"),
            "ids make the follow-up call possible without a second lookup: {summary}"
        );
        assert!(
            summary.contains("append_entry writes catalog-only state"),
            "the titles are the answer the caller asked for: {summary}"
        );
        assert!(
            summary.contains("mitigated") && summary.contains("open"),
            "status is what a triage query is usually filtering on: {summary}"
        );
    }

    /// E4c-2: a derived `find` item has no `id` where a key can address the document. The summary
    /// names such an item by its `key`; an item with an `id` is named exactly as it was; an item
    /// with neither (or an empty `id` and no key) shows `?`.
    // mutation: `matched_items_summary` reads only the item's `id`.
    #[test]
    fn matched_items_summary_names_an_item_by_id_else_key() {
        let result = json!({
            "count": 4,
            "items": [
                { "id": "0694a4a9946e10fe", "key": "append-entry", "kind": "bug",
                  "status": "open", "title": "With an id", "rel_path": "docs/issues/a.md" },
                { "kind": "bug", "status": "open", "title": "With a key only",
                  "key": "2026-11-20-run-command", "rel_path": "docs/issues/b.md" },
                { "key": null, "kind": "bug", "status": "open", "title": "With neither" },
                { "id": "", "key": "", "title": "Empty names" },
            ],
        });

        assert_eq!(
            matched_items_summary(&result).as_deref(),
            Some(
                "4 matched:\n    0694a4a9946e10fe [open] With an id\
                 \n    2026-11-20-run-command [open] With a key only\
                 \n    ? [open] With neither\
                 \n    ? [-] Empty names"
            )
        );
    }

    /// The `get` half. `title` and `status` already survive via the generic shape
    /// describer (they are short scalars), but the section headings do not — and
    /// headings are what tell the caller which narrower `heading=` call to make
    /// instead of pulling the whole body out of the buffer.
    #[test]
    fn compact_summary_lists_section_headings_for_get() {
        let result = json!({
            "id": "60b5323f5e11be66",
            "kind": "bug",
            "status": "open",
            "title": "BUG: repairing a frontmatter id re-serializes the whole block",
            "preview": {
                "shape": "default",
                "headings": [
                    { "level": 1, "text": "BUG: repairing a frontmatter id", "line": 1 },
                    { "level": 2, "text": "Summary", "line": 3 },
                    { "level": 2, "text": "Root cause", "line": 68 },
                    { "level": 3, "text": "The round-trip is the mechanism", "line": 99 },
                ],
                "line_count": 172,
            },
            "body": "…",
        });

        let summary = librarian_compact_summary("doc", &result)
            .expect("a result carrying section headings must summarise them");

        assert!(
            summary.contains("Summary") && summary.contains("Root cause"),
            "headings name the narrower `heading=` call to make: {summary}"
        );
        assert!(
            summary.contains("##"),
            "carry the level markers so the heading can be passed back verbatim: {summary}"
        );
    }

    /// `section_headings_summary` requires `preview.headings` to be an ARRAY. Once a
    /// body-selected read stubs that key to a string, the summary can no longer lead with
    /// the heading map — so the fix in `get.rs` delivers this for free and no second gate
    /// is needed here.
    /// Controller Ruling 2,
    /// docs/issues/archive/2026-09-01-a-scoped-read-is-billed-the-full-heading-map.md
    ///
    /// `body` is padded past `dominant_text_preview`'s 200-byte `MIN_LEN` so
    /// `librarian_compact_summary` has a non-heading signal to report — without it every
    /// contributor (finding-truncation, elided-rows, body-cap, overflow-hint, matched-items,
    /// section-headings, dominant-text) returns `None` for this fixture, `lines` stays empty,
    /// and the function returns `None` regardless of the headings-array-vs-string fix,
    /// panicking `.expect("a summary")` below for a reason unrelated to what this test names.
    /// Verified by first running this test with the short body from the plan, which panicked
    /// at `.expect("a summary")` with no headings-related message at all.
    #[test]
    fn a_body_selected_read_summary_cannot_lead_with_the_heading_map() {
        // Any non-array `headings` value satisfies this fixture's assertion — the literal
        // stub string below is illustrative, not load-bearing; `section_headings_summary`
        // only requires `.as_array()` to fail, and a bare stubbed-marker string does that.
        let result = json!({
            "body": "## Index\n\nthe section the caller asked for, padded past the two-hundred-byte \
                      dominant-text-preview threshold so the compact summary has a non-heading \
                      signal to report instead of returning None for an unrelated reason.",
            "body_meta": { "heading": "## Index", "line_count": 2, "bytes": 40 },
            "preview": {
                "shape": "default",
                "headings": "omitted (body selector present) — call doc(get, id=…) with no body selector for the map",
                "total_headings": 12
            }
        });

        let summary = librarian_compact_summary("doc", &result).expect("a summary");

        assert!(
            !summary.contains("sections:"),
            "a body-selected read must not lead with the heading map, got: {summary}"
        );
    }

    /// The positive twin: an UNSCOPED result still carries an array, and the summary must
    /// still lead with the map. Without this, deleting `section_headings_summary`'s call
    /// site passes the test above while destroying the map for everyone.
    #[test]
    fn an_unscoped_read_summary_still_leads_with_the_heading_map() {
        let result = json!({
            "body": "# T\n\n## Alpha\n\n## Index\n",
            "preview": { "headings": [
                { "level": 2, "text": "Alpha", "line": 3 },
                { "level": 2, "text": "Index", "line": 5 }
            ]}
        });

        let summary = librarian_compact_summary("doc", &result).expect("a summary");

        assert!(
            summary.contains("sections:"),
            "an unscoped read must keep the heading map, got: {summary}"
        );
    }

    /// The sequencing constraint the bug file recorded: keep the truncation warning as
    /// an ADDITIONAL line, never a precondition. It guards a silent-truncation defect
    /// that once cost duplicate sections, and `truncate_compact` cuts from the tail —
    /// so it has to come first or a long summary can bury it.
    #[test]
    fn compact_summary_keeps_the_truncation_warning_first_and_adds_the_answer() {
        let result = json!({
            "id": "x",
            "title": "Some Tracker",
            "overflow": { "shown_lines": 500, "total_lines": 1841, "hint": "…" },
            "preview": {
                "headings": [
                    { "level": 2, "text": "Findings index", "line": 49 },
                    { "level": 2, "text": "History", "line": 378 },
                ],
            },
            "body": "…capped…",
        });

        let summary = librarian_compact_summary("doc", &result)
            .expect("overflow plus headings must yield both");

        let truncation = summary
            .to_uppercase()
            .find("TRUNCAT")
            .expect("the truncation warning must survive: {summary}");
        let headings = summary
            .find("Findings index")
            .expect("the headings must be added, not replace the warning");
        assert!(
            truncation < headings,
            "truncate_compact cuts from the tail, so the correctness signal goes first: {summary}"
        );
    }

    /// BL-19 fix 3, first half — and a correctness bug found by measuring rather than
    /// reasoning. `librarian(context)` carries its OWN incompleteness signal in
    /// `$.overflow.hint`, and the summary dropped it because the whole function was
    /// gated on `inner_name == "doc"`.
    ///
    /// Measured live 2026-08-16: a `context` call returned 10 of 50 candidates with
    /// discovery capped, and the envelope said only `"15357 bytes … 4 keys"`. A partial
    /// answer that does not announce itself reads as a complete one.
    #[test]
    fn compact_summary_promotes_an_overflow_hint_from_any_librarian_tool() {
        let result = json!({
            "markdown": "…bundle…",
            "included_ids": ["a", "b"],
            "overflow": {
                "candidates": 50, "included": 10, "omitted": 40, "candidates_capped": true,
                "hint": "40 candidate(s) omitted (token budget) — raise `max_tokens` or narrow `topic`.",
            },
            "scope": {},
        });

        let summary = librarian_compact_summary("librarian", &result)
            .expect("an incompleteness signal must survive buffering, whatever the tool");
        assert!(
            summary.contains("40 candidate(s) omitted"),
            "the hint is the signal; burying it makes a partial answer look whole: {summary}"
        );

        // The artifact body-cap message is louder and more specific; it must not be
        // duplicated by this generic path.
        let body_capped = json!({
            "overflow": { "shown_lines": 500, "total_lines": 1841, "hint": "…" },
        });
        let summary =
            librarian_compact_summary("doc", &body_capped).expect("body cap still summarises");
        assert_eq!(
            summary.matches("500").count(),
            1,
            "the body-cap case must be announced once, not twice: {summary}"
        );
    }

    /// `link_scan` caps every finding array at 50 and records the real totals in
    /// `counts`, with an accurate per-array `counts.truncated` map beside them. All of
    /// that is correct and none of it reaches the caller: on overflow the payload is
    /// buffered and the envelope shows the generic shape line, which renders every array
    /// as `dangling[50]` — indistinguishable from fifty findings.
    ///
    /// So a reader who searches a bucket for a token and does not find it has searched
    /// **7.8%** of the population with nothing on the surface saying so. Measured
    /// 2026-08-30 on this repo: `dangling` 50 of 637, `ambiguous` 50 of 551.
    ///
    /// Asserting on the SUMMARY STRING is the whole point of this test. The information
    /// already exists in the payload, so an assertion aimed at `result["counts"]` — or at
    /// `link_scan`'s own `hint` key, which is *inside* the buffered payload — passes while
    /// the caller still sees nothing. That is the defect, not a weaker form of it.
    #[test]
    fn compact_summary_names_the_real_total_for_a_truncated_finding_array() {
        let rows = |n: usize| -> Vec<Value> {
            (0..n)
                .map(|i| json!({ "token": format!("R-{i}") }))
                .collect()
        };
        // `ambiguous` is PRESENT and complete, so the truncated flag is the only thing
        // that can exclude it. An absent array would be skipped by the missing-array
        // guard instead, and the exclusion assertion below could never fire — it would
        // pass under the very mutation it exists to catch.
        let result = json!({
            "scope": "project",
            "dangling": rows(50),
            "ambiguous": rows(12),
            "counts": {
                "dangling": 637,
                "ambiguous": 12,
                "truncated": { "dangling": true, "ambiguous": false },
            },
        });

        let summary = librarian_compact_summary("librarian", &result)
            .expect("a truncated finding array is an incompleteness signal and must surface");

        assert!(
            summary.contains("50 of 637"),
            "the shown count is worthless without the total it is a fraction of: {summary}"
        );
        assert!(
            summary.contains("dangling"),
            "the truncated bucket must be named, since only some arrays are cut: {summary}"
        );
        let warning = summary
            .lines()
            .find(|l| l.contains("TRUNCATED"))
            .unwrap_or_else(|| panic!("no truncation line at all: {summary}"));
        assert!(
            !warning.contains("ambiguous"),
            "`ambiguous` is present and NOT flagged truncated, so naming it would teach \
             the reader that this line means 'every array' — and the next genuinely cut \
             bucket would read as already covered: {warning}"
        );
    }

    /// The sibling direction, and the one that keeps the message meaningful: a scan whose
    /// arrays all fit must say nothing here. Without this, a summary that unconditionally
    /// printed the counts would satisfy the test above while carrying no information —
    /// the reader could not tell a complete result from a cut one, which is the same
    /// conflation one level up.
    #[test]
    fn compact_summary_is_silent_when_no_finding_array_was_cut() {
        let result = json!({
            "scope": "project",
            "dangling": [ { "token": "R-1" } ],
            "counts": {
                "dangling": 1,
                "truncated": { "dangling": false, "ambiguous": false },
            },
        });

        assert!(
            librarian_compact_summary("librarian", &result).is_none(),
            "an untruncated scan must leave the slot to the generic describer"
        );
    }

    /// A paged response must say WHERE its window sits, not only how big it is.
    ///
    /// At `offset` 600 of 637 the unpaged rendering reads `dangling[10 of 637]` — true
    /// as arithmetic and false as a report: it implies 627 are unseen when 600 of them
    /// are precisely what the caller has already paged through. The error grows with how
    /// far the reader paged, which is to say with how much work they did to be sure. That
    /// is the worst possible direction for a line whose entire job is to stop a premature
    /// "nothing here" reading.
    ///
    /// The offset-0 rendering is deliberately unchanged and is pinned by
    /// `compact_summary_names_the_real_total_for_a_truncated_finding_array` — so this
    /// test would not catch a regression that dropped the window lookup *and* the old
    /// form together, and that one would.
    ///
    /// Mutation that must kill this: drop the `findings_window` lookup, so `offset`
    /// reads 0 and the unpaged form renders unconditionally.
    #[test]
    fn compact_summary_names_the_offset_when_the_caller_paged() {
        let rows = |n: usize| -> Vec<Value> {
            (0..n)
                .map(|i| json!({ "token": format!("R-{i}") }))
                .collect()
        };
        let result = json!({
            "scope": "project",
            "dangling": rows(10),
            "counts": {
                "dangling": 637,
                "findings_window": { "offset": 600, "limit": 10 },
                "truncated": { "dangling": true },
            },
        });

        let summary = librarian_compact_summary("librarian", &result)
            .expect("a cut array is an incompleteness signal whether or not it was paged");

        assert!(
            summary.contains("dangling[10 from 600 of 637]"),
            "a paged window must state its offset, or 10-of-637 reads as 627 unseen when \
             600 of those were already returned to this caller: {summary}"
        );
    }

    /// `doctor` elides rows too, by a different mechanism and under a different key:
    /// `summary.shown` against `summary.total`, with no `counts.truncated` map. Two
    /// `retain` passes can cut rows — scoped rows belonging to another project, and the
    /// `abs_path_outside_managed_roots` window (default 10) — and both are deliberate.
    ///
    /// It is **latent rather than live** on this corpus: a real run measured
    /// `total: 136, shown: 136`, because only 5 outside-root rows existed and the window
    /// is 10. That is precisely why it needs the guard now. When the window does bite the
    /// envelope will read `violations[N]` exactly as it does today, so there is no moment
    /// at which anyone is prompted to look — the bug file records `417 of 1314` on another
    /// machine.
    #[test]
    fn compact_summary_names_the_real_total_when_rows_were_elided() {
        let result = json!({
            "violations": (0..136).map(|i| json!({ "check": format!("c{i}") })).collect::<Vec<_>>(),
            "summary": { "total": 1314, "shown": 136, "by_check": { "missing_file": 18 } },
            "catalog_health": {},
        });

        let summary = librarian_compact_summary("librarian", &result)
            .expect("an elided row set is an incompleteness signal and must surface");

        assert!(
            summary.contains("136 of 1314"),
            "the shown count is worthless without the total it is a fraction of: {summary}"
        );
        // Scoped to the TRUNCATED line, not the whole summary: the generic shape
        // description appended below it already prints `arrays: violations[136]`, so a
        // whole-summary `contains` passes whatever this line says. That is the same
        // vacuous shape the sibling test's exclusion assertion hit, caught the same way
        // — by a mutation that makes the name lookup miss.
        let warning = summary
            .lines()
            .find(|l| l.contains("TRUNCATED"))
            .unwrap_or_else(|| panic!("no truncation line at all: {summary}"));
        assert!(
            warning.contains("violations["),
            "the SET that shrank must be named — a report carrying several arrays leaves \
             the reader unable to tell which one they are seeing a fraction of: {warning}"
        );
    }

    /// The sibling direction. `shown == total` is the overwhelmingly common case — the
    /// live run that motivated this test was one — so a summary that announced itself
    /// whenever `summary` merely *carried* the two keys would cry wolf on every clean
    /// report, and the one that mattered would read as routine.
    #[test]
    fn compact_summary_is_silent_when_every_row_was_shown() {
        let result = json!({
            "violations": [ { "check": "missing_file" } ],
            "summary": { "total": 136, "shown": 136, "by_check": { "missing_file": 18 } },
            "catalog_health": {},
        });

        assert!(
            librarian_compact_summary("librarian", &result).is_none(),
            "a complete report must leave the slot to the generic describer"
        );
    }

    /// E4d-R14 in the buffered envelope (Task 3a review m4): a doctor report that lists checks in
    /// `summary.not_run` says so in the compact view, each check named and the checkout's reason
    /// given once; an empty list (every derived check ran) and an absent one (the old path) add
    /// nothing.
    // mutation: drop the `not_run_summary` line from `librarian_compact_summary`; list only the
    // first check.
    #[test]
    fn compact_summary_names_the_checks_a_doctor_report_did_not_run() {
        let reason = "the derived index cannot be opened";
        let result = json!({
            "violations": [ { "check": "missing_file" } ],
            "summary": {
                "total": 1, "shown": 1, "by_check": { "missing_file": 1 },
                "not_run": [
                    { "check": "duplicate_key", "reason": reason, "scope": "fg-repo" },
                    { "check": "invalid_key", "reason": reason, "scope": "fg-repo" },
                ],
            },
            "catalog_health": {},
        });

        let summary = librarian_compact_summary("librarian", &result)
            .expect("checks that did not run are an incompleteness signal and must surface");
        let line = summary
            .lines()
            .find(|l| l.contains("NOT RUN"))
            .unwrap_or_else(|| panic!("no not-run line: {summary}"));
        assert!(
            line.contains("duplicate_key, invalid_key"),
            "every check that did not run is named: {line}"
        );
        assert_eq!(
            line.matches(reason).count(),
            1,
            "one checkout's reason is given once: {line}"
        );
        assert!(line.contains("fg-repo: "), "the checkout is named: {line}");

        for not_run in [json!([]), Value::Null] {
            let mut quiet = result.clone();
            quiet["summary"]["not_run"] = not_run.clone();
            if not_run.is_null() {
                quiet["summary"].as_object_mut().unwrap().remove("not_run");
            }
            assert!(
                librarian_compact_summary("librarian", &quiet).is_none(),
                "not_run {not_run}: nothing to add"
            );
        }
    }

    /// E4d-R16 in the buffered envelope: a doctor report that served a member checkout from the
    /// old catalog (not opted in, pending or failed) names each such member and its source, and
    /// counts the members served from their index; a report whose every member was served from
    /// its index, and the old path (no `served`), add nothing. A check two members did not run is
    /// named once in the `NOT RUN` line.
    // mutation: drop the `served_summary` line; list the members served from their index too;
    // repeat a check once per member in `NOT RUN`.
    #[test]
    fn compact_summary_names_the_members_a_doctor_report_did_not_serve_from_their_index() {
        let result = json!({
            "violations": [ { "check": "missing_file" } ],
            "summary": {
                "total": 1, "shown": 1, "by_check": { "missing_file": 1 },
                "not_run": [
                    { "check": "duplicate_key", "reason": "r1", "scope": "broken" },
                    { "check": "invalid_key", "reason": "r1", "scope": "broken" },
                    { "check": "duplicate_key", "reason": "r2", "scope": "slow" },
                    { "check": "invalid_key", "reason": "r2", "scope": "slow" },
                ],
                "served": [
                    { "member": "alpha", "source": "derived" },
                    { "member": "plugins", "source": "old_catalog" },
                    { "member": "broken", "source": "failed" },
                    { "member": "slow", "source": "pending" },
                ],
            },
        });
        let summary = librarian_compact_summary("librarian", &result).expect("a summary");
        let served = summary
            .lines()
            .map(str::trim_start)
            .find(|l| l.starts_with("SERVED:"))
            .unwrap_or_else(|| panic!("no SERVED line: {summary}"));
        assert_eq!(
            served,
            "SERVED: 1 of 4 checkouts from their derived index; plugins (old_catalog), broken \
             (failed), slow (pending) from the old catalog — see $.summary.served."
        );
        let not_run = summary
            .lines()
            .map(str::trim_start)
            .find(|l| l.starts_with("NOT RUN:"))
            .unwrap_or_else(|| panic!("no NOT RUN line: {summary}"));
        assert!(
            not_run.starts_with("NOT RUN: duplicate_key, invalid_key (broken: r1; slow: r2)"),
            "{not_run}"
        );

        let mut all_derived = result.clone();
        all_derived["summary"]["served"] = json!([{ "member": "alpha", "source": "derived" }]);
        all_derived["summary"]["not_run"] = json!([]);
        assert!(librarian_compact_summary("librarian", &all_derived).is_none());
        let mut old = all_derived.clone();
        old["summary"].as_object_mut().unwrap().remove("served");
        assert!(librarian_compact_summary("librarian", &old).is_none());
    }

    /// BL-19 fix 3, second half. Shape alone is not an answer: `librarian(context)`
    /// described itself as `"4 keys: markdown, included_ids, overflow, scope"` while
    /// `markdown` *was* the entire answer. Name the field and show its head.
    ///
    /// The negative assertions are the load-bearing ones — a preview that inlines the
    /// payload has undone the buffering that produced the envelope.
    #[test]
    fn compact_summary_previews_the_dominant_text_field_without_inlining_it() {
        let body = format!(
            "# Frontmatter and the catalog\n\nThe first paragraph is what a caller needs \
             to decide whether to pull the rest.\n\n{}\n\nTAIL_MARKER_NOT_IN_PREVIEW",
            "filler ".repeat(3000)
        );
        let result = json!({ "markdown": body, "included_ids": ["a"], "scope": {} });

        let summary = librarian_compact_summary("librarian", &result)
            .expect("a dominant text field must be previewed");

        assert!(
            summary.contains("markdown"),
            "name the field so a json_path can be aimed at it: {summary}"
        );
        assert!(
            summary.contains("The first paragraph is what a caller needs"),
            "show the head — that is the part that answers the question: {summary}"
        );
        assert!(
            !summary.contains("TAIL_MARKER_NOT_IN_PREVIEW"),
            "the preview must not reach the tail: {summary}"
        );
        assert!(
            summary.len() < 1_200,
            "a preview that inlines the payload defeats buffering; got {} bytes",
            summary.len()
        );

        // A short string is already printed verbatim by the generic describer, so a
        // preview would only repeat it.
        let short = json!({ "markdown": "tiny", "n": 1 });
        assert!(
            librarian_compact_summary("librarian", &short).is_none(),
            "nothing worth previewing means the generic describer keeps the slot"
        );
    }

    /// The guide the librarian delivers depends on what the call touched.
    ///
    /// `tracker-conventions` was authored, pointed at from prose, and wired to nothing
    /// (BL-25). It is the guide a bug-file or tracker operation actually needs, and this
    /// is the discriminator that routes to it — result-based, because `call_content`
    /// moves `input` into `call()` before the hint is computed while the result is still
    /// in scope and already carries `abs_path`.
    ///
    /// See `docs/issues/archive/2026-08-16-cap-evicted-guidance-lands-in-guides-nothing-triggers.md`.
    #[test]
    fn tracker_paths_route_to_the_tracker_guide_and_nothing_else_does() {
        // Top-level shapes — what get/create return.
        assert!(names_tracker_path(&json!({
            "abs_path": "docs/trackers/open-issue-work-queue.md"
        })));
        // `move` (the archive flow) names its file only as `old_abs_path`/`new_abs_path`.
        // `update` still returns `{id, updated}` and names nothing, so it stays on
        // `librarian`. A bug file's path no longer routes here, and neither does its move:
        // its procedure is the repo's bug template.
        assert!(!names_tracker_path(&json!({
            "old_abs_path": "/r/docs/issues/2026-10-16-some-bug.md",
            "new_abs_path": "/r/docs/issues/archive/2026-10-16-some-bug.md"
        })));
        assert!(names_tracker_path(&json!({
            "old_abs_path": "/r/docs/trackers/x.md",
            "new_abs_path": "/r/docs/trackers/archive/x.md"
        })));
        assert!(!names_tracker_path(&json!({
            "old_abs_path": "/r/docs/plans/x.md",
            "new_abs_path": "/r/docs/plans/archive/x.md"
        })));
        assert!(!names_tracker_path(
            &json!({ "id": "0123", "updated": true })
        ));
        assert!(!names_tracker_path(&json!({
            "rel_path": "docs/issues/2026-08-16-some-bug.md"
        })));

        // `find` returns paths per item, not at the top level — the shape a
        // top-level-only check would silently miss.
        assert!(names_tracker_path(&json!({
            "items": [
                {"abs_path": "src/main.rs"},
                {"abs_path": "docs/trackers/x.md"},
            ]
        })));

        // Everything else keeps the default `librarian` guide.
        assert!(!names_tracker_path(&json!({ "abs_path": "src/main.rs" })));
        assert!(!names_tracker_path(
            &json!({ "items": [{"abs_path": "README.md"}] })
        ));
        assert!(!names_tracker_path(&json!({})));
        // A near-miss that must not match: the directory names have to be path
        // segments, and a bare mention in some other field is not one.
        assert!(!names_tracker_path(&json!({
            "title": "how docs/trackers/ works"
        })));

        // `doctor` returns neither shape above: rows sit under `violations`, and the
        // field is `path`. The entry-validity checks report tracker entries, so this is
        // the caller that most needs `tracker-conventions` and the one that used to be
        // guaranteed not to get it.
        assert!(names_tracker_path(&json!({
            "violations": [
                {"check": "abs_path_must_be_absolute", "path": "src/main.rs"},
                {"check": "entry_cited_from_outside_but_undeclared",
                 "path": "docs/trackers/archive/statement-validity-session-log.md"},
            ]
        })));
        assert!(!names_tracker_path(&json!({
            "violations": [{"check": "snapshot_drift", "path": "src/main.rs"}]
        })));

        // The `path` key is honoured ONLY inside `violations`. Promoting it into
        // `any_path_field` would be the obvious simplification and would widen the
        // top-level check across every librarian response to serve one action; this
        // pins the narrow scoping so that change fails loudly instead of silently
        // re-routing unrelated calls.
        assert!(!names_tracker_path(&json!({
            "path": "docs/trackers/x.md"
        })));
    }

    #[test]
    fn a_box_path_routes_to_the_tracker_guide() {
        // A box lives under `docs/boxes/<box>/<collection>/`: its entries, collection readmes and
        // box readmes are trackers, so a `doc` result that names one gets `tracker-conventions`.
        for path in [
            "/r/docs/boxes/quality/bugs/2026-11-24-a-bug.md",
            "docs/boxes/quality/bugs/readme.md",
            "docs/boxes/quality/readme.md",
        ] {
            assert!(names_tracker_path(&json!({ "abs_path": path })), "{path}");
            assert!(
                names_tracker_path(&json!({ "items": [{ "rel_path": path }] })),
                "{path}"
            );
        }
        // A folder that only ends in `boxes` is not the box root.
        assert!(!names_tracker_path(&json!({
            "abs_path": "/r/docs/toolboxes/x.md"
        })));
    }

    /// `doc(action="list_stale")` reuses the `items[].abs_path` shape `find` returns, so the
    /// path scan matched it by coincidence and sent a call about AUGMENTATION REFRESH to
    /// `tracker-conventions`, which declares nothing for it and shipped only its preamble.
    /// What the caller needs (the gather / update `commit_refresh` cycle) is
    /// `librarian` § Augmentation Lifecycle, which declares `doc.list_stale`. The result is
    /// told apart by `threshold_hours`, a key no other librarian result carries.
    /// docs/issues/2026-10-17-doc-list-stale-on-an-augmented-tracker-routes-to-tracker-conventions-and-gets-only-the-preamble.md
    #[test]
    fn a_list_stale_result_is_not_a_tracker_operation_even_though_its_items_name_trackers() {
        let list_stale = json!({
            "count": 1,
            "threshold_hours": 24,
            "items": [{"id": "0123456789abcdef", "abs_path": "/r/docs/trackers/t.md"}],
            "has_more": false,
            "next_step": "Call doc(action=\"gather\", id=...) on each item",
        });
        assert!(!names_tracker_path(&list_stale));
        // The same `items` without `threshold_hours` is a `find` and still routes.
        let find = json!({
            "count": 1,
            "items": [{"id": "0123456789abcdef", "abs_path": "/r/docs/trackers/t.md"}],
        });
        assert!(names_tracker_path(&find));
    }

    #[test]
    fn bridge_maps_librarian_recoverable_to_host_type() {
        // route_tool_error downcasts to crate::tools::RecoverableError; the
        // librarian type must be bridged to it, or every librarian recoverable
        // error hard-fails (isError: true) and aborts sibling parallel calls.
        let e = crate::librarian::tools::LibrarianRecoverableError::with_hint(
            "artifact not found",
            "check the id",
        );
        let bridged = bridge_recoverable_error(e);
        let host = bridged
            .downcast_ref::<crate::tools::RecoverableError>()
            .expect("must downcast to the host RecoverableError route_tool_error looks for");
        assert_eq!(host.message, "artifact not found");
        assert!(host.guidance.is_some(), "hint must map to guidance");
    }

    #[test]
    fn bridge_passes_through_non_recoverable_errors() {
        let e = anyhow::anyhow!("fatal: database exploded");
        let bridged = bridge_recoverable_error(e);
        assert!(
            bridged
                .downcast_ref::<crate::tools::RecoverableError>()
                .is_none(),
            "genuine failures must stay fatal (isError: true)"
        );
        assert!(bridged.to_string().contains("database exploded"));
    }

    #[test]
    fn derive_ctx_populates_main_root_for_linked_worktree() {
        // derive_ctx is the LIVE per-tool-call path (see its doc comment) —
        // current_project::resolve() only runs once at boot. A regression
        // here silently makes the whole worktree-overlay feature dead code
        // on every real MCP call, since later tasks branch on main_root.
        let tmp = tempfile::TempDir::new().unwrap();
        let main = tmp.path().join("main");
        std::fs::create_dir_all(main.join(".git/worktrees/feat")).unwrap();
        let wt = tmp.path().join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}/.git/worktrees/feat\n", main.display()),
        )
        .unwrap();

        let ctx = Arc::new(
            crate::librarian::tools::TestToolContextBuilder::new(
                crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
            )
            .build(),
        );
        let adapter = LibrarianAdapter {
            inner: lib_all_tools()
                .into_iter()
                .next()
                .expect("at least one librarian tool registered"),
            ctx,
        };

        let derived = adapter.derive_ctx(
            Some(&wt),
            None,
            DEFAULT_TOOL_TIMEOUT_SECS,
            DEFAULT_WRITE_LOCK_TIMEOUT_SECS,
        );
        let cp = derived
            .current_project
            .as_deref()
            .expect("resolvable active path must yield a current_project");
        assert_eq!(
            cp.main_root.as_deref(),
            Some(std::fs::canonicalize(&main).unwrap().as_path()),
            "derive_ctx must populate main_root for a linked worktree, mirroring resolve()"
        );
    }

    #[test]
    fn derive_ctx_main_root_none_for_plain_repo() {
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();

        let ctx = Arc::new(
            crate::librarian::tools::TestToolContextBuilder::new(
                crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
            )
            .build(),
        );
        let adapter = LibrarianAdapter {
            inner: lib_all_tools()
                .into_iter()
                .next()
                .expect("at least one librarian tool registered"),
            ctx,
        };

        let derived = adapter.derive_ctx(
            Some(tmp.path()),
            None,
            DEFAULT_TOOL_TIMEOUT_SECS,
            DEFAULT_WRITE_LOCK_TIMEOUT_SECS,
        );
        let cp = derived
            .current_project
            .as_deref()
            .expect("resolvable active path must yield a current_project");
        assert!(
            cp.main_root.is_none(),
            "plain repo must not get a main_root"
        );
    }

    /// `derive_ctx` rebuilds the context for every MCP call, so the boot context's `derived` must
    /// reach it: dropped there, every call would read the old catalog while every test of the
    /// constructor stayed green. Both values are checked, so a constant in `derive_ctx` fails one.
    #[test]
    fn derive_ctx_carries_the_boot_contexts_derived_source() {
        use crate::librarian::tools::DerivedSource;

        let tmp = tempfile::TempDir::new().unwrap();
        for (builder, expected) in [
            (
                crate::librarian::tools::TestToolContextBuilder::new(
                    crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
                )
                .with_derived_reads(),
                DerivedSource::Checkout,
            ),
            (
                crate::librarian::tools::TestToolContextBuilder::new(
                    crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
                ),
                DerivedSource::Absent,
            ),
        ] {
            let adapter = LibrarianAdapter {
                inner: lib_all_tools()
                    .into_iter()
                    .next()
                    .expect("at least one librarian tool registered"),
                ctx: Arc::new(builder.build()),
            };
            assert_eq!(adapter.ctx.derived, expected);
            assert_eq!(
                adapter
                    .derive_ctx(
                        Some(tmp.path()),
                        None,
                        DEFAULT_TOOL_TIMEOUT_SECS,
                        DEFAULT_WRITE_LOCK_TIMEOUT_SECS
                    )
                    .derived,
                expected,
                "the per-call context carries the boot context's source"
            );
            assert_eq!(
                adapter
                    .derive_ctx(
                        None,
                        None,
                        DEFAULT_TOOL_TIMEOUT_SECS,
                        DEFAULT_WRITE_LOCK_TIMEOUT_SECS
                    )
                    .derived,
                expected
            );
        }
    }

    /// The rollback switch of the derived write arm is resolved once into the boot context and must
    /// reach every per-call context `derive_ctx` builds: a constant there would leave the switch
    /// set in the environment without effect, as `derived` once was. Both values are checked.
    #[test]
    fn derive_ctx_carries_the_boot_contexts_derived_writes_switch() {
        let tmp = tempfile::TempDir::new().unwrap();
        for (off, expected) in [(true, true), (false, false)] {
            let builder = crate::librarian::tools::TestToolContextBuilder::new(
                crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
            );
            let builder = if off {
                builder.with_derived_writes_off()
            } else {
                builder
            };
            let adapter = LibrarianAdapter {
                inner: lib_all_tools()
                    .into_iter()
                    .next()
                    .expect("at least one librarian tool registered"),
                ctx: Arc::new(builder.build()),
            };
            assert_eq!(adapter.ctx.derived_writes_off, expected);
            assert_eq!(
                adapter
                    .derive_ctx(
                        Some(tmp.path()),
                        None,
                        DEFAULT_TOOL_TIMEOUT_SECS,
                        DEFAULT_WRITE_LOCK_TIMEOUT_SECS
                    )
                    .derived_writes_off,
                expected,
                "the per-call context carries the boot context's switch"
            );
            assert_eq!(
                adapter
                    .derive_ctx(
                        None,
                        None,
                        DEFAULT_TOOL_TIMEOUT_SECS,
                        DEFAULT_WRITE_LOCK_TIMEOUT_SECS
                    )
                    .derived_writes_off,
                expected
            );
        }
    }

    #[test]
    fn derive_ctx_resolves_umbrella_via_main_root() {
        // Task 2's fix made derive_ctx resolve umbrella membership against
        // `main_root.as_deref().unwrap_or(&abs_path)` for a worktree session
        // rather than the worktree's own abs_path. The umbrella's only member
        // is the MAIN root — if derive_ctx regressed to resolving against
        // `&abs_path` (the worktree checkout), the worktree path is not a
        // member of any umbrella and this assertion fails.
        let tmp = tempfile::TempDir::new().unwrap();
        let main = tmp.path().join("main");
        std::fs::create_dir_all(main.join(".git/worktrees/feat")).unwrap();
        let wt = tmp.path().join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}/.git/worktrees/feat\n", main.display()),
        )
        .unwrap();

        let main_canon = std::fs::canonicalize(&main).unwrap();

        let ctx = Arc::new(
            crate::librarian::tools::TestToolContextBuilder::new(
                crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
            )
            .with_umbrellas(vec![crate::librarian::workspace::Umbrella {
                name: "wto-umbrella".into(),
                members: vec![main_canon],
            }])
            .build(),
        );
        let adapter = LibrarianAdapter {
            inner: lib_all_tools()
                .into_iter()
                .next()
                .expect("at least one librarian tool registered"),
            ctx,
        };

        let derived = adapter.derive_ctx(
            Some(&wt),
            None,
            DEFAULT_TOOL_TIMEOUT_SECS,
            DEFAULT_WRITE_LOCK_TIMEOUT_SECS,
        );
        let cp = derived
            .current_project
            .as_deref()
            .expect("resolvable active path must yield a current_project");
        assert_eq!(
            cp.umbrella.as_deref(),
            Some("wto-umbrella"),
            "derive_ctx must resolve umbrella membership against main_root for a worktree session"
        );
    }

    /// R7: the CLI's `current_project` takes umbrellas from the global registry only, while the
    /// server's `derive_ctx` also reads the project's own `.codescout/workspace.toml`
    /// (`load_project_umbrellas`). A project that declares an umbrella only locally therefore has
    /// one in a server call and none in a CLI call. Both are pinned so that changing either is a
    /// decision.
    ///
    /// This pins the NAME only. It is not a feature: the server cannot serve that umbrella either,
    /// because `umbrella_of` looks the name up in the global registry alone
    /// (docs/issues/2026-11-20-scope-umbrella-cannot-find-an-umbrella-the-project-declares-only-in-its-own-workspace-toml.md).
    #[tokio::test]
    async fn a_project_local_umbrella_is_the_servers_and_not_the_clis() {
        use crate::librarian::derived::testkit::opted_in;

        let (tmp, root) = opted_in(&[]);
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        std::fs::write(
            root.join(".codescout/workspace.toml"),
            format!(
                "[[umbrella]]\nname = \"local\"\nmembers = [\"{}\"]\n",
                root.display()
            ),
        )
        .unwrap();
        let workspace = tmp.path().join("workspace.toml");
        std::fs::write(&workspace, "").unwrap();

        let adapter = adapter_for_test();
        let server = adapter.derive_ctx(
            Some(&root),
            None,
            DEFAULT_TOOL_TIMEOUT_SECS,
            DEFAULT_WRITE_LOCK_TIMEOUT_SECS,
        );
        assert_eq!(
            server
                .current_project
                .as_deref()
                .unwrap()
                .umbrella
                .as_deref(),
            Some("local"),
            "precondition: the server reads the project's own umbrella"
        );

        let env = crate::librarian::LibrarianEnv {
            workspace: Some(workspace),
            db: Some(tmp.path().join("catalog.db")),
            cwd: Some(root.clone()),
            ..Default::default()
        };
        let cli = crate::cli::open_ctx_with(&env).await.unwrap();
        let project = cli.current_project.as_deref().unwrap();
        assert_eq!(project.git_root, root);
        assert_eq!(
            project.umbrella, None,
            "the CLI reads umbrellas from the global registry only"
        );
    }

    /// Builds the first registered librarian tool (`artifact::Artifact`, per
    /// `all_tools()`'s ordering) wrapped in a `LibrarianAdapter`, for tests that only
    /// need `Tool` methods and not real catalog behaviour. There is no
    /// `LibrarianAdapter::new_for_test` constructor — this mirrors the construction
    /// the `derive_ctx_*` tests above already use.
    fn adapter_for_test() -> LibrarianAdapter {
        let ctx = Arc::new(
            crate::librarian::tools::TestToolContextBuilder::new(
                crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
            )
            .build(),
        );
        LibrarianAdapter {
            inner: lib_all_tools()
                .into_iter()
                .next()
                .expect("at least one librarian tool registered"),
            ctx,
        }
    }
    /// `derive_ctx` is the only place the core and librarian `ToolContext` types meet,
    /// so it is the only place a per-call progress reporter can cross. If it stops
    /// carrying one, every librarian tool silently loses the ability to tell its caller
    /// it is alive — and `reindex`'s own progress test would NOT catch that, because it
    /// sets `ctx.progress` directly rather than going through the adapter.
    ///
    /// That gap is the `declared-not-wired` shape the field was added to close, so it
    /// gets a test at the seam rather than only at the consumer.
    /// `docs/issues/archive/2026-09-05-librarian-tools-cannot-emit-progress-so-a-long-reindex-times-the-caller-out.md`
    #[test]
    fn derive_ctx_carries_the_callers_progress_reporter_across_the_boundary() {
        struct NullSink;
        #[async_trait::async_trait]
        impl crate::tools::progress::ProgressSink for NullSink {
            async fn emit_progress(
                &self,
                _step: f64,
                _total: Option<f64>,
                _token: &rmcp::model::NumberOrString,
            ) {
            }
            async fn emit_text(&self, _text: &str) {}
        }

        let tmp = tempfile::TempDir::new().unwrap();
        let adapter = adapter_for_test();

        let reporter = crate::tools::progress::ProgressReporter::with_sink(
            Arc::new(NullSink),
            rmcp::model::NumberOrString::Number(7),
        );
        let derived = adapter.derive_ctx(
            Some(tmp.path()),
            Some(reporter),
            DEFAULT_TOOL_TIMEOUT_SECS,
            DEFAULT_WRITE_LOCK_TIMEOUT_SECS,
        );
        assert!(
            derived.progress.is_some(),
            "derive_ctx must carry the caller's progress reporter onto the librarian \
             context — without it every librarian tool is structurally unable to report"
        );

        // The other direction, and it is not symmetry for its own sake: a reporter
        // appearing when the client sent no progress token is an unsolicited
        // notification, which crashed Claude Code 2.x. `None` in must stay `None` out —
        // never synthesized from the request id.
        // docs/issues/archive/2026-06-14-progress-notifications-unsolicited-token.md
        let derived_none = adapter.derive_ctx(
            Some(tmp.path()),
            None,
            DEFAULT_TOOL_TIMEOUT_SECS,
            DEFAULT_WRITE_LOCK_TIMEOUT_SECS,
        );
        assert!(
            derived_none.progress.is_none(),
            "a caller that sent no progress token must yield no reporter"
        );
    }

    /// Mirrors `seed_linked_worktree` in `src/tools/core/tests.rs`: makes `root`
    /// look like a checkout with one linked worktree, the way
    /// `list_git_worktrees` reads it.
    fn seed_linked_worktree_for_guard(root: &std::path::Path, name: &str) {
        let wt_root = root.parent().unwrap().join(format!("wt-{name}"));
        std::fs::create_dir_all(&wt_root).unwrap();
        let entry = root.join(".git").join("worktrees").join(name);
        std::fs::create_dir_all(&entry).unwrap();
        std::fs::write(
            entry.join("gitdir"),
            format!("{}/.git\n", wt_root.display()),
        )
        .unwrap();
    }

    /// A core `crate::tools::ToolContext` rooted at `root`, not yet activated
    /// this session — mirrors `rooted_ctx` in `src/tools/core/tests.rs`. Needed
    /// here (not shared with that module) because `LibrarianAdapter::call`
    /// takes the CORE `ToolContext` (the one with `.agent`), not the
    /// librarian's own.
    async fn core_ctx_for_guard(root: &std::path::Path) -> crate::tools::ToolContext {
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        crate::tools::ToolContext {
            agent: crate::agent::Agent::new(Some(root.to_path_buf()))
                .await
                .unwrap(),
            lsp: crate::lsp::LspManager::new_arc(),
            output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
            progress: None,
            peer: None,
            section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(
                crate::tools::guide_ledger::GuideLedger::mid_session(),
            )),
            workspace_override: None,
        }
    }

    /// Closes docs/issues/archive/2026-09-03-the-worktree-write-guard-covers-file-writes-and-no-doc-action.md:
    /// a `doc` mutation must be refused exactly like `edit_file` would be, when
    /// worktrees exist and this session never chose one via `activate`.
    #[tokio::test]
    async fn doc_mutation_is_blocked_when_worktrees_exist_and_not_activated() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("main");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        seed_linked_worktree_for_guard(&root, "feat");
        let ctx = core_ctx_for_guard(&root).await;
        let adapter = adapter_for_test();

        let input = json!({
            "action": "create",
            "kind": "bug",
            "title": "x",
            "rel_path": "docs/issues/x.md",
            "body": "# x",
        });
        let result = adapter.call(input, &ctx).await;

        assert!(
            result.is_err(),
            "a doc mutation with worktrees present and no activate() must be refused"
        );
        assert!(
            result.unwrap_err().to_string().contains("Write blocked"),
            "must be the worktree-activation refusal specifically, not some other failure"
        );
    }

    /// The other half: once `activate` has been called this session, the same
    /// mutation must go through (mirrors
    /// `guard_worktree_write_allows_after_explicit_activate` in
    /// `src/tools/core/tests.rs`).
    #[tokio::test]
    async fn doc_mutation_allowed_after_explicit_activate() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("main");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        seed_linked_worktree_for_guard(&root, "feat");
        let ctx = core_ctx_for_guard(&root).await;
        ctx.agent.activate(root.clone(), None).await.unwrap();
        let adapter = adapter_for_test();

        let input = json!({
            "action": "create",
            "kind": "bug",
            "title": "x",
            "rel_path": "docs/issues/x.md",
            "body": "# x",
        });
        let result = adapter.call(input, &ctx).await;

        assert!(
            result.is_ok(),
            "the caller chose this session; the doc mutation must be allowed: {:?}",
            result.err()
        );
    }

    /// A read action (`find`) must never be gated by the worktree-activation
    /// guard — only the ten mutating actions the bug names.
    #[tokio::test]
    async fn doc_read_is_not_blocked_by_worktree_guard() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("main");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        seed_linked_worktree_for_guard(&root, "feat");
        let ctx = core_ctx_for_guard(&root).await;
        let adapter = adapter_for_test();

        let input = json!({"action": "find"});
        let result = adapter.call(input, &ctx).await;

        if let Err(e) = &result {
            assert!(
                !e.to_string().contains("Write blocked"),
                "a read action must never be refused by the worktree-write guard: {e}"
            );
        }
    }
    /// E4b2-R10: a librarian call carries the `tool_timeout_secs` of the project it resolves to,
    /// the value the server bounds the call with, so a fan-out waits half of the project's own.
    // mutation: return the default whatever the project says.
    #[tokio::test]
    async fn a_call_carries_the_projects_tool_timeout() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("p");
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        std::fs::write(
            root.join(".codescout/project.toml"),
            "[project]\nname = \"p\"\ntool_timeout_secs = 7\n",
        )
        .unwrap();
        let ctx = core_ctx_for_guard(&root).await;
        assert_eq!(call_tool_timeout_secs(&ctx).await, 7);
    }

    /// E6b-R27: the per-call context carries the `security.write_lock_timeout_secs` of the project
    /// the call resolves to, the value the server's project lock waits, so the checkout lock of a
    /// `doc` write waits the same; the default where the project sets none.
    // mutation: return the default whatever the project says, or drop the value in `derive_ctx`.
    #[tokio::test]
    async fn the_per_call_context_carries_the_projects_write_lock_timeout() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("p");
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        std::fs::write(
            root.join(".codescout/project.toml"),
            "[project]\nname = \"p\"\n\n[security]\nwrite_lock_timeout_secs = 3\n",
        )
        .unwrap();
        let ctx = core_ctx_for_guard(&root).await;
        let secs = call_write_lock_timeout_secs(&ctx).await;
        assert_eq!(secs, 3);
        let adapter = adapter_for_test();
        assert_eq!(
            adapter
                .derive_ctx(Some(&root), None, DEFAULT_TOOL_TIMEOUT_SECS, secs)
                .write_lock_timeout_secs,
            3,
            "derive_ctx carries the call's value"
        );

        let plain = tmp.path().join("q");
        std::fs::create_dir_all(plain.join(".codescout")).unwrap();
        std::fs::write(
            plain.join(".codescout/project.toml"),
            "[project]\nname = \"q\"\n",
        )
        .unwrap();
        let ctx = core_ctx_for_guard(&plain).await;
        assert_eq!(
            call_write_lock_timeout_secs(&ctx).await,
            crate::config::project::DEFAULT_WRITE_LOCK_TIMEOUT_SECS
        );
    }

    /// E4b2-R10 through `call`: the fan-out of an umbrella `find` waits half of the project's
    /// `tool_timeout_secs` (2 s here, so 1 s), not half of the default: a member whose open is held
    /// is pending in well under the 20 s it is held, where the default's 30 s would wait it out.
    // mutation: build the per-call context with the default timeout (or 60) instead of the project's.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_calls_fanout_budget_follows_the_projects_tool_timeout() {
        use crate::librarian::derived::reader::{open_fresh, Fresh};
        use crate::librarian::tools::find_derived::find_derived_tests as fdt;
        use crate::librarian::tools::find_derived::MEMBER_OPENER;
        use std::sync::atomic::{AtomicBool, Ordering};

        static RELEASED: AtomicBool = AtomicBool::new(false);
        struct Release;
        impl Drop for Release {
            fn drop(&mut self) {
                RELEASED.store(true, Ordering::SeqCst);
            }
        }
        /// `open_fresh`, held for the member at a directory named `slow` until released (at most
        /// 20 s, so a failing test still ends).
        fn open_slow(root: &std::path::Path) -> anyhow::Result<Fresh> {
            if root.file_name() == Some(std::ffi::OsStr::new("slow")) {
                let started = std::time::Instant::now();
                while !RELEASED.load(Ordering::SeqCst)
                    && started.elapsed() < std::time::Duration::from_secs(20)
                {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
            open_fresh(root)
        }

        let _release = Release;
        let tmp = tempfile::tempdir().unwrap();
        let base = fdt::base_of(&tmp);
        let alpha = fdt::member(&base, "alpha", "alpha", &[("docs/plan.md", fdt::PLAN)]);
        let slow = fdt::member(&base, "slow", "slow", &[("docs/s.md", fdt::PLAN)]);
        std::fs::write(
            alpha.join(".codescout/project.toml"),
            "[project]\nname = \"alpha\"\ntool_timeout_secs = 2\n",
        )
        .unwrap();
        open_fresh(&alpha).unwrap();
        let adapter = LibrarianAdapter {
            inner: lib_all_tools()
                .into_iter()
                .next()
                .expect("at least one librarian tool registered"),
            ctx: Arc::new(
                crate::librarian::tools::TestToolContextBuilder::new(
                    crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
                )
                .with_umbrellas(vec![crate::librarian::workspace::Umbrella {
                    name: "u".into(),
                    members: vec![alpha.clone(), slow.clone()],
                }])
                .with_derived_reads()
                .build(),
            ),
        };
        let ctx = core_ctx_for_guard(&alpha).await;
        assert_eq!(call_tool_timeout_secs(&ctx).await, 2, "precondition");

        let started = std::time::Instant::now();
        let v = MEMBER_OPENER
            .scope(
                open_slow,
                adapter.call(json!({"action": "find", "scope": "umbrella"}), &ctx),
            )
            .await
            .unwrap();
        let waited = started.elapsed();
        assert_eq!(v["partial"], true, "{v}");
        assert_eq!(v["hints"]["checkouts_pending"], json!(["slow"]), "{v}");
        assert!(
            waited < std::time::Duration::from_secs(10),
            "the call waited {waited:?}, not half of the project's 2 s"
        );
    }

    /// The text of a call's outcome, whichever way the adapter reports a refusal. The worktree
    /// guard and an inner tool's own refusal both surface as an error here, so a test that only
    /// checks `is_err()` cannot tell which one fired — which is the whole point of these tests.
    fn outcome_text(result: anyhow::Result<Value>) -> String {
        match result {
            Ok(v) => v.to_string(),
            Err(e) => e.to_string(),
        }
    }

    /// docs/issues/archive/2026-10-06-the-worktree-write-guard-keys-on-the-doc-action-name-and-refuses-previews-and-malformed-calls.md
    /// A dry-run `delete`/`graft` writes nothing, so the guard must let it reach the tool.
    /// The id does not exist, so the tool's own `unknown id` refusal is what proves it ran.
    #[tokio::test]
    async fn doc_dry_run_previews_reach_the_tool_in_an_unactivated_worktree_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("main");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        seed_linked_worktree_for_guard(&root, "feat");
        let ctx = core_ctx_for_guard(&root).await;
        let adapter = adapter_for_test();

        for (input, tool_text) in [
            (
                json!({"action": "delete", "id": "0000000000000000"}),
                "unknown id",
            ),
            (
                json!({"action": "delete", "id": "0000000000000000", "force": false}),
                "unknown id",
            ),
            (
                json!({"action": "delete", "id": "0000000000000000", "force": null}),
                "unknown id",
            ),
            (
                json!({"action": "graft", "from_id": "0000000000000000", "into_id": "1111111111111111"}),
                "unknown from_id",
            ),
            (
                json!({"action": "graft", "from_id": "0000000000000000", "into_id": "1111111111111111", "force": false}),
                "unknown from_id",
            ),
        ] {
            let text = outcome_text(adapter.call(input.clone(), &ctx).await);
            assert!(
                !text.contains("Write blocked"),
                "a dry-run preview writes nothing and must not be refused by the worktree guard: {input} -> {text}"
            );
            assert!(
                text.contains(tool_text),
                "the call must have reached the tool, which refuses an unknown id with `{tool_text}`: {input} -> {text}"
            );
        }
    }

    /// The other half, and the one that matters: a call that CAN write is still refused with the
    /// worktree-activation text. `rekey_prefix` is in this table although it is a dry run by
    /// default, because its preview forks a worktree shadow row first (`resolve_write_target`).
    /// Every input here is well-formed: a malformed call is answered by its own validation error
    /// before the guard (see `doc_malformed_calls_get_their_own_error_not_the_worktree_guard`).
    #[tokio::test]
    async fn doc_calls_that_can_write_are_still_refused_in_an_unactivated_worktree_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("main");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        seed_linked_worktree_for_guard(&root, "feat");
        let ctx = core_ctx_for_guard(&root).await;
        let adapter = adapter_for_test();

        for input in [
            json!({"action": "delete", "id": "0000000000000000", "force": true}),
            json!({"action": "graft", "from_id": "0000000000000000", "into_id": "1111111111111111", "force": true}),
            json!({"action": "rekey_prefix", "id": "0000000000000000", "from": "T", "to": "SRI"}),
            json!({"action": "rekey_prefix", "id": "0000000000000000", "from": "T", "to": "SRI", "force": true}),
            json!({"action": "move", "id": "0000000000000000", "new_rel_path": "docs/x.md"}),
            json!({"action": "update", "id": "0000000000000000", "patch": {"status": "done"}}),
        ] {
            let text = outcome_text(adapter.call(input.clone(), &ctx).await);
            assert!(
                text.contains("Write blocked"),
                "a call that can write must still hit the worktree guard: {input} -> {text}"
            );
        }
    }

    /// A `workspace=` pin answers the guard's question outright, so a pinned call reaches the
    /// tool whether it previews or applies. Unchanged by this fix; pinned here so the fix cannot
    /// quietly make a pinned write need `activate` again.
    #[tokio::test]
    async fn doc_calls_pinned_to_a_workspace_reach_the_tool_in_an_unactivated_worktree_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("main");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        seed_linked_worktree_for_guard(&root, "feat");
        let mut ctx = core_ctx_for_guard(&root).await;
        ctx.workspace_override = Some(root.clone());
        let adapter = adapter_for_test();

        for input in [
            json!({"action": "delete", "id": "0000000000000000"}),
            json!({"action": "delete", "id": "0000000000000000", "force": true}),
        ] {
            let text = outcome_text(adapter.call(input.clone(), &ctx).await);
            assert!(
                !text.contains("Write blocked"),
                "a pinned call must never be refused by the worktree guard: {input} -> {text}"
            );
            assert!(
                text.contains("unknown id"),
                "a pinned call must reach the tool: {input} -> {text}"
            );
        }
    }

    /// docs/issues/archive/2026-10-06-the-worktree-write-guard-keys-on-the-doc-action-name-and-refuses-previews-and-malformed-calls.md
    /// A call that fails its own argument validation cannot write, so it must get the tool's
    /// corrected-call error, not "Write blocked". One row per mutating action, plus the pure
    /// pre-parse refusals (`update` + `rel_path`, `update_entry` + `entry`) and two ill-typed
    /// `force` values — a string `"true"` is refused by the tool's own parse, so it never reaches
    /// a write either. Asserts on the TEXT: `is_err()` cannot tell the guard from the tool.
    #[tokio::test]
    async fn doc_malformed_calls_get_their_own_error_not_the_worktree_guard() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("main");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        seed_linked_worktree_for_guard(&root, "feat");
        let ctx = core_ctx_for_guard(&root).await;
        let adapter = adapter_for_test();

        for (input, tool_text) in [
            (json!({"action": "create"}), "requires 'rel_path'"),
            (json!({"action": "update"}), "requires 'id'"),
            (
                json!({"action": "update", "id": "0000000000000000", "patch": {"rel_path": "x.md"}}),
                "cannot change `rel_path`",
            ),
            (
                json!({"action": "move"}),
                "requires 'id' and 'new_rel_path'",
            ),
            (json!({"action": "delete"}), "requires 'id'"),
            (
                json!({"action": "delete", "id": "0000000000000000", "force": "true"}),
                r#"invalid type: string "true", expected a boolean"#,
            ),
            (
                json!({"action": "graft"}),
                "requires 'from_id' and 'into_id'",
            ),
            (
                json!({"action": "graft", "from_id": "0000000000000000", "into_id": "1111111111111111", "force": "true"}),
                r#"invalid type: string "true", expected a boolean"#,
            ),
            (json!({"action": "link"}), "requires 'src_id'"),
            (
                json!({"action": "append_entry"}),
                "requires 'id' and 'id_prefix'",
            ),
            (
                json!({"action": "update_entry"}),
                "keeps its entries in augmentation params",
            ),
            (
                json!({"action": "update_entry", "id": "0000000000000000", "entry_collection": "c", "entry_id": "T-1", "entry": {}}),
                "keeps its entries in augmentation params",
            ),
            (
                json!({"action": "rekey_prefix"}),
                "requires 'id', 'from' and 'to'",
            ),
            (json!({"action": "event_create"}), "requires 'id'"),
            (
                json!({"action": "event_create", "id": "0000000000000000"}),
                "requires an `event` object",
            ),
            (json!({"action": "augment"}), "requires 'id'"),
            (
                json!({"action": "augment", "id": "0000000000000000"}),
                "requires an `augment` object",
            ),
        ] {
            let text = outcome_text(adapter.call(input.clone(), &ctx).await);
            assert!(
                !text.contains("Write blocked"),
                "a malformed call writes nothing and must get its own validation error, not the worktree guard: {input} -> {text}"
            );
            assert!(
                text.contains(tool_text),
                "expected the tool's own validation text `{tool_text}`: {input} -> {text}"
            );
        }
    }

    /// Drift guard for `artifact::preflight`: it is a third hand-kept list beside the schema enum
    /// and `is_mutating_doc_action`, and a mutating action missing from it falls to `_ => Ok(())`,
    /// so its malformed calls would meet the worktree guard again with the suite still green.
    /// Every required-argument write action refuses a bare `{action}` call, so an action that
    /// answers `Ok` has no arm. The oracle is the schema enum, not a literal list here.
    #[test]
    fn every_mutating_doc_action_has_a_preflight_arm() {
        use crate::librarian::tools::Tool as _;
        let schema = crate::librarian::tools::artifact::Artifact.input_schema();
        let mutating: Vec<&str> = schema["properties"]["action"]["enum"]
            .as_array()
            .expect("the action enum is this test's oracle")
            .iter()
            .filter_map(|v| v.as_str())
            .filter(|a| is_mutating_doc_action(a))
            .collect();
        assert!(
            mutating.len() >= 11,
            "anti-vacuity floor: the mutating set should not shrink; got {mutating:?}"
        );
        for action in mutating {
            assert!(
                crate::librarian::tools::artifact::preflight(&json!({ "action": action })).is_err(),
                "`{action}` is a mutating doc action with required arguments, but preflight accepted a bare call: it has no arm"
            );
        }
    }

    /// The predicate itself, over the shapes the table above cannot reach without a catalog.
    #[test]
    fn doc_call_can_write_is_keyed_on_the_effect_not_the_action_name() {
        // Reads never write.
        for action in ["find", "get", "graph", "state_at", "event_list", "gather"] {
            assert!(!doc_call_can_write(&json!({"action": action})), "{action}");
        }
        // `delete`/`graft` write only when `force` is exactly `true` or something unrecognised.
        for action in ["delete", "graft"] {
            assert!(
                !doc_call_can_write(&json!({"action": action})),
                "{action} bare"
            );
            assert!(
                !doc_call_can_write(&json!({"action": action, "force": false})),
                "{action} force=false"
            );
            assert!(
                !doc_call_can_write(&json!({"action": action, "force": null})),
                "{action} force=null"
            );
            for force in [
                json!(true),
                json!("true"),
                json!("false"),
                json!(1),
                json!({}),
            ] {
                assert!(
                    doc_call_can_write(&json!({"action": action, "force": force})),
                    "{action} force={force} must keep the guard"
                );
            }
        }
        // Every other mutating action always keeps the guard, `force` or not.
        for action in [
            "create",
            "update",
            "move",
            "link",
            "append_entry",
            "update_entry",
            "rekey_prefix",
            "event_create",
            "augment",
        ] {
            assert!(doc_call_can_write(&json!({"action": action})), "{action}");
            assert!(
                doc_call_can_write(&json!({"action": action, "force": false})),
                "{action} force=false must not narrow it"
            );
        }
    }

    #[test]
    fn selector_key_projects_tool_and_action() {
        let a = adapter_for_test();
        assert_eq!(
            a.selector_key(&json!({"action": "append_entry", "id": "x"})),
            Some("doc.append_entry".to_string())
        );
        // No action ⇒ the bare tool name. Tool-only shapes (a tool with no `action`
        // param at all) must still be matchable by a declaration keyed on the tool
        // name alone — see the CORRECTION in task-4-brief.md. Falling back to `?`
        // here would make such a declaration unmatchable forever, which is a
        // silent-absence failure, not the fail-safe-toward-delivery direction this
        // feature requires.
        assert_eq!(
            a.selector_key(&json!({"id": "x"})),
            Some(a.name().to_string())
        );
    }

    #[test]
    fn names_tracker_path_still_agrees_with_the_generalised_form() {
        // The trigger names the tracker directory and nothing else: a bug file's path is the
        // repo's business, so `docs/issues/` must NOT route here.
        for p in ["docs/issues/x.md", "docs/trackers/y.md", "src/main.rs"] {
            let v = json!({"abs_path": p});
            assert_eq!(
                names_tracker_path(&v),
                names_path_containing(&v, "docs/trackers/")
            );
        }
        assert!(!names_tracker_path(
            &json!({"abs_path": "docs/issues/x.md"})
        ));
    }

    #[test]
    fn overflow_wins_the_guide_slot_even_on_a_tracker_path() {
        // Regression for the gap this session found: `doc(find|get)` buffers into an
        // @tool_* handle exactly like `symbols`/`references`/`call_graph`, but this
        // adapter's topic split never checked for it, so an overflowing `doc` call could
        // never surface `progressive-disclosure` -- only `librarian`/`tracker-conventions`.
        //
        // The payload here is a REAL overflow, not a stand-in: earlier this session a
        // version of this test hand-inserted an `output_id` key to simulate overflow,
        // which is exactly the field `doc()`'s raw pre-buffer result never carries in
        // production (only `call_content`'s post-buffer envelope does) -- so that test
        // passed while the shipped fix was dead code, confirmed live after a rebuild.
        // Padding past `exceeds_inline_limit`'s ~10KB threshold exercises the same
        // condition `call_content` actually evaluates.
        let a = adapter_for_test();
        let padding = "x".repeat(11_000);
        let overflowed_tracker_result = json!({
            "abs_path": "docs/trackers/tool-usage-patterns.md",
            "padding": padding,
        });
        assert!(crate::tools::exceeds_inline_limit(
            &serde_json::to_string(&overflowed_tracker_result).unwrap()
        ));
        assert_eq!(
            a.relevant_guide_topic(&overflowed_tracker_result),
            Some("progressive-disclosure")
        );
    }

    #[test]
    fn non_overflowing_tracker_path_still_gets_tracker_conventions() {
        // Companion to the regression above: the new overflow check must not swallow
        // the existing split for results that did NOT overflow.
        let a = adapter_for_test();
        let plain_tracker_result = json!({"abs_path": "docs/trackers/tool-usage-patterns.md"});
        assert_eq!(
            a.relevant_guide_topic(&plain_tracker_result),
            Some("tracker-conventions")
        );
    }
    /// The overflow gate measures the WHOLE result as serialized, never a raw field alone: a result
    /// can be over the limit while no field is over it by itself, because escaping widens `"`, `\`
    /// and control characters, and because bulk spread over several fields adds up. Sized around
    /// the 10,003 B limit in each class, plus the edge itself.
    #[test]
    fn overflow_is_judged_on_the_serialized_result_not_on_any_raw_field() {
        use serde_json::Value;
        let a = adapter_for_test();
        let path = "docs/trackers/tool-usage-patterns.md";
        let one = |s: String| json!({"abs_path": path, "padding": s});
        let two = |s: String| json!({"abs_path": path, "a": s.clone(), "b": s});
        let cases: Vec<(&str, Value)> = vec![
            ("quote", one("\"".repeat(5_002))),
            ("backslash", one("\\".repeat(5_002))),
            ("x01", one("\x01".repeat(1_700))),
            ("x1b", one("\x1b".repeat(1_700))),
            ("ascii", two("a".repeat(5_100))),
            ("euro", two("€".repeat(1_700))),
            ("emoji", two("😀".repeat(1_300))),
        ];
        for (class, result) in cases {
            let fields = result.as_object().unwrap();
            assert!(
                fields
                    .values()
                    .filter_map(Value::as_str)
                    .all(|s| !crate::tools::body_alone_overflows(s)),
                "{class}: fixture: no field may be over the limit alone"
            );
            assert!(
                !crate::tools::response_fits(&result),
                "{class}: fixture: the whole result must be over the limit"
            );
            assert_eq!(
                a.relevant_guide_topic(&result),
                Some("progressive-disclosure"),
                "{class}"
            );
        }
        // The edge: a result exactly on the limit fits, one byte more does not.
        let limit = crate::tools::INLINE_MAX_RESPONSE_LEN;
        let base = one(String::new()).to_string().len();
        let on = one("a".repeat(limit - base));
        assert_eq!(on.to_string().len(), limit);
        assert_eq!(a.relevant_guide_topic(&on), Some("tracker-conventions"));
        let over = one("a".repeat(limit - base + 1));
        assert_eq!(
            a.relevant_guide_topic(&over),
            Some("progressive-disclosure")
        );
    }

    /// A doctor result routes AWAY from `librarian`, so the `fix=` repair modes
    /// must be documented on the schema — the surface a doctor caller receives.
    ///
    /// Both halves are asserted together because either alone is reassuring and
    /// wrong. `d94dd53d` moved the six modes into a `serves: librarian.doctor`
    /// guide section and shipped them unreachable: `relevant_guide_topic` picks
    /// the topic from the RESULT's content via `names_tracker_path`, which scans
    /// `path` inside `violations`, and a real scan names tracker files — measured
    /// 2026-08-31, 128 of 138. So the section was never consulted. Restored in
    /// `c7d66f94`.
    ///
    /// **Still true after the same day's fallthrough fix, for a narrower reason.**
    /// `Tool::call_content` now falls through to the declaring topic when the
    /// result-based one ships nothing, so § *doctor repairs* IS reachable — on a
    /// later call. Not on the first tracker-path-naming call of a session, which
    /// is precisely when a caller forms its first `fix=` call; and a served
    /// section rides the response it should have informed, never precedes it
    /// (`docs/issues/2026-08-31-served-guide-sections-arrive-after-the-call-they-inform.md`).
    /// The schema is the only surface that beats both, which is why these modes
    /// stay inline rather than moving back into the guide now that the guide can
    /// reach them.
    ///
    /// The existing gate `every_observed_shape_of_a_declaring_topic_has_a_section`
    /// could not catch this when it was written: it skips non-declaring topics, and
    /// `tracker-conventions` declared no sections at all, so the routing destination was
    /// invisible to it by construction. It sees the topic now that it declares, and since
    /// 2026-10-17 it reads every pre-collapse census row (`artifact.*`, `artifact_augment`,
    /// `artifact_event.*`, `artifact_refresh.*`) as the `doc.*` shape it became; before that it
    /// checked only the `librarian.*` rows. A `SECTION_WAIVERS` reason carries each unserved
    /// shape as a whole word (the bare `doc` shape included), so this test still owns the claim.
    ///
    /// Mutations that must kill this: move any mode's semantics out of the `fix`
    /// description again; or make `names_tracker_path` ignore `violations[].path`,
    /// which would silently re-point doctor at `librarian` and make the first
    /// assertion false.
    #[test]
    fn doctor_results_route_away_from_librarian_so_fix_modes_stay_in_the_schema() {
        use crate::librarian::tools::Tool as _;

        // Shaped like a real doctor response: violations carrying tracker paths.
        let doctor_result = json!({
            "violations": [{ "check": "missing_file", "path": "docs/trackers/x.md" }]
        });
        assert!(
            names_tracker_path(&doctor_result),
            "this predicate is what sends a doctor result to `tracker-conventions` \
             instead of `librarian`; if it stops firing, librarian.md's doctor \
             sections become reachable and this test's premise is stale"
        );

        let schema = crate::librarian::tools::librarian::Librarian.input_schema();
        let desc = schema["properties"]["fix"]["description"]
            .as_str()
            .expect("fix must carry a description");
        for mode in [
            "prune_missing",
            "reseat_worktree",
            "rehome",
            "repair_frontmatter_id",
            "mint_slugs",
            "export_augmentations",
        ] {
            assert!(
                desc.contains(mode),
                "`{mode}` must be explained in the fix description, not only listed in \
                 the enum — the enum names the modes, the description is what says what \
                 each DOES, and a doctor caller reaches no guide that carries it"
            );
        }
    }

    /// Seed a catalog holding one row for `abs`, at `status`, with `tags`/`title`.
    ///
    /// The id is computed from the CANONICALIZED path because that is what the syncer
    /// does — a tempdir path is a symlink on macOS, and an id derived from the
    /// uncanonicalized form would simply never match, making every assertion below
    /// vacuously "no row found".
    #[cfg(test)]
    fn seed_catalog_for(
        abs: &std::path::Path,
        status: &str,
        tags: Vec<String>,
        title: Option<&str>,
    ) -> (
        String,
        Arc<parking_lot::Mutex<crate::librarian::catalog::Catalog>>,
    ) {
        let id = crate::librarian::ids::artifact_id_from_abs(abs);
        let cat = crate::librarian::catalog::Catalog::open_in_memory().unwrap();
        let mut builder = crate::librarian::catalog::artifact::TestArtifactRowBuilder::new(&id)
            .with_abs_path(abs)
            .with_kind("bug")
            .with_status(status)
            .with_tags(tags);
        if let Some(t) = title {
            builder = builder.with_title(t);
        }
        crate::librarian::catalog::artifact::upsert(&cat, &builder.build()).unwrap();
        (id, Arc::new(parking_lot::Mutex::new(cat)))
    }

    /// The whole of BL-48 in one assertion: a file whose frontmatter says `fixed` must
    /// leave a catalog row that also says `fixed`.
    ///
    /// Without the syncer the row keeps `open` indefinitely, and
    /// `doc(find, kind="bug", status=…)` — the triage query CLAUDE.md and the
    /// activation bootstrap both prescribe — reports a value the file contradicts.
    /// `docs/issues/archive/2026-08-29-edit-markdown-frontmatter-desyncs-catalog-status.md`.
    #[test]
    fn sync_frontmatter_writes_the_files_status_onto_its_catalog_row() {
        use crate::util::librarian_sync::CatalogFrontmatterSync;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("2026-08-30-a-bug.md");
        std::fs::write(
            &path,
            "---\nkind: bug\nstatus: fixed\nclosed: 2026-08-30\n---\n\n# A bug\n",
        )
        .unwrap();
        let abs = std::fs::canonicalize(&path).unwrap();

        let (id, catalog) = seed_catalog_for(&abs, "open", vec![], None);
        let syncer = CatalogFrontmatterSyncer {
            catalog: Arc::clone(&catalog),
        };

        assert!(
            syncer.sync_frontmatter(&path),
            "a path the catalog knows must report that a row was found and updated"
        );

        let row = crate::librarian::catalog::artifact::get(&catalog.lock(), &id)
            .unwrap()
            .expect("the row must still exist");
        assert_eq!(
            row.status, "fixed",
            "the row must adopt the file's status — this single assertion IS the bug"
        );
    }

    /// The one way this hook could do real damage: inventing an artifact for ordinary
    /// markdown. `edit_file` runs on plenty of files the catalog has never heard of,
    /// and every one of them reaches this code.
    #[test]
    fn sync_frontmatter_never_creates_a_row_for_an_uncatalogued_file() {
        use crate::util::librarian_sync::CatalogFrontmatterSync;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ordinary-notes.md");
        std::fs::write(&path, "---\nstatus: fixed\n---\n\n# Notes\n").unwrap();
        let abs = std::fs::canonicalize(&path).unwrap();
        let id = crate::librarian::ids::artifact_id_from_abs(&abs);

        // An EMPTY catalog — nothing seeded, so this path is not an artifact.
        let cat = crate::librarian::catalog::Catalog::open_in_memory().unwrap();
        let catalog = Arc::new(parking_lot::Mutex::new(cat));
        let syncer = CatalogFrontmatterSyncer {
            catalog: Arc::clone(&catalog),
        };

        assert!(
            !syncer.sync_frontmatter(&path),
            "a path with no row must report false"
        );
        assert!(
            crate::librarian::catalog::artifact::get(&catalog.lock(), &id)
                .unwrap()
                .is_none(),
            "and must NOT have created one — turning every edit_file on a stray .md \
             into a catalog write is the one unrecoverable failure available here"
        );
    }

    /// The conservative direction, asserted so it is a decision rather than an accident:
    /// the file wins where it speaks, the row survives where the file is silent.
    ///
    /// This runs after an edit that may have touched a single key. A frontmatter block
    /// that omits `tags` means "not my business" far more often than "delete the tags",
    /// and a full re-derivation from the file is `reindex`'s job, not a per-edit hook's.
    #[test]
    fn sync_frontmatter_preserves_row_fields_the_file_does_not_mention() {
        use crate::util::librarian_sync::CatalogFrontmatterSync;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("partial.md");
        // Only `kind` and `status` — no tags, no title.
        std::fs::write(&path, "---\nkind: bug\nstatus: fixed\n---\n\n# Partial\n").unwrap();
        let abs = std::fs::canonicalize(&path).unwrap();

        let (id, catalog) = seed_catalog_for(
            &abs,
            "open",
            vec!["alpha".to_string(), "beta".to_string()],
            Some("Kept title"),
        );
        let syncer = CatalogFrontmatterSyncer {
            catalog: Arc::clone(&catalog),
        };
        assert!(syncer.sync_frontmatter(&path));

        let row = crate::librarian::catalog::artifact::get(&catalog.lock(), &id)
            .unwrap()
            .expect("row");
        assert_eq!(row.status, "fixed", "the file spoke about status");
        assert_eq!(
            row.tags,
            vec!["alpha".to_string(), "beta".to_string()],
            "the file said nothing about tags, so the row's must survive — a sync that \
             cleared them would silently destroy catalog state on every status flip"
        );
        assert_eq!(
            row.title.as_deref(),
            Some("Kept title"),
            "same for title: silence is not deletion"
        );
    }

    /// The two free functions the door (`codescout call`) uses are the adapter's own
    /// classification, not a copy of it: for every call shape below the free function and
    /// `LibrarianAdapter::is_write` / `::param_aliases` agree.
    ///
    // mutation: make `LibrarianAdapter::is_write` return `true`, or make
    // `librarian_call_is_write` ignore its `tool_name`.
    #[test]
    fn librarian_call_is_write_matches_the_adapter() {
        let ctx = Arc::new(
            crate::librarian::tools::TestToolContextBuilder::new(
                crate::librarian::catalog::Catalog::open_in_memory().unwrap(),
            )
            .build(),
        );
        let adapter = |tool: &str| LibrarianAdapter {
            inner: lib_all_tools()
                .into_iter()
                .find(|t| t.name() == tool)
                .unwrap_or_else(|| panic!("librarian tool `{tool}` is registered")),
            ctx: Arc::clone(&ctx),
        };
        let cases = [
            ("doc", json!({"action": "find"})),
            ("doc", json!({"action": "create"})),
            ("doc", json!({"action": "append_entry"})),
            ("doc", json!({"action": "event_list"})),
            ("doc", json!({"action": "frobnicate"})),
            ("doc", json!({})),
            ("librarian", json!({"action": "status"})),
            ("librarian", json!({"action": "doctor"})),
            ("librarian", json!({"action": "doctor", "fix": true})),
        ];
        let mut writes = 0;
        for (tool, input) in &cases {
            let free = librarian_call_is_write(tool, input);
            assert_eq!(
                free,
                adapter(tool).is_write(input),
                "{tool} {input}: the free function and the adapter disagree"
            );
            writes += usize::from(free);
        }
        assert!(
            writes > 0 && writes < cases.len(),
            "the cases cover both reads and writes ({writes} writes of {})",
            cases.len()
        );
        for tool in ["doc", "librarian"] {
            assert_eq!(
                librarian_param_aliases(tool),
                adapter(tool).param_aliases(),
                "{tool}: aliases"
            );
        }
        assert_eq!(
            librarian_param_aliases("doc"),
            &[("query", "semantic"), ("q", "semantic")]
        );
    }
}
