//! The intent actions of the `memory` tool: `add`, `edit` and `drop` change one section of a
//! topic, `add`, `edit`, `now` and `close` change one entry of a box, `read` with `box` and `query`
//! searches a box, and `list` with `box` lists its live entries.
//!
//! This module parses the call and formats the answer; the work is in
//! [`crate::memory::intent`]. A topic verb runs [`topic::apply`] on the write target, then
//! re-embeds the topic as `write` does. A box verb calls the registered `doc` tool, which the
//! server puts on [`crate::agent::Agent::box_doc`]; without it (the librarian runtime did not start)
//! every box action refuses and every topic action still works. A box write in a linked git
//! worktree refuses and names the main checkout; box reads work there.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::{parse_bool_param, RecoverableError, Tool, ToolContext};
use crate::memory::guarded::GuardedWriteError;
use crate::memory::intent::boxes;
use crate::memory::intent::topic::{self, TopicVerb};
use crate::tools::require_str_param;

/// How many hits `read` with `box` and `query` returns when `limit` is not given. The answer says
/// when it bit: `has_more` and a `more_hint` naming a larger `limit` (`boxes::box_query`).
// cap-class: RESULT_CAP memory.box_query_default_limit — probed
const DEFAULT_BOX_QUERY_LIMIT: usize = 5;

/// Runs the call when `action` is an intent action or a box read: `add`, `edit`, `now`, `close`,
/// `drop`, and `read` or `list` with `box`. `None` hands every other call back to the tool's own
/// arms.
pub(super) async fn dispatch(
    action: &str,
    input: &Value,
    ctx: &ToolContext,
) -> Option<anyhow::Result<Value>> {
    Some(match action {
        "add" | "edit" | "now" | "close" | "drop" => verb(action, input, ctx).await,
        "read" if reads_by_query(input) => read_by_query(input, ctx).await,
        "read" if given(input, "box") => read_box(input, ctx).await,
        "list" if given(input, "box") => list_box(input, ctx).await,
        _ => return None,
    })
}

/// True when `read` is a search of the memory topics by meaning: a `query` and neither a topic
/// nor a box. That is the path `recall` takes.
fn reads_by_query(input: &Value) -> bool {
    given(input, "query") && !names_a_topic(input) && !given(input, "box")
}

/// `read` with a query and no topic or box: the `recall` arm, unchanged, then a zero names the
/// store it searched (the ADR `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`). A hit
/// list that is not empty carries no note, and neither does a zero with `has_more` (a `limit` of 0
/// let no hit through while some match).
async fn read_by_query(input: &Value, ctx: &ToolContext) -> anyhow::Result<Value> {
    let mut recall = input.clone();
    recall["action"] = json!("recall");
    let mut answer = super::Memory.call(recall, ctx).await?;
    if answer["count"] == json!(0) && answer["has_more"] != json!(true) {
        let project = super::semantic_project_key(input, ctx).await?;
        let query = input["query"].as_str().unwrap_or_default();
        answer["note"] = json!(format!(
            "nothing in the semantic memory store of project `{project}` (its memory topics and \
             remembered facts) matched `{query}`"
        ));
        answer["hint"] = json!(
            "rephrase the query, or list the topics with memory(action=\"list\") and read one by \
             `topic`; a topic is searchable only if its last write reached the embedder"
        );
    }
    Ok(answer)
}

/// `key` is in the input with a value other than `null`.
fn given(input: &Value, key: &str) -> bool {
    input.get(key).is_some_and(|v| !v.is_null())
}

/// A topic is named by `topic`, or by the `name` and `key` aliases that
/// [`super::require_topic_param`] accepts.
fn names_a_topic(input: &Value) -> bool {
    ["topic", "name", "key"].iter().any(|k| given(input, k))
}

fn refuse(message: impl Into<String>, hint: impl Into<String>) -> anyhow::Error {
    RecoverableError::with_hint(message, hint).into()
}

/// Which store a verb changes: a memory topic, or a box. The input names exactly one.
enum Route {
    Topic,
    Box,
}

