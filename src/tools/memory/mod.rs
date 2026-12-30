//! Memory tools: persistent per-project knowledge store.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::{parse_bool_param, OutputForm, Tool, ToolContext};
use crate::error::RecoverableError;
use serde_json::{json, Value};

mod intent;
mod recall_view;

/// The box tests of `memory::intent::boxes` run the box functions on the door this route builds.
#[cfg(test)]
pub(crate) use intent::AdapterDoor;

/// Render a `memory(action="read")` result.
///
/// Normally the memory text verbatim. When the topic resolved from the project's
/// OTHER memory store rather than the write target, the note goes FIRST: this
/// function's output is the memory body, so a trailing note is what any
/// downstream truncation cuts, and a caller pasting the result would carry it
/// into the memory itself.
///
/// A section-filtered read that named sections the memory does not have carries
/// them under `missing` (and the count past the cap under `missing_names_omitted`).
/// They are noted at the head too, as a JSON array so a name holding `, ` reads
/// back as one name: rendered as `content` alone, a read naming one real and one
/// absent section looked exactly like a read naming only the real one.
///
/// These fields exist only in the split-store case, so this branch is the only
/// thing that renders them — a field the formatter drops reaches nobody, which is
/// how `docs/issues/archive/2026-08-26-read-file-truncation-flag-never-rendered.md`
/// shipped inert.
fn format_read_memory(result: &Value) -> String {
    let content = result["content"].as_str().unwrap_or("");
    let mut head = String::new();
    if let (Some(from), Some(target)) = (
        result["resolved_from"].as_str(),
        result["write_target"].as_str(),
    ) {
        if result["from_main_checkout"].as_bool() == Some(true) {
            head.push_str(&format!(
                "⚠ read from {from} — the MAIN checkout's memory store, not this worktree's. \
                 It may differ from this worktree's own commit. memory(action='write') on this \
                 topic forks it into {target}; the main checkout's copy is never touched.\n\n"
            ));
        } else {
            head.push_str(&format!(
                "⚠ read from {from} — this project's other memory store. \
                 memory(action='write') on this topic targets {target} instead, which \
                 would leave the text below untouched and shadowed by a second copy.\n\n"
            ));
        }
    }
    if let Some(missing) = result["missing"].as_array() {
        let more = match result["missing_names_omitted"].as_u64() {
            Some(n) => format!(" and {n} more not listed"),
            None => String::new(),
        };
        head.push_str(&format!(
            "⚠ sections not found: {}{more}\n\n",
            Value::Array(missing.clone())
        ));
    }
    if let Some(line) = crate::memory::metadata::compact(&result["metadata"]) {
        head.push_str(&line);
        head.push_str("\n\n");
    }
    format!("{head}{content}")
}

fn format_list_memories(result: &Value) -> String {
    // include_private=true path: { shared: [...], private: [...] }
    if let (Some(shared), Some(private)) =
        (result["shared"].as_array(), result["private"].as_array())
    {
        let mut out = format!("{} shared, {} private", shared.len(), private.len());
        for t in shared {
            if let Some(name) = t.as_str() {
                out.push_str(&format!("\n  {name}"));
            }
        }
        if !private.is_empty() {
            out.push_str("\n  -- private --");
            for t in private {
                if let Some(name) = t.as_str() {
                    out.push_str(&format!("\n  {name}"));
                }
            }
        }
        return out;
    }
    // Default path: { topics: [...] }
    let topics = match result["topics"].as_array() {
        Some(t) if !t.is_empty() => t,
        _ => return "0 topics".to_string(),
    };
    let mut out = format!("{} topics", topics.len());
    for topic in topics.iter() {
        if let Some(name) = topic.as_str() {
            out.push_str(&format!("\n  {name}"));
        }
    }
    out
}

pub struct Memory;

fn extract_title(content: &str) -> String {
    let first_sentence_end = content
        .find(". ")
        .or_else(|| content.find(".\n"))
        .map(|i| i + 1)
        .unwrap_or(content.len());
    let end = first_sentence_end.min(80).min(content.len());
    // Use safe_truncate to avoid panicking on multi-byte char boundaries
    let truncated = crate::tools::safe_truncate(content, end);
    let mut title = truncated.to_string();
    if end < content.len() && !title.ends_with('.') {
        title.push_str("...");
    }
    title
}
/// Epoch-seconds as a zero-padded 10-digit string. Lexicographic compare ==
/// numeric compare until year 2286. Used as `created_at` / `updated_at` for
/// new semantic memories so `MemoryOrder::UpdatedAtDesc` sorts correctly.
fn now_epoch_string() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs:010}")
}

/// Resolve the topic parameter, accepting `topic` (canonical) or the
/// `name` / `key` aliases. LLMs frequently call `memory(action="read",
/// name="...")` — the strict missing-`topic` error makes the tool feel
/// brittle for what is effectively a synonym. Error message still
/// references the canonical `topic` so the schema stays the source of
/// truth.
fn require_topic_param(input: &Value) -> anyhow::Result<&str> {
    // Delegates rather than carrying its own message: this used to hold a private
    // copy of the generic "Add the required 'topic' parameter" text, which meant the
    // shared hint table was silently bypassed on the tool's most-used path. Live
    // verification caught it after the table shipped — `query` taught the call and
    // `topic`, on the same tool, did not. BL-3 Class B.
    crate::tools::require_str_param_or(input, "topic", &["name", "key"])
}

/// Rank `available` topics by shared kebab/slash/underscore token overlap with
/// `query`, returning up to 5 (best first, alpha-tie-broken). Topic names are
/// structured (`iel-solver-debug`, `research/agent-memory`), so token overlap
/// surfaces siblings of a misremembered name far better than raw edit distance.
fn closest_topics(query: &str, available: &[String]) -> Vec<String> {
    fn tokens(s: &str) -> Vec<&str> {
        s.split(['-', '/', '_']).filter(|t| !t.is_empty()).collect()
    }
    let q = tokens(query);
    let mut scored: Vec<(usize, &String)> = available
        .iter()
        .map(|t| {
            (
                tokens(t).into_iter().filter(|tok| q.contains(tok)).count(),
                t,
            )
        })
        .filter(|(shared, _)| *shared > 0)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    scored.into_iter().take(5).map(|(_, t)| t.clone()).collect()
}

/// The refusal a would-be destructive `memory(write)` gets.
///
/// Mirrors the artifact body-shrink guard in `librarian/tools/update.rs` — and
/// since 2026-08-29 shares its predicate outright via
/// `crate::util::shrink_guard`. Name the guard, show both dimensions, and name
/// BOTH ways forward. The hint leads with *why* rather than *what*, because the
/// failure mode is a wrong mental model — callers reach for `write` believing it
/// appends. It replaces.
///
/// Motivating incident: two new sections written to a 17-section memory
/// deleted the other fifteen and returned `{"status":"ok"}`.
/// See `docs/issues/archive/2026-08-28-memory-write-has-no-shrink-guard.md`.
fn shrink_guard_error(topic: &str, r: &crate::memory::ShrinkReport) -> RecoverableError {
    RecoverableError::with_hint(
        format!("memory-shrink guard: write to '{topic}' {}", r.describe()),
        "memory(action=\"write\") REPLACES the topic wholesale — it does not append. \
             To change one section, pass topic and subject (the section) to memory(action=\"add\") \
             to append to it, memory(action=\"edit\") to replace text inside it, or \
             memory(action=\"drop\") to remove it. If the shrinkage is intentional (a deliberate \
             rewrite or prune), re-call write with force=true.",
    )
    .with_extra(
        "shrink",
        json!({
            "old_bytes": r.old_bytes,
            "new_bytes": r.new_bytes,
            "byte_pct": r.byte_pct,
            "old_lines": r.old_lines,
            "new_lines": r.new_lines,
            "line_pct": r.line_pct,
            "tripped_on": r.dimension.as_str(),
        }),
    )
}

/// The refusal a `memory` write or section verb gets when it would grow a topic past the project's
/// `topic_cap_bytes`. It names the sizes, the way out, and that `force` is not one.
fn cap_error(topic: &str, r: &crate::memory::guarded::CapReport) -> RecoverableError {
    RecoverableError::with_hint(
        format!("memory topic cap: write to '{topic}' {}", r.describe()),
        "Shorten the topic, or file the new text as a box entry with `codescout box add`. \
         `force` lifts the shrink guard and not this cap.",
    )
    .with_extra(
        "cap",
        json!({ "before": r.before, "after": r.after, "cap": r.cap }),
    )
}

/// The `topic_cap_bytes` that limits this call's write, or `None` when nothing does.
///
/// A private topic and a topic of another project (`project_id`) have no cap: the setting belongs
/// to the project whose shared store the call writes to, and only the active project's config is
/// at hand here.
async fn topic_cap(input: &Value, ctx: &ToolContext) -> anyhow::Result<Option<usize>> {
    if parse_bool_param(&input["private"]) || input.get("project_id").is_some() {
        return Ok(None);
    }
    ctx.agent
        .with_project_at(ctx.workspace_override.as_deref(), |p| {
            Ok(p.config.memory.topic_cap_bytes)
        })
        .await
}

/// Where the memories of a project with a memories box are.
const BOX_HOME: &str = "this project keeps its memories in a box: `codescout box memories list`, \
                        then `codescout box memories show <entry> --full`";

/// Whether the project at `root` keeps its memories in a `memories/` box, not in the topic store.
fn keeps_memories_in_a_box(root: &Path) -> bool {
    crate::map::gather::gather(root).has_memories_box()
}