fn route(action: &str, input: &Value) -> anyhow::Result<Route> {
    match (names_a_topic(input), given(input, "box")) {
        (true, true) => Err(refuse(
            format!("`{action}` got both `topic` and `box`; it changes one store, so pass one"),
            "pass `topic` for a section of a memory topic, or `box` for an entry of a box",
        )),
        (false, false) => Err(refuse(
            format!("`{action}` needs `topic` or `box`, and got neither"),
            match action {
                "drop" => "pass `topic`: drop removes a section of a memory topic",
                "now" | "close" => "pass `box`: now and close change an entry of a box",
                _ => {
                    "pass `topic` for a section of a memory topic (memory(action=\"list\") lists \
                      them), or `box` for an entry of a box"
                }
            },
        )),
        (true, false) if matches!(action, "now" | "close") => Err(refuse(
            format!("`{action}` changes an entry of a box, not a memory topic"),
            "pass `box` and `subject` for a box entry; for a topic section use \
             memory(action=\"add\") or memory(action=\"edit\") with `topic`",
        )),
        (false, true) if action == "drop" => Err(refuse(
            "`drop` removes a section of a memory topic, not an entry of a box",
            "pass `topic` and `subject`; to end a box entry use memory(action=\"close\", box=…, \
             subject=…, status=…, content=…)",
        )),
        (true, false) => Ok(Route::Topic),
        (false, true) => Ok(Route::Box),
    }
}

async fn verb(action: &str, input: &Value, ctx: &ToolContext) -> anyhow::Result<Value> {
    match route(action, input)? {
        Route::Topic => topic_verb(action, input, ctx).await,
        Route::Box => box_verb(action, input, ctx).await,
    }
}

/// `add`, `edit` or `drop` on the section `subject` of a topic, in the store `write` writes to.
async fn topic_verb(action: &str, input: &Value, ctx: &ToolContext) -> anyhow::Result<Value> {
    let topic = super::require_topic_param(input)?;
    let subject = require_str_param(input, "subject")?;
    let verb = match action {
        "add" => TopicVerb::Add {
            subject,
            content: require_str_param(input, "content")?,
        },
        "edit" => TopicVerb::Edit {
            subject,
            old_string: require_str_param(input, "old_string")?,
            new_string: require_str_param(input, "new_string")?,
        },
        "drop" => TopicVerb::Drop { subject },
        other => anyhow::bail!("`{other}` is not a topic verb"),
    };

    if parse_bool_param(&input["private"]) {
        // The private store has no anchors and no semantic copy, as for `write`.
        ctx.agent
            .with_project_at(ctx.workspace_override.as_deref(), |p| {
                applied(&p.private_memory, None, topic, verb).map(|_| ())
            })
            .await?;
        return Ok(json!("ok"));
    }

    let dirs = super::resolve_memory_dirs(input, ctx).await?;
    if let Some(refusal) = held_only_by_the_other_layout(&dirs, topic)? {
        return Err(refusal);
    }
    if let Some(main_dir) = dirs.inherited_holder(topic)? {
        if !dirs.primary_holds(topic)? {
            // As for `delete`: a worktree never writes into the main checkout, and a section verb
            // does not fork the topic into a shadow copy here.
            return Err(refuse(
                format!(
                    "topic '{topic}' is held by the main checkout ({}), not by this worktree",
                    main_dir.display()
                ),
                "A worktree never writes into the main checkout. Change the topic there, or \
                 memory(action=\"write\") a copy of it here and change that.",
            ));
        }
    }
    let anchor_root = ctx
        .agent
        .require_project_root_for(ctx.workspace_override.as_deref())
        .await
        .ok();
    let store = crate::memory::MemoryStore::from_dir(dirs.primary.clone())?;
    let (content, mut warnings) = applied(&store, anchor_root.as_deref(), topic, verb)?;
    reembed(ctx, input, topic, &content, &dirs.primary, &mut warnings).await;
    Ok(if warnings.is_empty() {
        json!("ok")
    } else {
        json!({ "status": "ok", "warnings": warnings })
    })
}