/// Build the "topic not found" error for memory reads. Rather than a bare
/// warning telling the caller to go run `list`, the response embeds a *preview*
/// of the store — up to five `did_you_mean` suggestions, plus the full
/// `available_topics` list when the store is small — so the caller self-corrects
/// in one round-trip. A large store reports only `available_count`.
/// Stays a `RecoverableError` (`ok:false`) so genuine misconfiguration (wrong
/// `project_id`, empty store) still surfaces rather than reading as success.
/// `boxed` says that the project keeps its memories in a box ([`keeps_memories_in_a_box`]): the
/// hint then names the box first, because the topic store holds only what is left there.
fn topic_not_found_error(topic: &str, available: Vec<String>, boxed: bool) -> RecoverableError {
    /// A store this small is listed in full: the list is shorter than the advice.
    const LIST_IN_FULL_UP_TO: usize = 10;
    let suggestions = closest_topics(topic, &available);
    let hint = if available.is_empty() {
        "no memory topics exist yet — create one with \
         memory(action='write', topic=…, content=…)"
            .to_string()
    } else if available.len() <= LIST_IN_FULL_UP_TO {
        if suggestions.is_empty() {
            format!(
                "{} topic(s) available — see `available_topics` in this response",
                available.len()
            )
        } else {
            format!(
                "did you mean: {}? Full list in `available_topics`",
                suggestions.join(", ")
            )
        }
    } else if suggestions.is_empty() {
        format!(
            "{} topic(s) exist and none is near that name — list them with memory(action=\"list\")",
            available.len()
        )
    } else {
        format!(
            "did you mean: {}? {} topic(s) exist; list them with memory(action=\"list\")",
            suggestions.join(", "),
            available.len()
        )
    };
    let hint = match (boxed, available.is_empty()) {
        (false, _) => hint,
        (true, true) => BOX_HOME.to_string(),
        (true, false) => format!("{BOX_HOME}; in the topic store: {hint}"),
    };
    let count = available.len();
    let mut err = RecoverableError::with_hint(format!("topic '{topic}' not found"), hint)
        .with_extra("available_count", json!(count));
    if count <= LIST_IN_FULL_UP_TO {
        err = err.with_extra("available_topics", json!(available));
    }
    if !suggestions.is_empty() {
        err = err.with_extra("did_you_mean", json!(suggestions));
    }
    err
}

/// The refusal for a memory call whose embedder could not be built. The hint is the active
/// backend's own: only the Qdrant stack is started with `retrieval-stack.sh`.
fn embedder_unavailable(
    e: anyhow::Error,
    backend: crate::retrieval::code_store::VectorBackend,
) -> anyhow::Error {
    RecoverableError::with_hint(format!("embedder unavailable: {e}"), backend.offline_hint()).into()
}

/// The chunk budget for memory content, from the RESOLVED model — never
/// `p.config.embeddings.model_or_default()`, which is the raw project.toml-only
/// copy that can diverge from what the shared embedder (`ctx.agent.memory_embedder_for`)
/// was actually built from whenever an env var overrides project.toml. Shared by
/// [`cross_embed_memory`] and [`find_semantic_anchors`], which segment the SAME
/// point id and must therefore agree with each other, not just with the config.
///
/// Does not reuse the embedder's own model — `Agent::memory_embedder_for` caches the
/// type-erased `Arc<dyn DenseEmbedder>` by config key and does not expose the config it
/// resolved. Re-resolving here reads the same root's config through the same function, so the
/// two agree unless the config changes between them, which is a narrower, separate risk from
/// the one this fixes (env vs project.toml) and is not addressed here.
fn resolved_chunk_budget(root: &std::path::Path) -> anyhow::Result<usize> {
    let model = crate::retrieval::config::RetrievalConfig::from_env_and_project(Some(root))?.model;
    Ok(crate::embed::chunk_size_for_model(&model))
}

/// Best-effort cross-embed a markdown memory into the semantic store, with its semantic
/// anchors. Called on `write` so that structured memories are also discoverable via `recall`.
///
/// Embeds the content ONCE and upserts the point ONCE. It used to be two functions that each
/// embedded the same content and each upserted it (the second overwriting the first's point).
/// A failed anchor search does not lose the memory: the point is upserted without anchors and
/// the failure comes back as a warning. A failure to embed or upsert is an `Err`.
/// docs/issues/2026-10-30-memory-write-embeds-and-upserts-the-same-content-twice.md
async fn cross_embed_memory(
    ctx: &ToolContext,
    input: &Value,
    topic: &str,
    content: &str,
    path_anchor_files: &HashSet<String>,
) -> anyhow::Result<Vec<String>> {
    // One root for every resolution below, read once. docs/issues/archive/2026-10-24-a-memory-call-resolves-its-root-three-times-so-a-concurrent-activate-can-split-the-row-from-its-database.md
    let pin = call_pin(ctx).await;
    let pin = pin.as_deref();
    // The key follows the call's `project_id`, not the focus: the file went to the named
    // project's directory, so its point must carry that project's key.
    // docs/issues/archive/2026-10-29-memory-write-with-a-project-id-cross-embeds-under-the-focused-project-not-the-named-one.md
    let project_id = input.get("project_id").and_then(Value::as_str);
    let (keys, project_dir) = ctx.agent.checkout_keys_and_dir(pin, project_id).await?;
    // The anchor search reads the CODE index, where a worktree's files are under main's name.
    let code_id = keys.name.clone();
    let (config, root) = ctx
        .agent
        .with_project_at(pin, |p| Ok((p.config.memory.clone(), p.root.clone())))
        .await?;

    // `embed_document`, not `embed`: this is a document being stored. `embed` is
    // the query side and carries an asymmetric model's query prefix.
    // docs/issues/archive/2026-08-11-memory-documents-stored-query-prefixed.md
    //
    // Budget from the RESOLVED model, not `p.config.embeddings.model_or_default()`
    // (the raw project.toml-only copy) — that field can diverge from the model the
    // shared embedder was actually built from whenever an env var overrides
    // project.toml. Same divergence `src/main.rs` warns about for `client.config.model`
    // vs `p.config.embeddings.model`; Task 8 of
    // docs/plans/2026-09-17-embedding-config-consolidation.md names this exact site.
    //
    // `chunk_size_for_model` was kept alive precisely for consumers like this one —
    // the decision in
    // docs/issues/archive/2026-08-11-chunk-size-for-model-dead-on-production-path.md
    // rejected it for sizing CODE CHUNKS (where 1200 chars is benchmark-backed and
    // model-independent), while keeping the function because it is correct for the
    // per-model arms. Memory content has no such benchmarked size; its only real
    // constraint is the ceiling, which is what this returns.
    let budget_chars = resolved_chunk_budget(&root)?;
    let embedder = ctx.agent.memory_embedder_for(pin).await?;
    let dense =
        crate::embed::document::embed_document_pooled(embedder.as_ref(), content, budget_chars)
            .await?;

    let mut warnings = Vec::new();
    let anchors = match find_semantic_anchors(
        ctx,
        pin,
        project_id,
        &code_id,
        &project_dir,
        // Bounded by the same budget the memory's own vector is segmented with; see the doc
        // comment of `find_semantic_anchors`.
        anchor_query_prefix(content, budget_chars),
        path_anchor_files,
        &config,
    )
    .await
    {
        Ok(anchors) => anchors,
        Err(e) => {
            tracing::warn!("semantic anchor creation failed (non-fatal): {e}");
            warnings.push(format!("semantic anchor creation failed: {e}"));
            Vec::new()
        }
    };

    let store = ctx.agent.semantic_memory_store_for(pin).await?;
    keys.claim()?;
    let now = now_epoch_string();
    let memory = crate::retrieval::memory_payload::SemanticMemory {
        project_id: keys.own,
        bucket: "structured".into(),
        title: topic.to_string(),
        content: content.to_string(),
        anchors,
        created_at: now.clone(),
        updated_at: now,
    };
    store.upsert(&memory, &dense).await?;
    Ok(warnings)
}

/// Remove the point that [`cross_embed_memory`] filed for `topic`: this checkout's own, so a
/// worktree leaves main's in place. An `Err` from any step means that the point can still be there.
/// `Some` warns of a point that stays in the member's own place.
async fn remove_cross_embedded_memory(
    ctx: &ToolContext,
    input: &Value,
    topic: &str,
) -> anyhow::Result<Option<String>> {
    let pin = ctx.workspace_override.as_deref();
    let project_id = input.get("project_id").and_then(Value::as_str);
    let (keys, root) = ctx.agent.checkout_keys_and_dir(pin, project_id).await?;
    let store = ctx.agent.semantic_memory_store_for(pin).await?;
    keys.claim()?;
    // The id derives from (key, bucket, topic), so no lookup is needed.
    let id = crate::retrieval::memory_payload::point_id_for(&keys.own, "structured", topic);
    store.delete(&keys.own, id).await?;

    let two_names = crate::workspace::TwoNames::of(&root, &keys.name);
    // With one name there is another place only when each directory has a store of its own.
    let store_per_directory = matches!(
        crate::retrieval::code_store::VectorBackend::resolve(),
        crate::retrieval::code_store::VectorBackend::SqliteVec
    );
    if two_names.is_none() && !(project_id.is_some() && store_per_directory) {
        return Ok(None);
    }
    let own_name = two_names.as_ref().map_or(&keys.name, |two| &two.name);
    let dir = root.display();
    let (stays, remove) = match ctx
        .agent
        .server_at_holds_topic(&root, own_name, topic)
        .await
    {
        Ok(false) => return Ok(None),
        Ok(true) => (
            format!(
                "a point of '{topic}' stays where a server started in {dir} files it (as \
                 `{own_name}`), so a search from there may still return it"
            ),
            "Remove it",
        ),
        Err(e) => (
            format!(
                "a server started in {dir} files its points as `{own_name}`, and the look for one \
                 of '{topic}' there failed: {e:#}"
            ),
            "If there is one, remove it",
        ),
    };
    // A pinned delete is named only when it finds that project under that name: a locked server
    // drops the pin, and a workspace that is focused on another project answers with that one.
    let same_place = |p: &crate::agent::ActiveProject| {
        let same_root = std::fs::canonicalize(p.root()).ok() == std::fs::canonicalize(&root).ok();
        Ok(same_root && p.project_id() == own_name)
    };
    let pin_finds_it = crate::tools::invocation_context::locked_project_root().is_none()
        && matches!(
            ctx.agent.with_project_at(Some(&root), same_place).await,
            Ok(true)
        );
    let call = if pin_finds_it {
        format!("memory(action=\"delete\", topic=\"{topic}\", workspace=\"{dir}\")")
    } else {
        format!("memory(action=\"delete\", topic=\"{topic}\") in a server started in {dir}")
    };
    let edit = two_names.map_or_else(String::new, |two| format!(". For one name, {}", two.edit()));
    Ok(Some(format!("{stays}. {remove} with {call}{edit}")))
}