/// The refusal for a topic that the project's other layout holds and the write target does not.
///
/// A workspace member reached by id reads two layouts: the write target
/// `<workspace>/.codescout/projects/<id>/memories` and the member's own
/// `<member>/.codescout/memories` (`MemoryReadDirs::secondary`). `read` shows a topic of either,
/// but a section verb writes the write target only, where this topic does not exist, and a `write`
/// there would make a copy that shadows the member's file from then on. So the verb is refused.
/// The hint names the call that reaches the member's own layout: a call pinned to the member's
/// root makes that root its workspace, whose root project's store is `<member>/.codescout/memories`
/// (`member_memory_dir` for relative root `.`), so the same verb runs there with its anchor step.
/// Pinned by `a_section_verb_on_a_topic_only_the_other_layout_holds_is_refused_without_a_write_hint`.
pub(super) fn held_only_by_the_other_layout(
    dirs: &super::MemoryReadDirs,
    topic: &str,
) -> anyhow::Result<Option<anyhow::Error>> {
    let Some(secondary) = dirs.secondary.as_ref() else {
        return Ok(None);
    };
    if dirs.primary_holds(topic)? {
        return Ok(None);
    }
    let store = crate::memory::MemoryStore::from_dir_readonly(secondary.clone());
    if store.read(topic)?.is_none() {
        return Ok(None);
    }
    let slash = crate::util::fs::to_forward_slash;
    let member_root = secondary
        .parent()
        .and_then(Path::parent)
        .map(slash)
        .unwrap_or_else(|| slash(secondary));
    Ok(Some(
        RecoverableError::with_hint(
            format!(
                "topic '{topic}' is held by this project's own layout ({}, file {}), not by the \
                 write target {}",
                slash(secondary),
                slash(&store.topic_path(topic)),
                slash(&dirs.primary)
            ),
            format!(
                "repeat the call with workspace=\"{member_root}\" and without project_id: that pin \
                 makes the member's own layout the write target, and the change keeps its anchor \
                 step. Editing the file directly also works, but skips the anchor step and the \
                 semantic re-embed."
            ),
        )
        .into(),
    ))
}

/// [`topic::apply`], with its refusals carrying the store they searched (on the error, as the ADR
/// `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md` mechanism 3 says), and the lock
/// timeout turned into a refusal that says to retry. Returns the new topic text and the warnings
/// of the anchor step.
fn applied(
    store: &crate::memory::MemoryStore,
    anchor_root: Option<&Path>,
    topic: &str,
    verb: TopicVerb,
) -> anyhow::Result<(String, Vec<String>)> {
    match topic::apply(store, anchor_root, topic, verb) {
        Ok((change, warnings)) => Ok((change.content, warnings)),
        Err(GuardedWriteError::Shrink(r)) => Err(super::shrink_guard_error(topic, &r).into()),
        Err(GuardedWriteError::Failed(mut e)) => {
            if let Some(r) = e.downcast_mut::<RecoverableError>() {
                // `apply` already put the topic on the message; the directory goes beside it.
                r.extra.insert(
                    "searched".into(),
                    json!([crate::util::fs::to_forward_slash(store.dir())]),
                );
                return Err(e);
            }
            if e.downcast_ref::<crate::memory::LockTimedOut>().is_some() {
                return Err(refuse(
                    format!("topic `{topic}` was not changed: {e}"),
                    "another process is writing this memory store; retry the call",
                ));
            }
            Err(e)
        }
    }
}

/// Re-embeds the changed topic as `write` does, anchors included. A failure is a warning: the file
/// is written, and the answer says that its semantic copy is not.
async fn reembed(
    ctx: &ToolContext,
    input: &Value,
    topic: &str,
    content: &str,
    memories_dir: &Path,
    warnings: &mut Vec<String>,
) {
    let sidecar = memories_dir.join(format!("{topic}.anchors.toml"));
    let path_files: HashSet<String> = crate::memory::anchors::read_anchor_file(&sidecar)
        .map(|af| af.anchors.into_iter().map(|a| a.path).collect())
        .unwrap_or_default();
    match super::cross_embed_memory(ctx, input, topic, content, &path_files).await {
        Ok(w) => warnings.extend(w),
        Err(e) => {
            tracing::warn!("cross-embed memory failed (non-fatal): {e}");
            warnings.push(format!("cross-embed failed: {e}"));
        }
    }
}

/// The registered `doc` tool, or the refusal that says the librarian runtime is absent.
fn box_doc(ctx: &ToolContext, key: &str) -> anyhow::Result<Arc<dyn Tool>> {
    ctx.agent.box_doc().ok_or_else(|| {
        refuse(
            format!(
                "box `{key}` cannot be reached: the librarian runtime is absent in this server, \
                 and box actions go through its `doc` tool"
            ),
            "memory topics still work: pass `topic` instead of `box`. Boxes need the librarian, \
             which starts unless LIBRARIAN_ENABLED=0 or `[librarian] enabled = false` in \
             .codescout/project.toml; a failed start is in the server log.",
        )
    })
}

/// The `memory(box=…)` route's door to `doc`: the registered `doc` tool, called with the `memory`
/// call's own context, so the nested call resolves against the same `workspace` pin or active
/// project. It takes no write lock: the server holds the one of the `memory` call.
pub(crate) struct AdapterDoor<'a> {
    doc: Arc<dyn Tool>,
    ctx: &'a ToolContext,
    root: PathBuf,
    /// The write gate of `doc` for the call, asked once when the door is built
    /// ([`Tool::derived_writes_open`]).
    gate_open: bool,
}

impl<'a> AdapterDoor<'a> {
    /// The door over `doc` for the call whose context is `ctx`; its root is [`box_root`].
    pub(crate) async fn new(doc: Arc<dyn Tool>, ctx: &'a ToolContext) -> anyhow::Result<Self> {
        let gate_open = doc.derived_writes_open(ctx).await;
        let root = box_root(ctx, gate_open).await?;
        Ok(Self {
            doc,
            ctx,
            root,
            gate_open,
        })
    }
}

#[async_trait::async_trait]
impl boxes::DocDoor for AdapterDoor<'_> {
    async fn call(&self, input: Value) -> anyhow::Result<Value> {
        self.doc.call(input, self.ctx).await
    }

    fn root(&self) -> &Path {
        &self.root
    }

    /// `true` while the write gate of `doc` is open for the call: a linked worktree's entries are
    /// then named to `doc` by key ([`boxes::DocDoor::addresses_by_key`]).
    fn addresses_by_key(&self) -> bool {
        self.gate_open
    }
}

/// The checkout whose box folders the memory route reads and writes: the root the nested `doc` call
/// resolves against (`LibrarianAdapter::call`: the call's `workspace` pin, else the active
/// project), canonical. In a linked git worktree it is the worktree's own root where the write gate
/// of `doc` is open for the call (`gate_open`: the checkout has opted in and the rollback switch is
/// not set), because there the nested `doc` call resolves a box key and an entry in the worktree's
/// own index and the box folder is the worktree's. With the gate closed it is the same place in the
/// main checkout, because there `doc` resolves a box key to the main checkout's readme and lists
/// the main checkout's entries ([`refuse_box_write_in_a_worktree`]).
async fn box_root(ctx: &ToolContext, gate_open: bool) -> anyhow::Result<PathBuf> {
    let root = ctx
        .agent
        .require_project_root_for(ctx.workspace_override.as_deref())
        .await?;
    let root = std::fs::canonicalize(&root).unwrap_or(root);
    let Some(boxes::LinkedWorktree { checkout, main }) = boxes::linked_worktree(&root) else {
        return Ok(root);
    };
    if gate_open {
        return Ok(root);
    }
    Ok(match root.strip_prefix(&checkout) {
        Ok(inside) if !inside.as_os_str().is_empty() => main.join(inside),
        _ => main,
    })
}