/// The keys the semantic store files this call's memories under: those of the project its
/// `project_id` names, else of the focused project.
async fn semantic_keys(
    input: &Value,
    ctx: &ToolContext,
) -> anyhow::Result<crate::memory::checkout::CheckoutKeys> {
    let project_id = input.get("project_id").and_then(Value::as_str);
    ctx.agent
        .checkout_keys(ctx.workspace_override.as_deref(), project_id)
        .await
}

/// The root a multi-step memory call resolves everything against: its own `workspace=` pin,
/// else the session default WORKSPACE root read ONCE here. Without this an unpinned call
/// re-read "the current default" at every step, so a concurrent `activate` between two steps
/// could file project A's row, embedded with B's model, into B's database.
///
/// Pinning the workspace root resolves to the same focused project `None` does. `None` is
/// returned only when no project is active, which every step then refuses as before.
/// Limit: `switch_focus` inside the same workspace still moves the focused project.
/// docs/issues/archive/2026-10-24-a-memory-call-resolves-its-root-three-times-so-a-concurrent-activate-can-split-the-row-from-its-database.md
async fn call_pin(ctx: &ToolContext) -> Option<PathBuf> {
    match &ctx.workspace_override {
        Some(pin) => Some(pin.clone()),
        None => ctx.agent.default_workspace_root().await,
    }
}

/// The anchor query for `content` under `budget_chars`: `content` itself when it fits, otherwise
/// its longest leading slice, after any leading whitespace, of at most `budget_chars` chars.
///
/// The cut falls just after the last whitespace of the window, so a word is not split, unless
/// the window already ends at a word boundary or has no whitespace in its second half (a
/// minified blob, a long path, or a lone early space that would leave a sliver), where it is a
/// hard cut on a char boundary. Leading whitespace is skipped for an over-budget memory so the
/// slice is not blank, which the embedder refuses. A memory made only of whitespace is the one
/// exception: it gives an empty slice, as the old first-segment query did.
/// Never longer than `budget_chars` chars (a budget of 0 is treated as 1).
fn anchor_query_prefix(content: &str, budget_chars: usize) -> &str {
    let budget = budget_chars.max(1);
    if content.chars().count() <= budget {
        return content;
    }
    let body = content.trim_start();
    let Some((window_end, _)) = body.char_indices().nth(budget) else {
        return body;
    };
    if body[window_end..].starts_with(char::is_whitespace) {
        return &body[..window_end];
    }
    let window = &body[..window_end];
    let min_fill = budget.div_ceil(2);
    let cut = window
        .char_indices()
        .enumerate()
        .filter(|&(n, (i, c))| {
            c.is_whitespace() && n + 1 >= min_fill && !window[..i].trim().is_empty()
        })
        .last()
        .map_or(window_end, |(_, (i, c))| i + c.len_utf8());
    &body[..cut]
}

/// Normalize a relative path to forward slashes with empty and `.` components removed.
fn normalize_rel_path(path: &str) -> String {
    path.replace('\\', "/")
        .split('/')
        .filter(|part| !matches!(*part, "" | "."))
        .collect::<Vec<_>>()
        .join("/")
}

/// Rewrite a hit's `file_path` from a workspace-root code index so it is relative to a member at
/// `member_dir` (e.g. `"worker"` or `"crates/foo"`).
///
/// Returns `None` when the hit lies outside `member_dir/` (including a sibling whose name starts
/// with the same bytes, like `worker-old/app.py` for `worker`, or an empty remainder).
fn strip_member_prefix(file_path: &str, member_dir: &str) -> Option<String> {
    let file = normalize_rel_path(file_path);
    if file.is_empty() {
        return None;
    }
    let dir = normalize_rel_path(member_dir);
    if dir.is_empty() {
        return Some(file);
    }
    let rest = file.strip_prefix(&dir)?.strip_prefix('/')?;
    (!rest.is_empty()).then(|| rest.to_string())
}

/// Search the code index for the files a memory's content is about: the semantic anchors.
/// Excludes files already covered by path anchors.
///
/// The caller already holds the memory's vector, but the retrieval stack embeds the anchor
/// query itself, and an embedder refuses an input past its context. So the query is NOT the
/// whole memory: the caller passes [`anchor_query_prefix`], the longest leading slice of the
/// memory that fits the embedder's budget. That slice is the whole content, byte for byte, when it
/// already fits. Sending a long memory whole failed the search (llama.cpp HTTP 500, "input is too
/// large") and filed the memory without anchors.
///
/// The query is a prefix, not the first `segment_for_budget` segment: that function flushes a
/// short heading as a segment of its own before it cuts an over-budget line, so a heading plus
/// one long line gave a query of the heading alone.
///
/// Residual: the reranker (an operator opt-in, `CODESCOUT_RERANK`) receives this same query and
/// it is bounded by the EMBEDDER's budget only. A reranker with a smaller context is not
/// accounted for here; `rerank_or_passthrough` degrades to the vector-query order when the
/// reranker errors, so such a failure costs ranking quality, not the search.
/// docs/issues/archive/2026-11-06-long-memory-semantic-anchor-input-too-large.md
///
/// `project_dir` is the directory of the project that `project_id` names: when a workspace member
/// has no index of its own and the enclosing workspace root has one (belonging to this
/// repository), the anchor search falls back to the root's index narrowed to the member's
/// directory and strips that prefix so stored anchors stay relative to `project_dir`. A direct
/// `workspace=<member root>` pin treats `<member root>` as its own workspace root (matching
/// `search_by_description`), so it does not walk above the pinned root. Otherwise, an index that
/// another repository holds under `project_id` is an error, because its paths are not this
/// project's files.
///
/// Errors are returned to the caller, which files the memory without anchors and reports them.
#[allow(clippy::too_many_arguments)]
async fn find_semantic_anchors(
    ctx: &ToolContext,
    pin: Option<&Path>,
    explicit_project_id: Option<&str>,
    project_id: &str,
    project_dir: &Path,
    query: &str,
    path_anchor_files: &HashSet<String>,
    config: &crate::config::project::MemorySection,
) -> anyhow::Result<Vec<crate::retrieval::memory_payload::MemoryAnchor>> {
    // Code chunk search goes through its own seam. The embedder seam only covers the dense
    // vector path, so until 2026-08-30 this line built a real client from ambient config even
    // in tests that had stubbed the embedder — which is why the memory suite's runtime tracked
    // the developer's local stack (1.16s up, 20.65s wedged, 76 passing either way). When the
    // retrieval stack is offline, search_code errors and the memory is filed without anchors.
    let _ = ctx.agent.require_project_root_for(pin).await?;
    let client = ctx.agent.code_search(Some(project_dir)).await?;
    let scope = crate::tools::semantic::root_index_scope_for(
        ctx,
        client.as_ref(),
        crate::tools::semantic::MemberScopeQuery {
            pin,
            explicit_project_id,
            project_id,
            target_dir: project_dir,
            path: None,
            allow_unindexed_worktree_root: false,
            keep_member_worktree_on_own_index: true,
            resolve_root_client: true,
        },
    )
    .await?;
    let (search_client, search_id, member_prefix) = match scope {
        Some(scope) => (
            scope.root_client.unwrap_or_else(|| client.clone()),
            scope.root_id,
            scope.path,
        ),
        None => {
            if let Some(owner) = client.other_index_owner(project_id, project_dir) {
                anyhow::bail!(crate::retrieval::index_owner::owned_elsewhere(
                    project_id, &owner
                ));
            }
            (client, project_id.to_string(), None)
        }
    };

    let min_sim = config.semantic_anchor_min_similarity;
    let top_n = config.semantic_anchor_top_n;

    // Code chunk search via the retrieval stack. Overfetch so dedupe-by-file
    // has room to pick the best chunk per file.
    let opts = crate::retrieval::search::SearchOpts {
        limit: top_n,
        overfetch: top_n * 4,
        // Cross-encoder reranking gives higher-quality anchor selection than
        // raw RRF. Falls back to RRF score automatically if the reranker is
        // unavailable.
        rerank: true,
        chunks: crate::retrieval::search::Chunks::One(
            crate::retrieval::code_store::ChunkKind::Code,
        ),
        exclude_paths: Vec::new(),
        path: member_prefix.clone(),
        archived: Default::default(),
        // The dedupe below keeps the best chunk of each file itself.
        spread_files: false,
    };
    let hits = search_client.search_code(&search_id, query, opts).await?;

    // Dedupe by file path, keep highest score, apply min_sim + path-anchor exclusions.
    // Prefer rerank_score when the reranker ran; fall back to RRF score otherwise.
    let mut best_per_file: HashMap<String, f32> = HashMap::new();
    for h in &hits {
        let score = h.rerank_score.unwrap_or(h.score);
        if score < min_sim {
            continue;
        }
        let file_path = match member_prefix.as_deref() {
            Some(prefix) => match strip_member_prefix(&h.file_path, prefix) {
                Some(rel) => rel,
                None => continue,
            },
            None => h.file_path.clone(),
        };
        if path_anchor_files.contains(&file_path) {
            continue;
        }
        best_per_file
            .entry(file_path)
            .and_modify(|s| {
                if score > *s {
                    *s = score;
                }
            })
            .or_insert(score);
    }

    let mut anchors: Vec<crate::retrieval::memory_payload::MemoryAnchor> = best_per_file
        .into_keys()
        .map(|path| crate::retrieval::memory_payload::MemoryAnchor { path })
        .collect();
    anchors.sort_by(|a, b| a.path.cmp(&b.path)); // deterministic ordering
    Ok(anchors)
}

/// The directories a `memory` READ should consult, in precedence order.
///
/// A sub-project has two memory stores and always has had, because the two
/// layouts are keyed on different things:
///
/// | resolved by | rooted at | reached when |
/// |---|---|---|
/// | `Workspace::memory_dir_for_project` | `<ws>/.codescout/projects/<id>/memories` | the project is addressed as a member of a workspace |
/// | `MemoryStore::open(project.root)` | `<project>/.codescout/memories` | the project is addressed by absolute path, so it IS the root project |
///
/// The first is a function of the WORKSPACE, the second of the PROJECT — so the
/// same project reached two ways gets two different stores, and each surface saw
/// only one of them. Measured on this machine 2026-08-27: one workspace held 53
/// memories in the project-local layout and none in the workspace layout, another
/// held 42 in the workspace layout and none project-local. Neither is debris, so
/// neither can simply be declared the loser.
///
/// Reads therefore union both; **writes are unchanged** and still target
/// [`Self::primary`] alone. That keeps this a pure read-visibility fix with no
/// migration: no file moves, none is untracked, and no write lands anywhere it
/// would not have landed before.
///
/// For the ROOT project the two paths coincide, `secondary` is `None`, and every
/// method here reduces to the single-directory behaviour byte for byte. That is
/// why a single-project repo never saw this bug and never changes behaviour now.
///
/// See `docs/issues/archive/2026-07-07-memory-tool-hides-project-memories-after-workspace-activate.md`
/// for the id-route half, and
/// `docs/issues/archive/2026-08-27-activate-by-path-bypasses-workspace-memory-resolution.md`
/// for the by-path half this union deliberately does NOT close: a by-path
/// activation builds a STANDALONE workspace rooted at the target, so the parent's
/// per-project tree is not merely unread, it is not loaded at all — there is no
/// second layout there to union.
pub(crate) struct MemoryReadDirs {
    /// The write target — exactly what `resolve_memory_dir` returns.
    pub(crate) primary: std::path::PathBuf,
    /// The other layout's directory for the same project, when it differs.
    pub(crate) secondary: Option<std::path::PathBuf>,
    /// Read-only: the main checkout's twins of the directories above, when this workspace is a
    /// linked git worktree (see [`inherited_memory_dirs`]). Empty everywhere else. A topic found
    /// here is reported as `resolved_from`, and a later write forks it into `primary`.
    pub(crate) inherited: Vec<std::path::PathBuf>,
    /// The root of the project the topic belongs to: the root its code anchors resolve against.
    /// The member's own root for a `project_id`, the focused project's root otherwise.
    pub(crate) root: std::path::PathBuf,
}

impl MemoryReadDirs {
    /// Every directory a read consults, write target first.
    pub(crate) fn all(&self) -> impl Iterator<Item = &std::path::PathBuf> {
        std::iter::once(&self.primary)
            .chain(self.secondary.iter())
            .chain(self.inherited.iter())
    }

    /// Union of topics across both layouts, deduped and sorted.
    ///
    /// Uses `from_dir_readonly` deliberately: `from_dir` would create the
    /// secondary directory on every list, which is the litter this fix must not
    /// introduce while removing an invisibility.
    pub(crate) fn list_union(&self) -> anyhow::Result<Vec<String>> {
        let mut topics = Vec::new();
        for dir in self.all() {
            topics.extend(crate::memory::MemoryStore::from_dir_readonly(dir.clone()).list()?);
        }
        topics.sort();
        topics.dedup();
        Ok(topics)
    }

    /// Read `topic`, write target first. Returns the content and the directory it
    /// came from, so the caller can say so when it was not the write target.
    pub(crate) fn read_first(
        &self,
        topic: &str,
    ) -> anyhow::Result<Option<(String, std::path::PathBuf)>> {
        for dir in self.all() {
            if let Some(content) =
                crate::memory::MemoryStore::from_dir_readonly(dir.clone()).read(topic)?
            {
                return Ok(Some((content, dir.clone())));
            }
        }
        Ok(None)
    }

    /// The first inherited directory (a linked worktree's read-only view of the main checkout)
    /// that holds `topic`, if any. Read-only: it never creates the directory it looks into.
    pub(crate) fn inherited_holder(
        &self,
        topic: &str,
    ) -> anyhow::Result<Option<std::path::PathBuf>> {
        for dir in &self.inherited {
            if crate::memory::MemoryStore::from_dir_readonly(dir.clone())
                .read(topic)?
                .is_some()
            {
                return Ok(Some(dir.clone()));
            }
        }
        Ok(None)
    }

    /// True when the write target itself holds `topic`.
    pub(crate) fn primary_holds(&self, topic: &str) -> anyhow::Result<bool> {
        Ok(
            crate::memory::MemoryStore::from_dir_readonly(self.primary.clone())
                .read(topic)?
                .is_some(),
        )
    }
}

/// The main checkout's twins of `dirs`, when `checkout_root` is a linked git worktree.
///
/// `.codescout/memories/` is git-tracked in some projects and not in others. A worktree
/// is checked out at one commit, so it serves that commit's memories (a snapshot), or none
/// at all when the main checkout never committed them. Each directory under
/// `checkout_root` maps to the same relative path under the main root, and the result is
/// read-only: `MemoryReadDirs` sends every write to `primary`, so a worktree never writes
/// into another checkout. That matches `member_memory_dir`, which keeps a member's memory out of
/// the parent checkout, and gives the librarian's "overlay onto main, fork on first write".
///
/// A submodule is not a linked worktree: `is_linked_worktree` needs a `worktrees` component in
/// the `.git` pointer, which a submodule's `modules/` path lacks. The main root comes from that
/// pointer file, as it does for every other caller of `worktree_main_root`.
///
/// docs/issues/archive/2026-09-24-residual-worktree-memory-resolution-choice.md
fn inherited_memory_dirs(
    checkout_root: &std::path::Path,
    dirs: &[&std::path::PathBuf],
) -> Vec<std::path::PathBuf> {
    use crate::util::path_security::{is_linked_worktree, worktree_main_root};
    if !is_linked_worktree(checkout_root) {
        return Vec::new();
    }
    let Some(main) = worktree_main_root(checkout_root) else {
        return Vec::new();
    };
    let mut twins: Vec<std::path::PathBuf> = Vec::new();
    for dir in dirs {
        let Ok(relative) = dir.strip_prefix(checkout_root) else {
            continue;
        };
        let twin = main.join(relative);
        if dirs.iter().any(|own| **own == twin) || twins.contains(&twin) {
            continue;
        }
        twins.push(twin);
    }
    twins
}