/// `add`, `edit`, `now` or `close` on the live entry `subject` of the box `box`.
async fn box_verb(action: &str, input: &Value, ctx: &ToolContext) -> anyhow::Result<Value> {
    let key = require_str_param(input, "box")?;
    refuse_topic_scope_params(action, key, input)?;
    let doc = box_doc(ctx, key)?;
    refuse_box_write_in_a_worktree(action, key, ctx, doc.as_ref()).await?;
    let door = AdapterDoor::new(doc, ctx).await?;
    let door = &door;
    let subject = require_str_param(input, "subject")?;
    match action {
        "add" => {
            let fields = input.get("fields").filter(|v| !v.is_null());
            boxes::box_add(
                door,
                key,
                require_str_param(input, "kind")?,
                subject,
                require_str_param(input, "content")?,
                fields,
            )
            .await
        }
        "edit" => {
            // Two kinds of change, one per call: the body (`old_string` and `new_string`), or
            // the title and the declared fields (`new_title` and `fields`), or a status that is not
            // terminal (`status`), as `codescout box <key> edit` takes them.
            let title = input.get("new_title").filter(|v| !v.is_null());
            let fields = input.get("fields").filter(|v| !v.is_null());
            let status = input.get("status").filter(|v| !v.is_null());
            if title.is_none() && fields.is_none() && status.is_none() {
                return boxes::box_edit(
                    door,
                    key,
                    subject,
                    require_str_param(input, "old_string")?,
                    require_str_param(input, "new_string")?,
                )
                .await;
            }
            if given(input, "old_string") || given(input, "new_string") {
                return Err(refuse(
                    "memory(action=\"edit\") got `old_string` or `new_string` with `new_title` or \
                     `fields`: give one kind of change per call",
                    "`old_string` and `new_string` change the body; `new_title` and `fields` change \
                     the frontmatter. Send them in two calls",
                ));
            }
            let title = match title {
                None => None,
                Some(Value::String(t)) => Some(t.as_str()),
                Some(_) => {
                    return Err(refuse(
                        "`new_title` must be a string",
                        "pass the new title of the entry, one line",
                    ))
                }
            };
            let fields =
                match fields {
                    None => serde_json::Map::new(),
                    Some(Value::Object(map)) => map.clone(),
                    Some(_) => return Err(refuse(
                        "`fields` must be a JSON object",
                        "pass the declared fields to set, e.g. {\"revisit_by\": \"2026-12-14\"}; \
                         `null` deletes one",
                    )),
                };
            let status = match status {
                None => None,
                Some(Value::String(s)) => Some(s.as_str()),
                Some(_) => return Err(refuse(
                    "`status` must be a string",
                    "pass a status of the box that is not terminal (`close` takes a terminal one)",
                )),
            };
            boxes::box_set(door, key, subject, title, &fields, status).await
        }
        "now" => boxes::box_now(door, key, subject, require_str_param(input, "content")?).await,
        "close" => {
            boxes::box_close(
                door,
                key,
                subject,
                require_str_param(input, "status")?,
                require_str_param(input, "content")?,
            )
            .await
        }
        other => anyhow::bail!("`{other}` is not a box verb"),
    }
}
/// Refuses the parameters that scope a memory topic when the call names a box: `project_id`
/// picks a project's topic store, `private` and `include_private` the private one, and a box is
/// reached through the `doc` catalog of the call's workspace whatever they say. A `false` flag
/// asks for what happens anyway, so only a true one is refused.
fn refuse_topic_scope_params(action: &str, key: &str, input: &Value) -> anyhow::Result<()> {
    let call = format!("memory(action=\"{action}\", box=\"{key}\")");
    if given(input, "project_id") {
        return Err(refuse(
            format!(
                "{call} got `project_id`, which picks the memory topics of a project; a box is \
                 reached through the `doc` catalog of the call's workspace, so it does not apply"
            ),
            "omit project_id; to reach a box of another checkout, pass workspace=\"<its root>\"",
        ));
    }
    for flag in ["private", "include_private"] {
        if parse_bool_param(&input[flag]) {
            return Err(refuse(
                format!(
                    "{call} got `{flag}`, which applies to the private memory topics; a box has \
                     no private store"
                ),
                format!("omit {flag}, or pass `topic` for a private memory topic"),
            ));
        }
    }
    Ok(())
}