/// Resolve the directories a `memory` tool call reads from.
///
/// If `project_id` is provided, route to the per-project directory via
/// `Workspace::memory_dir_for_project`. Otherwise use the focused project's memory
/// dir. Falls back gracefully when no workspace is loaded.
///
/// **`project` was an undocumented alias and is now a refusal.** It was accepted
/// from 2026-06-09 to 2026-09-02 because the onboarding prompt taught that
/// spelling; the prompt surfaces now say `project_id` everywhere, so the alias had
/// no caller left. Deleting it outright would have re-created the original defect
/// in its harder direction — a scoping param silently dropped, yielding an
/// unscoped result that reads as scoped — so the key is rejected with the correct
/// spelling instead of ignored. The schema advertises one name and the runtime
/// honours exactly that one.
///
/// docs/issues/archive/2026-09-02-activation-banner-names-a-project-param-symbols-does-not-have.md
///
/// `.primary` is the write target; `.secondary` is the other layout's directory
/// for the same project when the two differ. See [`MemoryReadDirs`].
async fn resolve_memory_dirs(input: &Value, ctx: &ToolContext) -> anyhow::Result<MemoryReadDirs> {
    if input.get("project_id").is_none() {
        if let Some(v) = input.get("project").and_then(Value::as_str) {
            return Err(crate::error::RecoverableError::with_hint(
                "`project` is not a parameter of `memory` — the key is `project_id`",
                format!("Re-send with project_id: {v:?}"),
            )
            .into());
        }
    }
    let project_param = input
        .get("project_id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    // A pin that cannot be made resident must FAIL, never fall through to the session
    // default. `ensure_resident`'s error is the only thing that names the cause --
    // `missing field 'project'` for an unparseable config -- and discarding it here is
    // what turned "this pin is unusable" into "answered about a different project,
    // silently". The WRITE half of the same parameter already refuses on the identical
    // config, because it resolves through `with_project_at`, which propagates this
    // error AND refuses a non-resident pin. This is the read half catching up; the two
    // halves of one parameter disagreeing about what an unparseable config means is the
    // filed defect.
    // docs/issues/archive/2026-09-14-a-workspace-pin-to-an-unparseable-config-silently-reads-the-default-project.md
    if let Some(root) = ctx.workspace_override.as_deref() {
        ctx.agent
            .ensure_resident(root.to_path_buf())
            .await
            .map_err(|e| crate::agent::pin_resolution_refusal(root, e))?;
    }
    let inner = ctx.agent.inner.read().await;
    let ws = match ctx.workspace_override.as_deref() {
        Some(root) => {
            let key = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
            // NOT a bare `.get(&key)`: a `None` here falls to the `else` branch below,
            // whose fallback is right for "no pin was requested" and wrong for "the pin
            // did not resolve". One branch reached by two conditions with opposite
            // correct answers, handling only one of them.
            Some(inner.workspaces.get(&key).ok_or_else(|| {
                crate::error::RecoverableError::with_hint(
                    format!("workspace pin {} is not resident", key.display()),
                    "Call workspace(action='activate') for that root, or drop the workspace= \
                     argument to read the active project.",
                )
            })?)
        }
        None => inner.default_workspace(),
    };
    if let Some(ws) = ws {
        // Validate the CALLER-SUPPLIED id, and only that one. `ws.focused` is
        // seeded from `ws.projects` by `Workspace::new` and re-checked by
        // `set_focused`, so it is always a real id; the `ROOT_PROJECT_ID` last
        // resort is deliberately left untouched so the no-argument path stays
        // byte-identical.
        //
        // Without this check an unknown id reached `memory_dir_for_project`,
        // whose lookup miss is indistinguishable from a known non-root project.
        // A typo therefore got its own `projects/<id>/memories` tree, and `read`
        // answered "no memory topics exist yet" with `available_topics: []` for a
        // project that never existed — an empty answer a caller acts on.
        if let Some(id) = project_param.as_deref() {
            if !ws.has_project(id) {
                let mut ids = ws.project_ids();
                ids.sort();
                let hint = if ids.is_empty() {
                    "This workspace has no projects — omit project_id.".to_string()
                } else {
                    format!(
                        "Valid project ids: {}. Omit project_id to use the focused project.",
                        ids.join(", ")
                    )
                };
                return Err(crate::error::RecoverableError::with_hint(
                    format!("No project '{id}'."),
                    hint,
                )
                .into());
            }
        }
        let project_id = project_param
            .or_else(|| ws.focused.clone())
            .unwrap_or_else(|| crate::workspace::ROOT_PROJECT_ID.to_string());
        let primary = ws.memory_dir_for_project(&project_id);
        // The SAME project's other store. `project_root_by_id` is the existing
        // by-id resolver used by `resolve_root`; joining `.codescout/memories`
        // onto it reproduces `MemoryStore::open`'s layout without opening (and
        // therefore without creating) anything.
        //
        // The `filter` is what makes the root project a no-op: its
        // `project_root_by_id` IS `ws.root`, so the computed path equals
        // `primary` and drops out.
        let secondary = ws
            .project_root_by_id(&project_id)
            .ok()
            .map(|root| root.join(".codescout").join("memories"))
            .filter(|dir| dir != &primary);
        let own: Vec<&std::path::PathBuf> =
            std::iter::once(&primary).chain(secondary.iter()).collect();
        let inherited = inherited_memory_dirs(&ws.root, &own);
        let root = ws
            .project_root_by_id(&project_id)
            .unwrap_or_else(|_| ws.root.clone());
        Ok(MemoryReadDirs {
            primary,
            secondary,
            inherited,
            root,
        })
    } else {
        // No workspace — fall back to the active project's memory dir. That store
        // is already `MemoryStore::open(p.root)`, i.e. the project-local layout,
        // so there is no second directory to union in. The sibling `if` above
        // resolves the caller's `workspace=` pin from `ctx.workspace_override`.
        //
        // pin-exempt: no workspace means there is no pin to honour on this path.
        // Guarded by tests/workspace_pin_parity.rs.
        let p = inner.active_project().ok_or_else(|| {
            crate::error::RecoverableError::with_hint(
                "No active project.",
                "Call workspace(action='activate') first.",
            )
        })?;
        let primary = p.memory.dir().to_path_buf();
        let inherited = inherited_memory_dirs(&p.root, &[&primary]);
        let root = p.root.clone();
        Ok(MemoryReadDirs {
            primary,
            secondary: None,
            inherited,
            root,
        })
    }
}

/// The single directory a `memory` WRITE targets.
///
/// Thin wrapper over [`resolve_memory_dirs`] — `.primary` is byte-identical to
/// what this function returned before the read-union fix, so every write, delete
/// and anchor call site keeps its exact previous behaviour.
async fn resolve_memory_dir(
    input: &Value,
    ctx: &ToolContext,
) -> anyhow::Result<std::path::PathBuf> {
    Ok(resolve_memory_dirs(input, ctx).await?.primary)
}

/// The root a topic's code anchors resolve against, for a write, a read and `reviewed` alike:
/// the root of the project the topic is stored under ([`MemoryReadDirs::root`]), so the hash a
/// write seeds is the one a read checks and `reviewed` refreshes. `None` when the store does not
/// resolve, so anchors are skipped.
pub(super) async fn anchor_root_for(
    input: &Value,
    ctx: &ToolContext,
) -> Option<std::path::PathBuf> {
    resolve_memory_dirs(input, ctx).await.ok().map(|d| d.root)
}

/// Union `project_local` with the workspace-layout memory topics for the focused
/// project, for `workspace(action="activate")`'s `memories` array.
///
/// `build_activation_response` reports `p.memory.list()` — the PROJECT-local
/// layout — while `memory(action="list")` resolves through [`MemoryReadDirs`].
/// For a sub-project those are different directories, so the activation response
/// advertised memories that `memory(action="read")` then answered "not found"
/// for, and the caller's next move was to write a second copy. Reporting the
/// union makes the two surfaces agree by construction — it is the same set
/// [`MemoryReadDirs::list_union`] returns for the same project.
///
/// Falls back to `project_local` unchanged when no workspace resolves, so a
/// single-project activation is untouched.
pub(crate) async fn union_with_workspace_memories(
    ctx: &ToolContext,
    project_local: Vec<String>,
) -> Vec<String> {
    let mut topics = project_local;
    // No `project_id`: resolves through `ws.focused`, which activation has
    // already pointed at the project being activated.
    if let Ok(dirs) = resolve_memory_dirs(&json!({}), ctx).await {
        topics.extend(dirs.list_union().unwrap_or_default());
    }
    topics.sort();
    topics.dedup();
    topics
}

/// A memory list in the short form every status surface shows: top-level topics by name, each
/// namespace (`research/…`) by its count, as the SessionStart banner does.
/// `memory(action="list")` names the namespaced topics.
pub(crate) struct MemoryListShort {
    pub(crate) top: Vec<String>,
    pub(crate) namespaces: std::collections::BTreeMap<String, usize>,
}

impl MemoryListShort {
    pub(crate) fn of(names: &[String]) -> Self {
        let mut top = Vec::new();
        let mut namespaces = std::collections::BTreeMap::new();
        for name in names {
            match name.split_once('/') {
                Some((ns, _)) => *namespaces.entry(ns.to_string()).or_insert(0) += 1,
                None => top.push(name.clone()),
            }
        }
        Self { top, namespaces }
    }

    /// `a, b (+ infra/ 2, research/ 50; memory(action="list") names them)`.
    pub(crate) fn line(&self) -> String {
        let mut out = self.top.join(", ");
        if !self.namespaces.is_empty() {
            let more: Vec<String> = self
                .namespaces
                .iter()
                .map(|(ns, n)| format!("{ns}/ {n}"))
                .collect();
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&format!(
                "(+ {}; memory(action=\"list\") names them)",
                more.join(", ")
            ));
        }
        out
    }
}

#[cfg(test)]
mod memory_list_short_tests {
    use super::MemoryListShort;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn namespaced_topics_collapse_to_a_count_per_namespace() {
        let short = MemoryListShort::of(&names(&[
            "architecture",
            "infra/a",
            "research/x",
            "research/y/z",
            "conventions",
        ]));
        assert_eq!(short.top, names(&["architecture", "conventions"]));
        assert_eq!(
            short.line(),
            "architecture, conventions (+ infra/ 1, research/ 2; memory(action=\"list\") names them)"
        );
    }

    #[test]
    fn a_flat_list_renders_as_before() {
        let short = MemoryListShort::of(&names(&["architecture", "conventions"]));
        assert!(short.namespaces.is_empty());
        assert_eq!(short.line(), "architecture, conventions");
    }

    #[test]
    fn only_namespaced_topics_render_without_a_leading_space() {
        let short = MemoryListShort::of(&names(&["research/x"]));
        assert_eq!(
            short.line(),
            "(+ research/ 1; memory(action=\"list\") names them)"
        );
    }
}

/// How many caller-supplied section names a read echoes back under `missing`; the rest are counted
/// under `missing_names_omitted`. Each kept name is clipped to `INPUT_ECHO_CLIP` escaped bytes, so
/// the list is bounded at about 40 x 303 B: wider than the inline limit on purpose, because the
/// arm that carries it is MEASURED and drops it (counted under `missing_omitted`) when it does not
/// fit. The count keeps a usefully long list of short names instead of an unbounded one.
// cap-class: RESULT_CAP memory.missing_names_kept — probed
const MISSING_NAMES_KEPT: usize = 40;

/// The `missing` echo bounded: at most [`MISSING_NAMES_KEPT`] names, each clipped in escaped
/// bytes with a visible marker, and the number of names past the cap.
fn bounded_missing(missing: Vec<String>) -> (Vec<String>, usize) {
    let omitted = missing.len().saturating_sub(MISSING_NAMES_KEPT);
    let kept = missing
        .iter()
        .take(MISSING_NAMES_KEPT)
        .map(|name| crate::tools::read_file::clip_input_echo(name, "section name"))
        .collect();
    (kept, omitted)
}

/// Apply `sections` filtering to memory content and produce the JSON response value.
///
/// - If `sections` is empty, returns `content` unchanged (no filtering).
/// - If filtering is active and nothing matched, returns a `RecoverableError`.
/// - Handles the inline-vs-buffer threshold; uses a `@`-prefixed synthetic path
///   when buffering filtered content so `store_file` does not stat a missing file
///   and evict the entry immediately.
/// - Every arm it can return is MEASURED with every key it carries (`missing`, `extra`), so the
///   response always fits and `call_content` never wraps a `file_id` in a second `@tool_*` handle.
fn apply_sections_filter(
    content: String,
    topic: &str,
    sections: &[String],
    output_buffer: &std::sync::Arc<crate::tools::output_buffer::OutputBuffer>,
    extra: &[(&str, serde_json::Value)],
) -> anyhow::Result<serde_json::Value> {
    let (content, missing) = if sections.is_empty() {
        (content, vec![])
    } else {
        let section_refs: Vec<&str> = sections.iter().map(String::as_str).collect();
        let result = crate::memory::filter::filter_sections(&content, &section_refs);
        if !result.matched {
            let hint = if result.available.is_empty() {
                "this memory has no headings below the title to filter on \
                     (searched levels ##..######) — read it without `sections`"
                    .to_string()
            } else {
                format!("available sections: {}", result.available.join(", "))
            };
            return Err(RecoverableError::with_hint("no sections matched", hint).into());
        }
        (result.content, result.missing)
    };

    // `missing` echoes the caller's own section names, which have no length of their own: bounded
    // in count and, per name, in escaped bytes, before any arm is built from it.
    let total_missing = missing.len();
    let (missing, names_omitted) = bounded_missing(missing);
    // The keys an arm carries beside its payload, applied ONCE, before that arm is measured:
    // `missing` (or, once dropped, its count) and `extra` (`resolved_from`, `write_target`). A key
    // put on after the measure is a key the measure did not see, and `call_content` re-buffers the
    // response it makes too wide under `@tool_*`.
    let with_keys = |mut arm: Value, keep_missing: bool, extra: &[(&str, Value)]| -> Value {
        if keep_missing {
            if !missing.is_empty() {
                arm["missing"] = json!(missing);
            }
            if names_omitted > 0 {
                arm["missing_names_omitted"] = json!(names_omitted);
            }
        } else if total_missing > 0 {
            arm["missing_omitted"] = json!(total_missing);
        }
        for (key, value) in extra {
            arm[*key] = value.clone();
        }
        arm
    };

    // Decide on the response that would be RETURNED, not on the raw text: the content travels
    // JSON-escaped inside `{"content": ...}`, so 5,000 `"` is 5,000 raw bytes and 10,014
    // serialized. A raw gate sent that inline and `call_content` then buffered the whole response a
    // second time under `@tool_*`.
    let inline = with_keys(json!({ "content": &content }), true, extra);
    if crate::tools::response_fits(&inline) {
        return Ok(inline);
    }

    let total_lines = content.lines().count();
    // The names `sections=[...]` accepts, for a view that is the whole topic: the way to one part
    // when the handle is the only other thing the caller holds.
    let names = if sections.is_empty() {
        crate::memory::filter::section_names(&content)
    } else {
        Vec::new()
    };
    // Use a `@`-prefixed synthetic path: store_file sets source_path=None for
    // paths starting with '@', preventing get_with_refresh_flag from stat-ing
    // a non-existent file and immediately evicting the entry. The entry is a
    // snapshot, so the same view read again (same topic, same filtered bytes)
    // gets the same handle back, and another filter of the topic gets its own.
    let synthetic_path = format!("@memory:{topic}:filtered");
    let file_id = output_buffer.store_file(synthetic_path, content);
    // `source_path` is always None for a `@`-prefixed handle (see store_file),
    // so `is_markdown_target` never recognizes this buffer as markdown even
    // though the topic's content usually is — `heading=` addressing silently
    // does nothing here. The hint must name only what the buffer actually
    // supports, or it advertises a capability this handle doesn't have.
    // A view larger than one entry's share of the pool is kept as a marked prefix of it:
    // `total_lines` counts the whole view, and the notice says how many of them the handle holds.
    let output_cut = output_buffer.truncation_notices_in(&file_id);
    let hint = if output_cut.is_empty() {
        format!("use {file_id:?} — start_line/end_line to browse the full content")
    } else {
        format!("use {file_id:?} — start_line/end_line to browse the part the handle kept")
    };
    let mut head = json!({ "file_id": file_id, "total_lines": total_lines, "hint": hint });
    if !output_cut.is_empty() {
        head["output_truncated"] = json!(output_cut);
    }

    // The `file_id` arm is WIDER than the inline candidate it replaces (file_id, total_lines and
    // hint), so it is measured the same way. Measured 2026-10-07 before this: a missing name of
    // 9,950 ASCII bytes made a 10,092 B arm, delivered with a `@file_*` and a `@tool_*` handle.
    // The section list is measured with the arm and goes first when the arm does not fit.
    if !names.is_empty() {
        let mut listed = head.clone();
        listed["sections"] = json!(names);
        let hint = format!(
            "{}; sections=[...] reads one part",
            head["hint"].as_str().unwrap_or_default()
        );
        listed["hint"] = json!(hint);
        let arm = with_keys(listed, true, extra);
        if crate::tools::response_fits(&arm) {
            return Ok(arm);
        }
    }
    let arm = with_keys(head.clone(), true, extra);
    if crate::tools::response_fits(&arm) {
        return Ok(arm);
    }
    // `missing` is the caller's own echo, so it goes first, counted under `missing_omitted`.
    let arm = with_keys(head.clone(), false, extra);
    if crate::tools::response_fits(&arm) {
        return Ok(arm);
    }
    // What is left beside the handle is the two layout paths: each is clipped, with a marker, to an
    // equal share of the room the rest of the arm leaves, so this arm fits whatever their width.
    let blank: Vec<(&str, Value)> = extra.iter().map(|(key, _)| (*key, json!(""))).collect();
    let share =
        crate::tools::response_room(&with_keys(head.clone(), false, &blank)) / extra.len().max(1);
    let clipped: Vec<(&str, Value)> = extra
        .iter()
        .map(|(key, value)| match value.as_str() {
            Some(path) => (
                *key,
                json!(crate::util::text::elide_middle_escaped(
                    path,
                    path.len(),
                    share,
                    key,
                    "the rest of the path is elided"
                )),
            ),
            None => (*key, value.clone()),
        })
        .collect();
    Ok(with_keys(head, false, &clipped))
}

#[async_trait::async_trait]
impl Tool for Memory {
    fn name(&self) -> &str {
        "memory"
    }