/// Refuses a box write when the call resolves to a linked git worktree and the write cannot run
/// there, naming the main checkout.
///
/// A write runs in a worktree when the write gate of `doc` is open for the call
/// (`doc.derived_writes_open`: the checkout has opted in to its derived index and the rollback
/// switch is not set), whatever the box's `commit` mode. Then `doc` resolves the box key and the
/// entry in the worktree's own index and writes the worktree's own file, and the box route reads
/// the worktree's folder ([`box_root`]). This route records and commits nothing for any box, so a
/// batched box needs no more than an unbatched one.
///
/// Otherwise the write is refused. With the gate closed, the `doc` tool resolves a box key to the
/// main checkout's readme and an entry id to the main checkout's file, and its `update` writes a
/// fork of that file into the worktree: the worktree's own copy is replaced by the main body, and
/// the box, listed from the main checkout's folder, no longer shows the entry, as it never shows
/// one `add` files under the worktree. So no box write runs in a worktree, as a topic section verb
/// never writes a topic the main checkout holds.
///
/// The root is the one the nested `doc` call resolves against (`LibrarianAdapter::call`): the
/// call's `workspace` pin, else the active project; the worktree test is
/// [`boxes::linked_worktree`], the one the command line's box writes ask too. A call pinned to the
/// main checkout resolves there and writes the main entry, which is the remedy the hint names.
async fn refuse_box_write_in_a_worktree(
    action: &str,
    key: &str,
    ctx: &ToolContext,
    doc: &dyn Tool,
) -> anyhow::Result<()> {
    let root = ctx
        .agent
        .require_project_root_for(ctx.workspace_override.as_deref())
        .await?;
    let Some(boxes::LinkedWorktree { checkout, main }) = boxes::linked_worktree(&root) else {
        return Ok(());
    };
    if doc.derived_writes_open(ctx).await {
        return Ok(());
    }
    let slash = crate::util::fs::to_forward_slash;
    let (checkout, main) = (slash(&checkout), slash(&main));
    Err(refuse(
        format!(
            "memory(action=\"{action}\", box=\"{key}\") writes a box entry, and this call's \
             checkout {checkout} is a linked worktree of the main checkout {main}: a box entry \
             written from a worktree is not reachable from the next call, so box writes are \
             refused here"
        ),
        format!(
            "repeat the call with workspace=\"{main}\": the pin makes the main checkout the \
             call's workspace, and the entry is written there. Box reads work from this worktree: \
             memory(action=\"list\", box=\"{key}\") and memory(action=\"read\", box=\"{key}\", \
             query=…)."
        ),
    ))
}

/// `read` with `box`: a search of that box by meaning. It needs `query`; an entry itself is a
/// file, read at the path `list` gives.
async fn read_box(input: &Value, ctx: &ToolContext) -> anyhow::Result<Value> {
    let key = box_and_no_topic("read", input)?;
    let doc = box_doc(ctx, key)?;
    let Some(query) = input.get("query").and_then(Value::as_str) else {
        return Err(refuse(
            format!("`read` with `box` searches box `{key}` and needs `query`"),
            format!(
                "pass query=…, or list the entries with memory(action=\"list\", box=\"{key}\") \
                 and read one at its path"
            ),
        ));
    };
    let limit = match input.get("limit").filter(|v| !v.is_null()) {
        None => DEFAULT_BOX_QUERY_LIMIT,
        Some(v) => match v.as_u64().filter(|n| *n >= 1) {
            Some(n) => usize::try_from(n).unwrap_or(usize::MAX),
            None => {
                return Err(refuse(
                    format!("`limit` must be a whole number of at least 1, got {v}"),
                    format!("pass limit={DEFAULT_BOX_QUERY_LIMIT}, or omit it"),
                ))
            }
        },
    };
    boxes::box_query(&AdapterDoor::new(doc, ctx).await?, key, query, limit).await
}

/// `list` with `box`: the live entries of that box, and in `not_listed` how many closed and
/// archived entries it leaves out.
async fn list_box(input: &Value, ctx: &ToolContext) -> anyhow::Result<Value> {
    let key = box_and_no_topic("list", input)?;
    let doc = box_doc(ctx, key)?;
    boxes::box_list(&AdapterDoor::new(doc, ctx).await?, key).await
}

/// The `box` of a `read` or `list`, refused when a topic is named too, or a parameter that
/// scopes a memory topic (`project_id`, `private`, `include_private`).
fn box_and_no_topic<'a>(action: &str, input: &'a Value) -> anyhow::Result<&'a str> {
    if names_a_topic(input) {
        return Err(refuse(
            format!("`{action}` got both `topic` and `box`; pass one"),
            "pass `topic` for a memory topic, or `box` for a box",
        ));
    }
    let key = require_str_param(input, "box")?;
    refuse_topic_scope_params(action, key, input)?;
    Ok(key)
}