    /// `project` is refused by name ("the key is `project_id`"), so the generic note would
    /// only repeat the refusal. `box`, `kind`, `status`, `fields` and `new_title` are the keys
    /// of the box route (`intent.rs`): read, never advertised, so the generic note would say
    /// "not applied" about keys the call used.
    fn accepted_undeclared_params(&self) -> &'static [&'static str] {
        &["project", "box", "kind", "status", "fields", "new_title"]
    }

    fn is_write(&self, input: &Value) -> bool {
        // Dispatched by the `action` field. These mutate the memory store (the section and
        // entry verbs are read-modify-write, so they need the lock as much as `write` does);
        // read and list bypass the write lock. `remember`, `forget` and `refresh_anchors` are
        // not advertised and are still dispatched, so they keep the lock too.
        input
            .get("action")
            .and_then(|v| v.as_str())
            .map(|a| {
                matches!(
                    a,
                    "write"
                        | "delete"
                        | "add"
                        | "edit"
                        | "now"
                        | "close"
                        | "drop"
                        | "reviewed"
                        | "remember"
                        | "forget"
                        | "refresh_anchors"
                )
            })
            .unwrap_or(false)
    }

    fn description(&self) -> &str {
        "Project memory topics: read, list, add, edit or drop a section, write a whole topic, \
         delete, reviewed. Boxes are `codescout box`, not this tool."
    }

    fn long_docs(&self) -> Option<&str> {
        Some(
            "## Two stores\n\
             \n\
             **Memory topics** (`topic`): Markdown files under `.codescout/memories/`, one per \
             path-like key such as `\"architecture/overview\"`. A topic is stable reference \
             knowledge, organised in sections.\n\
             \n\
             **Boxes** are not in this tool's schema: use `codescout box <key> <verb>` in a shell. \
             A `box` argument still works for old callers: lifecycle collections (a folder whose \
             `readme.md` declares `entry_kinds`, `fields` and `statuses`), such as `residuals`. An \
             entry made here is written to the working tree and is not committed. Every box change \
             goes through the `doc` tool, so the box's own checks apply.\n\
             \n\
             Pass exactly one of `topic` and `box`.\n\
             \n\
             ## Actions\n\
             \n\
             - `read`: a topic (`sections` narrows it). With `query` and no `topic` or `box`, \
             searches the memory topics by meaning. With `box` and `query`, searches that box \
             (`limit`, default 5).\n\
             - `list`: the topics; with `box`, the live entries of that box. `not_listed` counts \
             the closed and archived entries left out; `codescout box <key> list --all` in a \
             shell lists them.\n\
             - `add`: topic: appends `content` to the section `subject`, creating the section at \
             the end when it is missing. Box: files a new entry of `kind` titled `subject`, with \
             `content` as its body and `fields` as its declared fields; refused when a live entry \
             has the same title.\n\
             - `edit`: replaces `old_string`, which must occur once, by `new_string` inside the \
             section `subject` (topic) or the entry `subject` (box). In a box, `new_title` and \
             `fields` instead set the entry's title and its declared fields (`null` deletes one); \
             one kind of change per call.\n\
             - `now`: box only. Replaces the `## Now` section of the entry `subject` with \
             `content`, adding it when missing.\n\
             - `close`: box only. Sets the terminal `status` of the entry `subject` and writes \
             `content`, the reason, as its `## Closed` section. An entry that is closed already \
             is refused.\n\
             - `drop`: topic only. Removes the section `subject` with its subsections.\n\
             - `write`: writes a whole topic. It REPLACES the topic, so a write keeping less than \
             half of it is refused unless `force=true`; add or edit change one section.\n\
             - `delete`: removes a topic.\n\
             - `reviewed`: re-hashes a topic's code anchors without changing its text, clearing \
             its staleness: the topic was reviewed and is still accurate. It answers `ok` when no \
             anchored file had changed, and otherwise `rehashed_changed`, the anchored paths it \
             recorded as reviewed, so you can see every file it accepted.\n\
             \n\
             ## Linked worktrees\n\
             \n\
             A linked worktree reads the main checkout's topics under its own. A section verb \
             on a topic only the main checkout holds is refused: a worktree never writes there. \
             A `read` with a `query` searches this worktree's memories and the main checkout's; \
             its own copy of a topic hides main's.\n\
             \n\
             ## Private memories\n\
             \n\
             `private=true` routes a topic to a gitignored store for machine-specific notes.\n\
             \n\
             ## Cross-project\n\
             \n\
             Pass `project_id` in a workspace to target a specific sub-project's memory.",
        )
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["action"],
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["read", "list", "add", "edit", "drop", "write", "delete", "reviewed"],
                    "description": "add/edit/drop: one topic section. write: a whole topic. reviewed: re-hash a topic's anchors."
                },
                "topic": { "type": "string", "description": "Memory topic key, e.g. 'architecture'." },
                "subject": { "type": "string", "description": "Section heading." },
                "content": { "type": "string", "description": "For add, write." },
                "old_string": { "type": "string", "description": "For edit: text occurring once in the section." },
                "new_string": { "type": "string", "description": "For edit." },
                "query": { "type": "string", "description": "For read: search the topics by meaning." },
                "limit": { "type": "integer", "description": "For read with query (default 5)." },
                "sections": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "For read: only these sections (the shallowest heading level below the title)."
                },
                "force": { "type": "boolean", "default": false, "description": "For write: bypass the shrink guard. write REPLACES the whole topic." },
                "private": { "type": "boolean", "default": false, "description": "Use gitignored private store." },
                "include_private": { "type": "boolean", "default": false, "description": "For list: include private topics." },
                "project_id": { "type": "string", "description": "Scope to a workspace project ID. Default: focused project." }
            }
        })
    }

    async fn call(&self, input: Value, ctx: &ToolContext) -> anyhow::Result<Value> {
        // `action` indexes a different enum in every tool that has one, so the shared
        // table has no entry — name this tool's own set. BL-3 Class B.
        let action = super::require_str_param_or_hint(
            &input,
            "action",
            &[],
            "Pass the operation, e.g. action=\"read\". One of: read, list, add, edit, drop, \
             write, delete, reviewed. read with `query` alone searches the topics by meaning.",
        )?;
        // `reviewed` is the `refresh_anchors` arm: one code path under the advertised and the
        // unadvertised name. `read` with a query and no topic or box runs the `recall` arm
        // through `intent::dispatch`, which adds the scope of a zero.
        let verify = action == "reviewed";
        let action = match action {
            "reviewed" => "refresh_anchors",
            other => other,
        };
        if let Some(answer) = intent::dispatch(action, &input, ctx).await {
            return answer;
        }
        match action {
            "write" => {
                let topic = require_topic_param(&input)?;
                let content = super::require_str_param(&input, "content")?;
                let private = parse_bool_param(&input["private"]);
                let force = parse_bool_param(&input["force"]);

                // Write markdown file — route to per-project dir when `project` param given.
                //
                // Both branches go through `memory::guarded::guarded_write`, which the
                // dashboard's `POST /api/memories/{topic}` also calls. The shrink check
                // and the anchor re-stamp used to be assembled inline here, and a second
                // caller was then added with neither — so the composition lives in one
                // function now rather than in each caller's head.
                //
                // The shrink check still runs against the SAME store the write lands in,
                // because `guarded_write` takes the store: the private and project stores
                // are different directories, so one check hoisted above the branch would
                // read the wrong file and could clear a destructive write or block a
                // harmless one.
                let mut warnings: Vec<String> = Vec::new();
                // The project's cap on a shared topic; the private branch below passes none.
                let cap = topic_cap(&input, ctx).await?;

                // Resolved BEFORE the write, because anchors are seeded inside
                // `guarded_write` and it needs the root to resolve them against. A
                // failure here means anchors are skipped, which is what the previous
                // `if let Ok(root)` around the anchor block already did.
                let anchor_root = if private {
                    None
                } else {
                    anchor_root_for(&input, ctx).await
                };

                if private {
                    ctx.agent
                        .with_project_at(ctx.workspace_override.as_deref(), |p| {
                            match crate::memory::guarded::guarded_write(
                                &p.private_memory,
                                None,
                                topic,
                                content,
                                force,
                                None,
                            ) {
                                Ok(_) => Ok(()),
                                Err(crate::memory::guarded::GuardedWriteError::OverCap(r)) => {
                                    Err(cap_error(topic, &r).into())
                                }
                                Err(crate::memory::guarded::GuardedWriteError::Shrink(r)) => {
                                    Err(shrink_guard_error(topic, &r).into())
                                }
                                Err(crate::memory::guarded::GuardedWriteError::Failed(e)) => Err(e),
                            }
                        })
                        .await?;
                } else {
                    let memories_dir = resolve_memory_dir(&input, ctx).await?;
                    let store = crate::memory::MemoryStore::from_dir(memories_dir)?;
                    match crate::memory::guarded::guarded_write(
                        &store,
                        anchor_root.as_deref(),
                        topic,
                        content,
                        force,
                        cap,
                    ) {
                        Ok(w) => warnings.extend(w),
                        Err(crate::memory::guarded::GuardedWriteError::OverCap(r)) => {
                            return Err(cap_error(topic, &r).into())
                        }
                        Err(crate::memory::guarded::GuardedWriteError::Shrink(r)) => {
                            return Err(shrink_guard_error(topic, &r).into())
                        }
                        Err(crate::memory::guarded::GuardedWriteError::Failed(e)) => {
                            return Err(e)
                        }
                    }
                }

                // Remaining side effects are MCP-only (they need `ctx`), so they stay
                // here. Collected non-fatally so the caller has a chance to see them:
                // best-effort indexing is still data loss from the POV of someone who
                // explicitly asked for "memory write".


                // Path anchors are seeded inside `guarded_write` above, beside the file
                // it actually wrote. They used to be re-resolved here after the fact,
                // which is how the store's directory and the sidecar's could disagree.

                // Cross-embed into the semantic store, anchors included, in one embed and one
                // upsert (best-effort, non-fatal)
                if !private {
                    let path_files: HashSet<String> = {
                        if let Some(root) = anchor_root_for(&input, ctx).await {
                            let memories_dir =
                                resolve_memory_dir(&input, ctx).await.unwrap_or_else(|_| {
                                    root.join(".codescout").join("memories")
                                });
                            let sidecar_path =
                                memories_dir.join(format!("{}.anchors.toml", topic));
                            crate::memory::anchors::read_anchor_file(&sidecar_path)
                                .map(|af| af.anchors.into_iter().map(|a| a.path).collect())
                                .unwrap_or_default()
                        } else {
                            HashSet::new()
                        }
                    };
                    match cross_embed_memory(ctx, &input, topic, content, &path_files).await {
                        Ok(w) => warnings.extend(w),
                        Err(e) => {
                            tracing::warn!("cross-embed memory failed (non-fatal): {e}");
                            warnings.push(format!("cross-embed failed: {e}"));
                        }
                    }
                }

                if warnings.is_empty() {
                    Ok(json!("ok"))
                } else {
                    // Legitimate exception to the `json!("ok")` rule for writes:
                    // the caller cannot otherwise know that a best-effort side
                    // effect (semantic indexing, anchor update) silently failed.
                    Ok(json!({
                        "status": "ok",
                        "warnings": warnings,
                    }))
                }
            }
            "read" => {
                let topic = require_topic_param(&input)?;
                let private = parse_bool_param(&input["private"]);
                let sections: Vec<String> = super::optional_array_param(&input, "sections")
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                if private {
                    let buf = std::sync::Arc::clone(&ctx.output_buffer);
                    ctx.agent
                        .with_project_at(ctx.workspace_override.as_deref(), |p| {
                            match p.private_memory.read(topic)? {
                                Some(content) => {
                                    let metadata = crate::memory::metadata::memory(
                                        &p.private_memory.topic_path(topic), &content, None
                                    );
                                    let extra = if metadata.as_object().is_some_and(|m| !m.is_empty()) {
                                        vec![("metadata", metadata)]
                                    } else {
                                        Vec::new()
                                    };
                                    apply_sections_filter(content, topic, &sections, &buf, &extra)
                                }
                                None => Err(topic_not_found_error(
                                    topic,
                                    p.private_memory.list().unwrap_or_default(),
                                    false,
                                )
                                .into()),
                            }
                        })
                        .await
                } else {
                    let dirs = resolve_memory_dirs(&input, ctx).await?;
                    let root = Some(dirs.root.clone());
                    match dirs.read_first(topic)? {
                        Some((content, from)) => {
                            // Resolved from the OTHER layout, not the write target.
                            // Say so: a later `memory(write)` on this topic goes to
                            // `primary`, leaving the file just read untouched and
                            // shadowed by a second copy. That is the one foot-gun
                            // the read-union introduces, so it is reported every
                            // time it is live — and rendered by `format_read_memory`,
                            // which returns `$.content` alone and would otherwise
                            // drop these fields silently. They go INTO the gate that
                            // decides inline-or-buffered, not on after it.
                            let mut extra: Vec<(&str, serde_json::Value)> = if from != dirs.primary {
                                vec![
                                    (
                                        "resolved_from",
                                        json!(crate::util::fs::to_forward_slash(&from)),
                                    ),
                                    (
                                        "write_target",
                                        json!(crate::util::fs::to_forward_slash(
                                            &crate::util::fs::strip_verbatim(&dirs.primary)
                                        )),
                                    ),
                                ]
                            } else {
                                Vec::new()
                            };
                            // A linked worktree read this from the MAIN checkout. Say so by name:
                            // "this project's other memory store" was written for a sub-project's
                            // second layout and does not tell the reader the text may differ from
                            // their own branch's commit.
                            if dirs.inherited.contains(&from) {
                                extra.push(("from_main_checkout", json!(true)));
                            }
                            let store = crate::memory::MemoryStore::from_dir_readonly(from.clone());
                            let anchor_path = crate::memory::anchors::anchor_path_for_topic(&from, topic);
                            let metadata = crate::memory::metadata::memory(
                                &store.topic_path(topic), &content,
                                root.as_deref().map(|root| (root, anchor_path.as_path())),
                            );
                            if metadata.as_object().is_some_and(|m| !m.is_empty()) {
                                extra.push(("metadata", metadata));
                            }
                            apply_sections_filter(
                                content,
                                topic,
                                &sections,
                                &ctx.output_buffer,
                                &extra,
                            )
                        }
                        None => Err(topic_not_found_error(
                            topic,
                            dirs.list_union().unwrap_or_default(),
                            keeps_memories_in_a_box(&dirs.root),
                        )
                        .into()),
                    }
                }
            }
            "list" => {
                let include_private = parse_bool_param(&input["include_private"]);
                let dirs = resolve_memory_dirs(&input, ctx).await?;
                let shared = dirs.list_union()?;
                if include_private {
                    // include_private needs the private store from ActiveProject — use with_project.
                    let private = ctx.agent.with_project_at(ctx.workspace_override.as_deref(), |p| p.private_memory.list()).await?;
                    Ok(json!({ "shared": shared, "private": private }))
                } else {
                    Ok(json!({ "topics": shared }))
                }
            }
            "delete" => {
                let topic = require_topic_param(&input)?;
                let private = parse_bool_param(&input["private"]);

                // Delete markdown file — route to per-project dir when `project` param given.
                // A linked worktree's read-only view of the main checkout, when a copy of the
                // topic still shows through after the worktree's own copy is gone.
                let mut shows_through: Option<std::path::PathBuf> = None;
                // What a second delete would answer while the project's other layout has a copy.
                let mut other_layout: Option<anyhow::Error> = None;
                if private {
                    ctx.agent
                        .with_project_at(ctx.workspace_override.as_deref(), |p| {
                            p.private_memory.delete(topic)?;
                            Ok(())
                        })
                        .await?;
                } else {
                    let dirs = resolve_memory_dirs(&input, ctx).await?;
                    // A topic only the project's other layout holds: answering "ok" would be
                    // false (the file and the listing stay) and the semantic copy below would go.
                    if let Some(refusal) = intent::held_only_by_the_other_layout(&dirs, topic)? {
                        return Err(refusal);
                    }
                    let holder = dirs.inherited_holder(topic)?;
                    if let Some(main_dir) = holder.as_ref() {
                        if !dirs.primary_holds(topic)? {
                            // Answering "ok" here would be false: the topic stays listed. Removing
                            // it would write into another checkout.
                            return Err(crate::error::RecoverableError::with_hint(
                                format!(
                                    "topic '{topic}' is held by the main checkout ({}), not by this worktree",
                                    main_dir.display()
                                ),
                                "A worktree never writes into the main checkout. Delete the topic \
                                 there, or memory(action=\"write\") a replacement here to shadow it.",
                            )
                            .into());
                        }
                    }
                    crate::memory::guarded::guarded_delete(
                        &crate::memory::MemoryStore::from_dir(dirs.primary.clone())?,
                        topic,
                    )?;
                    other_layout = intent::held_only_by_the_other_layout(&dirs, topic)
                        .ok()
                        .flatten();
                    shows_through = holder;
                }

                let repeat_is_refused = shows_through.is_some() || other_layout.is_some();
                let mut warnings: Vec<String> = Vec::new();
                if let Some(copy) = other_layout {
                    warnings.push(format!("a copy stays and is still read: {copy}"));
                }
                if let Some(main_dir) = shows_through {
                    warnings.push(format!(
                        "the main checkout still holds a copy of '{topic}' at {}; reads fall \
                         through to it until it is deleted there",
                        main_dir.display()
                    ));
                }
                // Remove the cross-embedded entry (best-effort, non-fatal: the file is gone).
                if !private {
                    match remove_cross_embedded_memory(ctx, &input, topic).await {
                        Ok(stays) => warnings.extend(stays),
                        Err(e) => {
                            tracing::warn!("removing the index point of '{topic}' failed: {e:#}");
                            let remedy = if repeat_is_refused {
                                "write the topic here again, then delete it again"
                            } else {
                                "repeat this delete"
                            };
                            warnings.push(format!(
                                "the file of '{topic}' is deleted, but removing its semantic index \
                                 point failed, so a search may still return it: {e:#}. When the \
                                 store works, {remedy}"
                            ));
                        }
                    }
                }

                if warnings.is_empty() {
                    Ok(json!("ok"))
                } else {
                    Ok(json!({ "status": "ok", "warnings": warnings }))
                }
            }
            "remember" => {
                let content = super::require_str_param(&input, "content")?;
                let title = input["title"]
                    .as_str()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| extract_title(content));
                let bucket = input["bucket"]
                    .as_str()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "unstructured".to_string());

                let keys = semantic_keys(&input, ctx).await?;

                let dense = ctx
                    .agent
                    .memory_embedder_for(ctx.workspace_override.as_deref())
                    .await
                    .map_err(|e| {
                    embedder_unavailable(e, crate::retrieval::code_store::VectorBackend::resolve())
                })?.embed(content).await?;

                let now = now_epoch_string();
                let memory = crate::retrieval::memory_payload::SemanticMemory {
                    // `CheckoutMemory::remember` sets the key the fact is filed under.
                    project_id: String::new(),
                    bucket: bucket.clone(),
                    title: title.clone(),
                    content: content.to_string(),
                    anchors: Vec::new(),
                    created_at: now.clone(),
                    updated_at: now,
                };
                let store = ctx
                    .agent
                    .checkout_memory(keys, ctx.workspace_override.as_deref())
                    .await?;
                Ok(match store.remember(memory, &dense).await? {
                    Some(main) => json!({
                        "status": "ok",
                        "note": format!(
                            "filed in the main checkout's memory (`{main}`), so it stays when \
                             this worktree is removed"
                        ),
                    }),
                    None => json!("ok"),
                })
            }
            "recall" => {
                let query = super::require_str_param(&input, "query")?;
                let limit = super::optional_u64_param(&input, "limit").unwrap_or(5) as usize;
                let bucket_filter = input["bucket"].as_str();

                let keys = semantic_keys(&input, ctx).await?;

                // Embed via the shared dense-embedder seam so the query vector
                // lives in the same space as the memories collection's stored
                // vectors. Tests can swap the embedder via
                // `Agent::set_memory_embedder_for_test`.
                let query_vec = ctx
                    .agent
                    .memory_embedder_for(ctx.workspace_override.as_deref())
                    .await
                    .map_err(|e| {
                    embedder_unavailable(e, crate::retrieval::code_store::VectorBackend::resolve())
                })?.embed(query).await?;

                let store = ctx
                    .agent
                    .checkout_memory(keys, ctx.workspace_override.as_deref())
                    .await?;
                // Overfetch limit+1 to detect that more memories match than the
                // page shows (silent-cap family — see
                // docs/issues/archive/2026-07-10-silent-cap-missing-overflow-signals-audit.md).
                let mut hits = store.search(&query_vec, limit + 1, bucket_filter).await?;
                let dirs = resolve_memory_dirs(&input, ctx).await.ok();
                let topics = dirs
                    .map(|dirs| crate::memory::MemoryStore::from_dir_readonly(dirs.primary))
                    .and_then(|files| files.list().ok())
                    .unwrap_or_default();
                let split_note = store.split_note(&topics).await.ok().flatten();
                let has_more = hits.len() > limit;
                hits.truncate(limit);

                let guard = super::output::OutputGuard::from_input(&input);
                let items: Vec<serde_json::Value> = hits
                    .iter()
                    .map(|h| {
                        let content = if guard.should_include_body() {
                            h.memory.content.clone()
                        } else {
                            recall_view::snippet(&h.memory.content, query)
                        };
                        json!({
                            "id": h.id.to_string(),
                            "bucket": h.memory.bucket,
                            "title": h.memory.title,
                            "content": content,
                            "similarity": h.score.map(|s| format!("{s:.2}")).unwrap_or_default(),
                            "created_at": recall_view::display_time(&h.memory.created_at),
                        })
                    })
                    .collect();

                let count = items.len();
                let mut out = json!({
                    "results": items,
                    "count": count,
                    "has_more": has_more,
                });
                if has_more {
                    out["more_hint"] =
                        json!("more memories match; raise `limit` or refine `query`");
                }
                if let Some(note) = split_note {
                    out["name_conflict"] = json!(note);
                }
                Ok(out)
            }
            "forget" => {
                let id_str = input["id"].as_str().ok_or_else(|| {
                    crate::error::RecoverableError::with_hint(
                        "Missing required parameter 'id'",
                        "Pass the UUID string id from a memory(action=\"read\", query=...) result",
                    )
                })?;
                let id = uuid::Uuid::parse_str(id_str).map_err(|_| {
                    crate::error::RecoverableError::with_hint(
                        format!("invalid memory id '{id_str}': not a UUID"),
                        "Pass the UUID string id from a memory(action=\"read\", query=...) result, e.g. \"3f2a...\"",
                    )
                })?;

                let keys = semantic_keys(&input, ctx).await?;
                let store = ctx
                    .agent
                    .checkout_memory(keys, ctx.workspace_override.as_deref())
                    .await?;
                store.forget(id).await?;

                Ok(json!("ok"))
            }
            "refresh_anchors" => {
                let topic = require_topic_param(&input)?;
                if verify && parse_bool_param(&input["private"]) {
                    return ctx.agent.with_project_at(ctx.workspace_override.as_deref(), |p| {
                        p.private_memory.review(topic, None)?;
                        Ok(json!("ok"))
                    }).await;
                }
                // The root and the store come from one resolution: a topic of a member is
                // rehashed against the member's root, the one its write anchored against.
                let MemoryReadDirs { primary: memories_dir, root, .. } =
                    resolve_memory_dirs(&input, ctx).await?;

                // Check that the memory topic exists
                let topic_path = memories_dir.join(format!("{}.md", topic));
                if !topic_path.exists() {
                    return Err(RecoverableError::with_hint(
                        format!("topic '{}' not found", topic),
                        "Use memory(action='list') to see available topics",
                    )
                    .into());
                }

                let refreshed = if verify {
                    crate::memory::MemoryStore::from_dir_readonly(memories_dir).review(topic, Some(&root))?
                } else {
                    crate::memory::anchors::refresh_hashes(&root, &memories_dir, topic)?
                };
                if refreshed.dropped_machine_local.is_empty() && refreshed.changed.is_empty() {
                    return Ok(json!("ok"));
                }
                // Silent when there is nothing to say. Two things are worth saying. The anchor
                // set shrank: nothing else would tell the caller why. Some anchored files
                // differed from their stored hash: the call recorded them as reviewed, and a
                // caller who changed one file would otherwise accept the others' drift unseen.
                let mut answer = json!({ "status": "ok" });
                let mut hints: Vec<&str> = Vec::new();
                if !refreshed.dropped_machine_local.is_empty() {
                    answer["dropped_machine_local"] = json!(refreshed.dropped_machine_local);
                    hints.push(
                        "These paths are gitignored, so their hashes could not travel with this \
                         sidecar and made the memory stale by construction. They are no longer \
                         anchored.",
                    );
                }
                if !refreshed.changed.is_empty() {
                    answer["rehashed_changed"] = json!(refreshed.changed);
                    hints.push(
                        "rehashed_changed lists the anchored paths whose file differed from the \
                         stored hash. They are now recorded as reviewed. If you did not check \
                         the memory against each of them, it has not been checked against that \
                         change.",
                    );
                }
                answer["hint"] = json!(hints.join(" "));
                Ok(answer)
            }
            _ => Err(RecoverableError::with_hint(
                format!(
                    "unknown action '{}'. Must be one of: read, list, add, edit, now, close, drop, write, delete, reviewed",
                    action
                ),
                "Pass action: 'read', 'list', 'add', 'edit', 'now', 'close', 'drop', 'write', 'delete', or 'reviewed'",
            )
            .into()),
        }
    }

    fn output_form(&self) -> OutputForm {
        OutputForm::Text
    }

    fn format_compact(&self, result: &Value) -> Option<String> {
        if result["topics"].is_array() || result["shared"].is_array() {
            Some(format_list_memories(result))
        } else if result["content"].is_string() {
            Some(format_read_memory(result))
        } else {
            None
        }
    }

    fn json_path_hint(&self, val: &Value) -> String {
        // `memory(recall)` and `memory(list)` answer with an array under a named key
        // (`results`, `topics`), so a payload with no `content` string falls to the shared
        // default, which names that array. This used to return the constant `$.field`,
        // which exists in no memory payload: a 48-result recall advertised it and
        // following it failed with `path segment 'field' not found`.
        if val["content"].is_string() {
            "$.content".to_string()
        } else {
            crate::tools::default_json_path_hint(val)
        }
    }
}

#[cfg(test)]
mod tests;
