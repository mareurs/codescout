//! Prompt templates for LLM guidance.
//!
//! Templates are stored as markdown files and compiled into the binary
//! via `include_str!`. Dynamic sections are appended at runtime based
//! on project state.

pub mod builders;
pub mod guide_index;
mod retired_names;
pub mod source;
#[cfg(test)]
mod surface_dump;
pub mod withhold;

use std::sync::LazyLock;

/// A guide or prompt file as `build.rs` assembled it: the `@box` segments replaced by their
/// text files and the `@seg` marker lines removed. `assembled!("guides/x.md") -> &'static str`,
/// the path relative to `src/prompts/` and a literal. The code reads only these assembled
/// files, never the source files.
macro_rules! assembled {
    ($path:literal) => {
        include_str!(concat!(env!("OUT_DIR"), "/prompts/", $path))
    };
}
pub(crate) use assembled;

/// Static server instructions — tool reference, workflow patterns, steering rules.
pub const SERVER_INSTRUCTIONS: &str =
    include_str!(concat!(env!("OUT_DIR"), "/server_instructions.md"));

/// The MEASURED client limit for MCP `initialize.instructions`, in **characters**.
///
/// Claude Code cuts the field at exactly 2048 chars (2^11): a live session's delivered
/// prefix ends mid-token at char 2048 of `build_server_instructions(None, &[])`.
///
/// The unit is characters, not bytes: this surface is dense with em-dashes and arrows,
/// so `String::len()` over-counts it.
// cap-class: RESULT_CAP prompts.client_instructions_chars — probed
pub(crate) const CLIENT_INSTRUCTIONS_CHAR_LIMIT: usize = 2048;

/// Characters held back from the measured cliff. The limit was observed on one client
/// build; another may cut a little lower, and a surface that arrives whole everywhere is
/// worth 48 characters.
pub(crate) const CHANNEL_SAFETY_MARGIN: usize = 48;

/// Build the full server instructions string, optionally appending dynamic project
/// status — **guaranteeing** the result fits the client channel.
///
/// The static slice is never sacrificed. Whatever does not fit is taken from the dynamic
/// block, at a line boundary, with the loss named — never a mid-token client cut that
/// silently drops the `get_guide` pointer list, the mechanism by which a model discovers
/// deeper guidance exists.
///
/// `withheld` names the tools this server does not serve (`--only-tool`, `--exclude-tool`): the
/// static slice and the status lines lose each unit that names one ([`withhold::withhold_prose`]).
/// Empty, it changes nothing.
pub fn build_server_instructions(
    project_status: Option<&ProjectStatus>,
    withheld: &[String],
) -> String {
    let mut instructions = withhold::withhold_prose(SERVER_INSTRUCTIONS, withheld);

    if let Some(status) = project_status {
        // Persistent tiers only. The `Substitutable` segments ride the first tool
        // response (`build_status_response_block`), which has no character ceiling —
        // see `persistent_status_segments` for why the split is by what-breaks-if-lost
        // rather than by size.
        let segments = persistent_status_segments(status, withheld);
        instructions.push_str(&fit_dynamic_block(&instructions, &segments));
    }

    instructions
}

/// Drop order for one `## Project Status` segment when the channel cannot carry it all.
///
/// A segment another surface reproduces on demand is cheap to lose, and one only this
/// channel delivers is not. `Ord` follows declaration order, so sorting ascending drops
/// `Substitutable` first.
///
/// BL-37: dropping by priority, not from the tail, keeps `## Custom Instructions` — the
/// user's own text, which sits at the tail — and drops the memories list, which
/// `memory(action="list")` reproduces, first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum StatusPriority {
    /// Reachable on demand elsewhere: `memory(action="list")` for the memory names,
    /// `workspace(action="status")` for the topology, `codescout index --status` for the
    /// index, memory `gotchas` for the Kotlin block.
    Substitutable,
    /// The user wrote it and nothing else surfaces it to the agent.
    UserAuthored,
    /// The generated project map. Dropped after the user's prompt and before any `Anchor`; when
    /// it does not fit the persistent channel it overflows to the response block.
    Map,
    /// Never dropped. Losing the worktree banner sends commits to the wrong branch;
    /// losing the header or the active-project line leaves everything else unattributed.
    Anchor,
}

/// One line-or-block of the `## Project Status` suffix, with what it costs to lose.
///
/// `label` names the segment in the trim note. Naming the loss is the point — an agent
/// told *what* went can ask for it, where "something was trimmed" only tells it to
/// distrust the whole block.
struct StatusSegment {
    text: String,
    label: &'static str,
    priority: StatusPriority,
}

/// The text of the map segment.
fn map_text(map: &str) -> String {
    format!("\n\n{map}\n")
}

/// Render the dynamic suffix as droppable segments. See [`build_project_status_block`]
/// for the concatenated form, which is what the renderer's own tests assert on.
fn build_project_status_segments(status: &ProjectStatus) -> Vec<StatusSegment> {
    let mut segs: Vec<StatusSegment> = Vec::new();

    segs.push(StatusSegment {
        text: String::from("\n\n## Project Status\n\n"),
        label: "header",
        priority: StatusPriority::Anchor,
    });

    // "Active project" wording makes the implicit launch-time activation explicit —
    // agents see at a glance that activation happened without needing a separate tool
    // call signal. Pairs with the worktree line below so the activated root is never
    // ambiguous.
    segs.push(StatusSegment {
        text: format!(
            "- **Active project:** {} at `{}`\n",
            status.name, status.path
        ),
        label: "active project",
        priority: StatusPriority::Anchor,
    });

    if let Some(wt) = &status.worktree {
        let branch = wt.branch.as_deref().unwrap_or("<detached HEAD>");
        let main = wt
            .main_repo
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "<unknown>".to_string());
        // Explicit worktree banner — when present, the agent must NOT assume the
        // activated root is the canonical checkout. Changes here flow into commits,
        // branches, and PRs on the worktree's branch, not the main repo's. Anchor for
        // that reason: it is the one segment whose absence causes a wrong WRITE.
        segs.push(StatusSegment {
            text: format!("- **Worktree:** branch `{branch}` of `{main}`\n"),
            label: "worktree",
            priority: StatusPriority::Anchor,
        });
    }

    if !status.languages.is_empty() {
        segs.push(StatusSegment {
            text: format!("- **Languages:** {}\n", status.languages.join(", ")),
            label: "languages",
            priority: StatusPriority::Substitutable,
        });
    }

    let memories = if !status.memories.is_empty() {
        // The short form the SessionStart banner uses: top-level topics by name, namespaces by
        // count. The tool response this segment rides has no character ceiling, but the dated
        // namespaced notes are most of the list and `memory(action="list")` names them.
        format!(
            "- **Memories:** {}\n",
            crate::tools::memory::MemoryListShort::of(&status.memories).line()
        )
    } else {
        "- **Memories:** None yet — run `codescout onboard` to create project memories\n"
            .to_string()
    };
    segs.push(StatusSegment {
        text: memories,
        label: "memories",
        priority: StatusPriority::Substitutable,
    });

    segs.push(StatusSegment {
        text: if status.has_index {
            "- **Semantic index:** Built — `search_by_description` also needs a working embedder\n".to_string()
        } else {
            "- **Semantic index:** Not built — run `codescout index` to enable `search_by_description`\n"
                .to_string()
        },
        label: "index status",
        priority: StatusPriority::Substitutable,
    });

    segs.push(StatusSegment {
        text: format!("- **`doc` and `librarian`:** {DOOR_RULE}\n"),
        label: "doc door",
        priority: StatusPriority::Substitutable,
    });

    // Workspace topology — inject project table when there are sibling projects.
    if let Some(projects) = &status.workspace {
        if !projects.is_empty() {
            let mut table = String::from("\n## Workspace Projects\n\n");
            table.push_str("| Project | Root | Languages | Depends On |\n");
            table.push_str("|---------|------|-----------|------------|\n");
            for p in projects {
                let langs = if p.languages.is_empty() {
                    "—".to_string()
                } else {
                    p.languages.join(", ")
                };
                let deps = if p.depends_on.is_empty() {
                    "—".to_string()
                } else {
                    p.depends_on.join(", ")
                };
                table.push_str(&format!(
                    "| {} | {} | {} | {} |\n",
                    p.id, p.root, langs, deps
                ));
            }
            table.push_str(
                "\nUse `project_id: \"<id>\"` in `search_by_description` / `memory` to scope to a specific project, or pass an absolute workspace path on a single call to pin it. `symbols` has no project param — scope it with `path`.\n",
            );
            segs.push(StatusSegment {
                text: table,
                label: "workspace table",
                priority: StatusPriority::Substitutable,
            });
        }
    }

    // NO LANGUAGE-SPECIFIC WARNINGS. `languages` is what the repo CONTAINS, not what it is
    // written in, so a language-keyed warning fires on every project that merely holds
    // fixtures of that language.
    //
    // And a warning about a self-announcing error buys nothing at any trigger:
    // `detect_fatal_stderr` (`src/lsp/client.rs`) returns a `RecoverableError` naming the
    // exact condition AND what to do, only when it is true, pinned by
    // `detect_fatal_stderr_flags_kotlin_multi_session`.
    //
    // Pre-loading an explanation of a self-announcing error is the anti-pattern. A language
    // issue that is NOT self-announcing belongs in memory `gotchas` and `get_guide` — pull
    // channels, read when the topic is live — not pushed at every session that happens to
    // contain one file of that language.

    // The map sits above the user's prompt: it drops after the prompt (`StatusPriority::Map` is
    // declared later) and, like the prompt, overflows to the response block when it does not fit.
    if let Some(map) = &status.map {
        segs.push(StatusSegment {
            text: map_text(&map.named),
            label: "map",
            priority: StatusPriority::Map,
        });
    }

    // TRIGGER for `prompts.trim_note_names` (`src/tools/core/cap_probe.rs`): there are two
    // droppable persistent segments, `Map` and `UserAuthored` (every other one is `Anchor` or
    // `Substitutable`, and `fit_dynamic_block` draws `trim_note`'s labels from neither). So
    // `labels.len()` is at most 2, and `MAX_NAMED_DROPS` (3) still cannot bind: the `+N more`
    // branch stays unreachable from `build_server_instructions`. A THIRD DROPPABLE PERSISTENT
    // SEGMENT HERE MAKES THAT CAP LIVE, and makes the probe row citable via
    // `the_trim_note_caps_the_names_it_lists`. That row is Deferred on reachability, not
    // on missing evidence — the test already exists.
    if let Some(prompt) = &status.system_prompt {
        segs.push(StatusSegment {
            text: format!("\n\n## Custom Instructions\n\n{prompt}\n"),
            label: "custom instructions",
            priority: StatusPriority::UserAuthored,
        });
    }

    segs
}

/// The segments that earn a place in the **persistent** channel.
///
/// `server_instructions` rides the MCP `initialize.instructions` field, which the client
/// puts in the system prompt — re-sent on every request, so it survives compaction and
/// context eviction. That persistence is the scarce thing here, not the bytes: the whole
/// channel is 2048 characters and there is no second push-and-persist surface, so what
/// stays is decided by *what breaks if it is lost mid-session*, not by what is useful.
///
/// `Anchor` stays because its absence causes a wrong WRITE — an agent that compacts and
/// then commits must still know it is on a worktree branch, and a response-carried banner
/// cannot help there because the first tool call can itself be the write.
///
/// `UserAuthored` stays because it is the user's own project rules and nothing else
/// surfaces them; losing those to a compaction is worse than losing a memories list. It
/// overflows to the response channel when it does not fit, rather than being dropped. `Map`, the
/// generated project map, stays for the same reason and overflows the same way, after the prompt.
///
/// The names of the map are optional: the segment holds the short map when [`drop_plan`] drops
/// more segments with the named one, so the names never cost any segment its place. When both
/// forms cost the same drops, the named one stays. Both channels read the segments from here, so
/// they never disagree about the form.
fn persistent_status_segments(status: &ProjectStatus, withheld: &[String]) -> Vec<StatusSegment> {
    let static_part = withhold::withhold_prose(SERVER_INSTRUCTIONS, withheld);
    let mut segments: Vec<StatusSegment> = served_status_segments(status, withheld)
        .into_iter()
        .filter(|s| s.priority != StatusPriority::Substitutable)
        .collect();
    let map_at = segments
        .iter()
        .position(|s| s.priority == StatusPriority::Map);
    if let (Some(map), Some(at)) = (&status.map, map_at) {
        let drops = |segments: &[StatusSegment]| {
            drop_plan(&static_part, segments).map_or(0, |(_, labels)| labels.len())
        };
        let with_names = drops(&segments);
        let short = withhold::withhold_prose(&map_text(&map.short), withheld);
        let named = std::mem::replace(&mut segments[at].text, short);
        if with_names <= drops(&segments) {
            segments[at].text = named;
        }
    }
    segments
}

/// [`build_project_status_segments`] cut to the tools the server serves: a segment that codescout
/// wrote loses each unit that names a withheld tool, and goes when no prose is left. The user's own
/// text (`UserAuthored`) is not cut: it is their rule, whatever it names.
fn served_status_segments(status: &ProjectStatus, withheld: &[String]) -> Vec<StatusSegment> {
    let mut segments = build_project_status_segments(status);
    if withheld.is_empty() {
        return segments;
    }
    segments.retain_mut(|s| {
        if s.priority == StatusPriority::UserAuthored {
            return true;
        }
        s.text = withhold::withhold_prose(&s.text, withheld);
        withhold::holds_prose(&s.text)
    });
    segments
}

/// The segments of `## Project Status` that the 2048-character instructions channel could not
/// carry, rendered for the tool-response channel: the `Substitutable` ones, and a `Map` or
/// `UserAuthored` one that did not fit.
///
/// Returns `None` when there is nothing to say. The `Substitutable` segments are those whose own
/// tier definition is *"reachable on demand elsewhere"*, which is exactly the property that
/// makes them safe to deliver in conversation content rather than in the system prompt:
/// if a compaction eats them, the cost is a `memory(action="list")` call, not a wrong
/// write. They are also the first dropped from the persistent channel, so this block is
/// where they arrive. Ephemeral-and-complete beats absent.
///
/// A `Map` or `UserAuthored` segment is here only when it did not fit the persistent channel, and
/// then it is carried whole: the trim note still says it left, and this block is where it went. A
/// segment that fits stays persistent and is NOT repeated here, because the same text in both channels
/// would spend the budget twice.
///
/// No length cap and no fitting: the response channel has no 2048-character ceiling.
///
/// `carried` names the segments, by label, that the response this block rides already holds,
/// such as the `memories` of a `workspace(activate)` answer; those are not repeated. `withheld`
/// names the tools the server does not serve, as for [`build_server_instructions`].
pub fn build_status_response_block(
    status: &ProjectStatus,
    carried: &[&str],
    withheld: &[String],
) -> Option<String> {
    let mut body: String = served_status_segments(status, withheld)
        .iter()
        .filter(|s| s.priority == StatusPriority::Substitutable && !carried.contains(&s.label))
        .map(|s| s.text.as_str())
        .collect();
    for segment in overflowed_segments(status, withheld) {
        body.push_str(&segment.text);
    }
    // First, so it is read before the instructions it is about. It is checked here and not where
    // the segment is cut, because instructions that fit the persistent channel are not in `body`.
    if let Some(note) = status
        .system_prompt
        .as_deref()
        .and_then(retired_names::warning)
    {
        body.insert_str(0, &format!("{note}\n"));
    }
    if body.trim().is_empty() {
        return None;
    }
    // Its own heading rather than a second `## Project Status`: two blocks under one
    // title read as a contradiction when they disagree, and they will disagree — this
    // one is re-rendered per emission while the persistent half is fixed at activation.
    Some(format!("\n## Project Status (details)\n{body}"))
}

/// Render the dynamic `## Project Status` suffix. Split out from
/// [`build_server_instructions`] so its length can be measured and trimmed before it is
/// appended, rather than discovered to be too long by a client that says nothing.
///
/// The concatenation of [`build_project_status_segments`] in display order — i.e. the
/// whole block, before any fitting. The renderer's own tests assert on this; what the
/// channel actually delivers is [`fit_dynamic_block`]'s output.
///
/// Test-only: production renders from segments so the fitting can drop them
/// individually. It stays because three tests assert the RENDERER is correct independently
/// of what the channel can carry — BL-37's standing reproduction — and
/// concatenating segments by hand in each of them would put the same logic in three places.
#[cfg(test)]
fn build_project_status_block(status: &ProjectStatus) -> String {
    build_project_status_segments(status)
        .iter()
        .map(|s| s.text.as_str())
        .collect()
}

/// The room the dynamic status block has in the instructions channel, after the static slice
/// and the safety margin.
fn channel_budget(static_part: &str) -> usize {
    CLIENT_INSTRUCTIONS_CHAR_LIMIT
        .saturating_sub(CHANNEL_SAFETY_MARGIN)
        .saturating_sub(static_part.chars().count())
}

/// Which segments `fit_dynamic_block` drops, and what it names in the trim note: `None` when every
/// segment fits. The first vector marks a dropped segment by its index; the labels are in the order
/// the segments were dropped. Shared with the response channel (`overflowed_segments`), so the two
/// halves cannot disagree about what left the instructions channel.
fn drop_plan(
    static_part: &str,
    segments: &[StatusSegment],
) -> Option<(Vec<bool>, Vec<&'static str>)> {
    let budget = channel_budget(static_part);

    let len = |i: usize| segments[i].text.chars().count();
    let total: usize = (0..segments.len()).map(len).sum();
    if total <= budget {
        return None;
    }

    let mut order: Vec<usize> = (0..segments.len()).collect();
    order.sort_by_key(|&i| (segments[i].priority, std::cmp::Reverse(i)));

    // The note costs room too, and it grows as it names more losses — so it is inside the
    // comparison from the first drop rather than subtracted once up front.
    let mut dropped = vec![false; segments.len()];
    let mut labels: Vec<&'static str> = Vec::new();
    let mut used = total;
    for &i in &order {
        if used + trim_note(&labels).chars().count() <= budget {
            break;
        }
        if segments[i].priority == StatusPriority::Anchor {
            continue;
        }
        dropped[i] = true;
        used -= len(i);
        labels.push(segments[i].label);
    }
    Some((dropped, labels))
}

/// Trim the `## Project Status` segments so `static_part + status` fits the channel,
/// dropping whole segments **by priority** and naming what went.
///
/// The client cuts from the tail at a fixed char count, mid-token, and says nothing — so
/// anything not fitted here vanishes silently. Dropping producer-side is strictly better:
/// the same content goes, but the agent learns that it went, and *which* went.
///
/// BL-37: priority dominates the drop order, so `## Custom Instructions` — the user's own
/// text, at the tail — is not sacrificed before the memories list. Within one priority the
/// LATER segment goes first.
///
/// What is dropped here is not lost: `overflowed_segments` gives it to the response channel.
fn fit_dynamic_block(static_part: &str, segments: &[StatusSegment]) -> String {
    let budget = channel_budget(static_part);

    let Some((dropped, labels)) = drop_plan(static_part, segments) else {
        return segments.iter().map(|s| s.text.as_str()).collect();
    };

    let kept: String = (0..segments.len())
        .filter(|&i| !dropped[i])
        .map(|i| segments[i].text.as_str())
        .collect();
    let note = trim_note(&labels);
    if kept.chars().count() + note.chars().count() <= budget {
        return kept + &note;
    }

    // Every droppable segment is gone and the anchors alone still overflow — a
    // pathological project path, or a static slice grown to the cap. The hard guarantee
    // (the total NEVER exceeds the channel, so the static slice is never sacrificed)
    // outranks segment integrity, so fall back to the pre-BL-37 line cut.
    // `production_render_fits_the_client_channel` is the invariant this branch keeps true.
    const SHORT_NOTE: &str = "- (status trimmed to fit the MCP instructions channel)\n";
    if SHORT_NOTE.chars().count() > budget {
        return String::new();
    }
    let room = budget - SHORT_NOTE.chars().count();
    let mut out = String::new();
    let mut used = 0usize;
    for line in kept.split_inclusive('\n') {
        let n = line.chars().count();
        if used + n > room {
            break;
        }
        out.push_str(line);
        used += n;
    }
    out.push_str(SHORT_NOTE);
    out
}

/// The persistent segments that did not fit the instructions channel and so ride the response
/// channel instead. Only `Map` and `UserAuthored` can be here: `Anchor` is never dropped and `Substitutable`
/// is not persistent. Without this overflow, the user's own project text, when longer than the
/// dynamic budget, would be named in the trim note and never arrive.
fn overflowed_segments(status: &ProjectStatus, withheld: &[String]) -> Vec<StatusSegment> {
    let segments = persistent_status_segments(status, withheld);
    let static_part = withhold::withhold_prose(SERVER_INSTRUCTIONS, withheld);
    match drop_plan(&static_part, &segments) {
        None => Vec::new(),
        Some((dropped, _)) => segments
            .into_iter()
            .zip(dropped)
            .filter_map(|(segment, gone)| gone.then_some(segment))
            .collect(),
    }
}

/// The trim note: keeps the phrase `status trimmed` — two channel invariants assert on
/// it — and adds *what* was lost.
///
/// Naming the loss is the point. An agent told which segment went can ask for it by its
/// own route (`memory(action="list")`, `workspace(action="status")`); "something was
/// trimmed" only tells it to distrust the whole block. Capped, because a note that grows
/// with the losses it reports can consume the budget it is reporting on.
fn trim_note(dropped: &[&'static str]) -> String {
    // cap-class: RESULT_CAP prompts.trim_note_names — probed
    const MAX_NAMED_DROPS: usize = 3;
    if dropped.is_empty() {
        return String::new();
    }
    let named = dropped.len().min(MAX_NAMED_DROPS);
    let mut list = dropped[..named].join(", ");
    if dropped.len() > named {
        list.push_str(&format!(", +{} more", dropped.len() - named));
    }
    format!("- (status trimmed: {list})\n")
}

/// Compiled guide bodies for automatic delivery and public `scribe` help.
///
/// The public tool uses [`PUBLIC_GUIDE_TOPICS`]; the delivery pipeline uses [`topic_body`]
/// to inject the body when a `relevant_guide_topic()` hint fires.
pub const GUIDE_TOPICS: &[&str] = &[
    "librarian",
    "tracker-conventions",
    "progressive-disclosure",
    "workspace-state",
    "symbol-navigation",
    "project-activation-bootstrap",
    "scribe",
    "context-miner",
    "write-answers",
];

/// The topics `get_guide` lists, advertises in its schema and names in its unknown-topic reply.
///
/// A view over [`GUIDE_TOPICS`] (the internal registry the guard, the opener and automatic
/// delivery read) plus `box`, whose body is built at call time and so has no registry entry.
/// The schema, listing and explicit dispatch use this same list.
pub const PUBLIC_GUIDE_TOPICS: &[&str] = &["box", "scribe", "context-miner"];

/// Guide topics reachable **only** by an explicit `get_guide(topic)` call, each with the
/// reason it has no `relevant_guide_topic()` trigger.
///
/// Authoring a guide and wiring its trigger are two separate edits. `src/prompts/README.md`
/// rule 8 tells an author to move content into a guide when `server_instructions` overflows
/// its cap — and a guide with no trigger is closer to *deleted from the agent's view* than
/// *filed*.
///
/// Being on this list is a **decision**, not a default. `every_guide_topic_is_triggered_xor_declared_pull_only`
/// (`src/server.rs`) fails the build for any topic that is neither triggered nor listed
/// here, so the omission cannot pass silently. It also fails on a stale
/// entry — a topic listed here that later gains a trigger — while
/// `pull_only_guide_topics_are_registered_with_real_reasons` fails on one that no longer exists.
pub const PULL_ONLY_GUIDE_TOPICS: &[(&str, &str)] = &[
    (
        "scribe",
        "no tool call marks the moment a finding appears; the companion hook and the fork's brief name the topic",
    ),
    (
        "context-miner",
        "the codescout-companion SubagentStart hook prints it for the context-miner agent; no tool call marks the start of a miner run",
    ),
];

/// Sections and shapes deliberately left unserved, each with its reason.
///
/// `(topic, heading, reason)`. A row waives one of two things, decided by which
/// gate consults it:
///
/// - **Gate 5** (`every_section_of_a_declaring_topic_is_reachable`,
///   `src/prompts/guide_index.rs`) matches on `(topic, heading)` — the section
///   itself is orientation prose that no single call shape owns.
/// - **Gate 2** (`every_observed_shape_of_a_declaring_topic_has_a_section`,
///   `src/server.rs`) matches on `topic` plus [`waiver_reason_names_shape`] — the
///   reason must carry the shape as a whole whitespace-delimited word (surrounding
///   punctuation and backticks ignored), not as a substring of other prose, so a bare
///   `doc` is not "named" by a `doc(action="find")` inside an unrelated reason.
///
/// Either way the reason must exceed 40 characters — a placeholder turns this
/// gate into the silent default it exists to replace (see
/// `PULL_ONLY_GUIDE_TOPICS` above, the convention this mirrors).
pub const SECTION_WAIVERS: &[(&str, &str, &str)] = &[
    (
        "progressive-disclosure",
        "Buffer internals",
        "Unserved by design (bug 7579b32b1cd2362f): paging a handle, the pool limits, \
         truncation and the handle kinds are reference detail that the envelope's own \
         `hint` makes unnecessary on a first overflow. Serving it would put 2 KB on every \
         overflow of every tool. `get_guide` refuses this internal topic.",
    ),
    (
        "progressive-disclosure",
        "Path-relative annotation",
        "Unserved by design (bug 7579b32b1cd2362f): the canonical statement of the \
         path-relative convention, cited by name from a comment in `server.rs` and from \
         `cross-machine-catalog-resume.md`, so the heading must stay. It \
         concerns every tool's response, not one tool's overflow, so no shape serves it; \
         the activation banner states the convention where it matters.",
    ),
    (
        "progressive-disclosure",
        "Anti-patterns",
        "Unserved by design (bug 7579b32b1cd2362f): general misuse notes (passing a \
         handle to a non-codescout reader, copying a big result into an argument) \
         and one `run_command` note on foreground pipe capture. For the handle and the \
         pipe, the response hint and the emitted buffer-reading section already name the \
         corrective action; nothing else carries the note on a big result. The loss is \
         accepted, not absent.",
    ),
    (
        "progressive-disclosure",
        "Reading the stderr of a buffered command: the `.err` suffix",
        "Unserved by design (bug 7579b32b1cd2362f, measured 2026-11-10): an overflowing \
         `run_command` response already prints `--- stderr: N of M bytes shown; all of it: \
         output_id.err ---` where the stderr is cut, so the suffix is taught at the moment \
         it applies. The 37 sessions that used a `.err` handle all had an overflow, so \
         the measure cannot split the section from that marker; the redundancy is shown \
         by mechanism, not by data. `get_guide` refuses this internal topic.",
    ),
    (
        "progressive-disclosure",
        "Background jobs: start, end the turn, read after the wake",
        "Unserved by design (bug 7579b32b1cd2362f, measured 2026-11-10): the start \
         response's own `hint` says to end the turn and the wake message names the \
         read, so the section repeats both. Polling fell to about zero on 2026-10-30 \
         for every session, the day after the wake hook shipped. On the same builds it \
         was 0.5 per 100 background starts without this section and 0.8 with it. \
         `get_guide` refuses this internal topic.",
    ),
    (
        "progressive-disclosure",
        "Background jobs: wake at a time or on a condition",
        "Unserved by design: the start response's own `hint` carries the recipe (`sleep` for a \
         time, `timeout` with `until` for a condition) and the bootstrap names `sleep`. The \
         section holds the reason and the exit codes. `get_guide` refuses this internal topic.",
    ),
    (
        "progressive-disclosure",
        "Background jobs: when no wake arrives, and waiting on another process",
        "Reference detail. The start hint names the completion record, the server-ended wake \
         identifies the expired handle and provides the job PID when known, and the wait-loop \
         refusal explains how to wait on a PID.",
    ),
    (
        "librarian",
        "Common Mistakes",
        "Troubleshooting prose spanning nearly every `doc`/`librarian` shape, not \
         one shape in particular: a `requires:` edge from a single section would \
         deliver it to callers who never hit a mistake, and a `serves:` on the bare \
         tool key (no `.action`) is a wildcard that the `Shape` matcher \
         treats as matching every `doc.*` call — over-broad by construction, the \
         exact failure this gate exists to catch. Also resolves the census shapes \
         librarian.find (an invalid `librarian` action; the caller most likely meant \
         `doc(action=\"find\")`) and \
         doc (the bare tool key: a call observed missing the required `action` field, \
         recorded in the census under the pre-collapse name `artifact`; no `Shape` can \
         match only the no-action form without matching every `doc.*` call too) — \
         both are exactly the class of mistake this table exists to catch.",
    ),
    (
        "librarian",
        "(librarian.merge_worktree)",
        "`librarian.merge_worktree` is not an action: a call gets the unknown-action \
         refusal, which lists the real actions, so no section serves it. The shape stays \
         in the census because it is recorded usage.",
    ),
    (
        "librarian",
        "Opted-in checkout",
        "Orientation prose on the opted-in checkout that no single call shape owns: it \
         spans `update`, `delete`, `augment`, `append_entry` and box writes from a linked \
         worktree. Opt-in refusals name the line to add, and the librarian MCP resource \
         carries the full reference.",
    ),
    (
        "librarian",
        "Tracker Workflow",
        "Undeliverable under section grain right now: reachability would require a \
         `requires:` edge from a declaring section, and that edge would push the \
         6-shape p50 session over the 12,000 B ceiling — the corpus is already at \
         capacity (margin 54 B against this section's 346 B). This is not an \
         editorial call that the section doesn't matter; it is blocked purely by the \
         byte ceiling. The recorded remedy is decomposing § Body Editing Surfaces \
         (see `docs/superpowers/plans/2026-08-27-get-guide-section-grain.md` § Out of \
         scope for Phase 1), which would free enough room to make both orphans \
         reachable without raising the ceiling.",
    ),
    (
        "librarian",
        "Body Editing Surfaces",
        "Undeliverable under section grain right now: reachability would require a \
         `requires:` edge from a declaring section, and that edge would push the \
         6-shape p50 session over the 12,000 B ceiling — the corpus is already at \
         capacity (margin 54 B against this section's 1,456 B). This is not an \
         editorial call that the section doesn't matter; it is blocked purely by the \
         byte ceiling. The recorded remedy is decomposing this very section (see \
         `docs/superpowers/plans/2026-08-27-get-guide-section-grain.md` § Out of \
         scope for Phase 1) into smaller declaring sub-sections, which is the fix \
         that would make it reachable without raising the ceiling.",
    ),
];

/// Whether a `SECTION_WAIVERS` reason names `shape` as a whole word.
///
/// The reason is split on whitespace and each word stripped of surrounding punctuation and
/// backticks (`` `doc.move`, `` is `doc.move`; `doc(action="find")` stays that whole word and
/// is not `doc`). The comparison is equality, not `contains`: a substring test is monotone
/// under widening (any longer string that happens to contain the shape satisfies it), so a
/// bare `doc` shape would read as waived wherever `doc(action="find")` appears in an
/// unrelated reason. docs/conventions/what-green-is-evidence-for.md.
pub fn waiver_reason_names_shape(reason: &str, shape: &str) -> bool {
    reason.split_whitespace().any(|word| {
        word.trim_matches(|c: char| {
            matches!(c, '`' | ',' | ';' | ':' | '.' | '\'' | '"' | '(' | ')')
        }) == shape
    })
}

/// Whether Gate 2 may treat `shape` as waived for `topic`: some `SECTION_WAIVERS` row for the
/// topic carries it as a whole word of its reason.
pub fn shape_is_waived(topic: &str, shape: &str) -> bool {
    SECTION_WAIVERS
        .iter()
        .any(|(t, _, reason)| *t == topic && waiver_reason_names_shape(reason, shape))
}

/// The guide that opens a session.
///
/// Delivered on the first guide-eligible tool call of a session, whatever that
/// call is — see `Tool::call_content` in `src/tools/core/types.rs` — so a session
/// that opens with `symbols`/`grep`/`read_file`, the common case, receives it.
/// On-demand guidance is obeyed as reliably as always-visible guidance once
/// fetched (audit-log A-10); its failure mode is "never fetched", so the trigger,
/// not the text, decides whether it works.
pub const SESSION_OPENING_GUIDE: &str = "project-activation-bootstrap";
/// The short body a SUBAGENT's session opener ships in place of the whole
/// [`SESSION_OPENING_GUIDE`]. It stamps the same session-opener ledger key.
/// docs/superpowers/specs/2026-11-09-subagent-bootstrap-short-variant-design.md
pub static SUBAGENT_OPENING_BODY: LazyLock<String> =
    LazyLock::new(|| assembled!("guides/project-activation-bootstrap-subagent.md").to_string());

/// The session opener's REMINDER body: what a model gets after a server restart, in place of
/// the whole guide. The restart keeps the conversation, so the model still holds the guide;
/// the reminder names the first step and the recon rule.
/// docs/superpowers/specs/2026-11-26-guide-resend-on-restart-design.md
pub static REMINDER_OPENING_BODY: LazyLock<String> =
    LazyLock::new(|| assembled!("guides/project-activation-bootstrap-reminder.md").to_string());

/// Return the Markdown body of a registered auto-delivery topic or `scribe`.
/// The public tool checks its own topic list before calling this function.
/// Keep these cases in sync with [`GUIDE_TOPICS`].
pub fn topic_body(topic: &str) -> Option<&'static str> {
    match topic {
        "librarian" => Some(assembled!("guides/librarian.md")),
        "tracker-conventions" => Some(assembled!("guides/tracker-conventions.md")),
        "progressive-disclosure" => Some(assembled!("guides/progressive-disclosure.md")),
        "workspace-state" => Some(assembled!("guides/workspace-state.md")),
        "symbol-navigation" => Some(assembled!("guides/symbol-navigation.md")),
        "project-activation-bootstrap" => {
            Some(assembled!("guides/project-activation-bootstrap.md"))
        }
        "scribe" => Some(assembled!("guides/scribe.md")),
        "context-miner" => Some(assembled!("guides/context-miner.md")),
        "write-answers" => Some(assembled!("guides/write-answers.md")),
        _ => None,
    }
}

/// The gate condition behind a refusal, for the error families where knowing it
/// is what prevents the next one.
///
/// Not a guide body — a **predicate**. `iron-laws-detail` holds the full text;
/// these are ~150 bytes each and state the rule *and its exceptions*,
/// which is the part a refused caller cannot infer from the refusal itself.
///
/// **Why this exists.** Agents comply with an Iron-Law refusal on the very next
/// call, yet re-offend on the same law later in the session. They are not
/// ignoring the gate — they cannot predict it, because what makes an input
/// refusable lives in `path_security.rs` and no surface exposes it.
/// `iron-laws-detail` does, but `get_guide` refuses it as an internal reference
/// document, and guide injection sits after the `?` in `Tool::call_content`
/// and so cannot ride a refusal at all.
///
/// Delivered once per family per session via [`GuideLedger::notice_once`], which
/// keeps the key out of the topic namespace — a sentinel in `emitted` would
/// only suppress [`SESSION_OPENING_GUIDE`] if it collided with that literal
/// topic string (the opener's trigger is
/// `engines::emitters::emit_session_opener`, `src/engines/emitters.rs`: it
/// fires when that topic is absent from the ledger); `notice_once` avoids that
/// regardless, and
/// also keeps the key out of the persisted stamp shape.
///
/// [`GuideLedger::notice_once`]: crate::tools::guide_ledger::GuideLedger::notice_once
pub fn refusal_predicate(err_family: &str) -> Option<&'static str> {
    Some(match err_family {
        "il3_pipe_to_trimmer" => {
            "IL-3 gate condition: a pipe is refused only when its LEFT side is unbounded AND no capture \
                 can be kept. A pipe, foreground or run_in_background, whose last stage is a terminal filter (grep, egrep, \
                 fgrep, rg, head, tail, sed, awk, cut, wc, sort, uniq, tr) and whose first top-level \
                 pipe is followed by one plain pipeline is run through a capture (kept up to 4 MiB) \
                 and returns \
                 `unfiltered_output`, a handle to the first command's stdout. Still refused, for \
                 example: a last stage that is not a terminal filter, a `;`/`&&`/`||`/newline list, \
                 comment or heredoc after the first pipe, a nested or `|&` pipe, and a buffer ref. \
                 Unbounded producers \
                 are cargo/npm/pnpm/yarn/python/pytest/go/mvn/gradle/rg/fd, recursive grep, and \
                 `find` without -maxdepth. `git` is unbounded ONLY without an output limiter \
                 (-n, --max-count, -3, --show-current, --porcelain/--short, --stat) — `--oneline` is \
                 NOT a limiter, it bounds width rather than line count; single-line plumbing \
                 (rev-parse, patch-id, merge-base, describe) is always bounded, and so is \
                 plumbing bounded by its argument count (check-ignore without --stdin, \
                 cat-file -t/-s/-e) — but `git diff -- <file>` and `git ls-files <path>` are \
                 NOT: one path bounds neither. On the RIGHT, \
                 trimmers (head, tail, grep, sed, awk, sort) count — but `cut`/`tr` are 1:1 on \
                 records and never do, and a stage that COLLAPSES anywhere in the chain (wc, \
                 grep -c, sha256sum, git patch-id) allows the whole pipeline whatever follows it."
        }
        "il3_shell_on_source" => {
            "IL-3 source condition (CODESCOUT_GUARDS=strict): refused when a CONTENT reader \
             (cat/head/tail/sed/awk/less/more) names a source file INSIDE this project. \
             `grep` is exempt — it has its own MCP tool. \
             `wc` is allowed — it returns a count, not content. A path outside the project root \
             is allowed, because `symbols`/`read_file` resolve against the active project and \
             cannot serve it. `acknowledge_risk: true` bypasses."
        }
        _ => return None,
    })
}

/// The shell door for `doc` and `librarian`, which are not MCP tools, naming where the calls it
/// covers are written. One text for the refusal note ([`door_note`]) and the status segment
/// ([`DOOR_RULE`]), so the two never disagree about the command.
macro_rules! door_text {
    ($where:literal) => {
        concat!(
            "`doc` and `librarian` are not MCP tools, so every `doc(action=...)` \
             or `librarian(action=...)` ",
            $where,
            " is the same fields sent through the shell: `codescout call doc '{\"action\": ..., ...}'` \
             (or `codescout call librarian ...`; inline JSON, `@file`, or `-` with a heredoc; \
             `codescout call doc help [<action>]` lists the actions or one action's fields, \
             `codescout call doc --schema` prints the schema)."
        )
    };
}

/// The status line of every project: guides and memories write `doc(action=...)`, and the agent
/// must know the door before its first such call.
pub const DOOR_RULE: &str = door_text!("in a guide or memory");

/// The note a refusal carries when it tells the agent to call `doc(action=…)` or `librarian(action=…)`
/// and neither is an MCP tool: the hint names a tool the agent cannot call, and the only route that
/// works is the shell door. `None` when the refusal does not name either as a call.
///
/// Appended at the one place refusals are assembled (`dispatch_tool_call`), so the guard's hints, the
/// ledger and append-entry refusals and any other text that names `doc(action=` all get it. Not once
/// per session: a refusal is the moment the agent is off its route, and a hint it cannot follow is what
/// trains callers to route around the guard.
/// docs/trackers/codescout-usage-frictions.md U-58
pub fn door_note(refusal_text: &str) -> Option<&'static str> {
    const DOOR_NOTE: &str = door_text!("above");
    (refusal_text.contains("doc(action=") || refusal_text.contains("librarian(action="))
        .then_some(DOOR_NOTE)
}

/// One row in the workspace project table injected into server instructions.
#[derive(Debug)]
pub struct WorkspaceProjectSummary {
    pub id: String,
    pub root: String,
    pub languages: Vec<String>,
    pub depends_on: Vec<String>,
}

/// Worktree context for the active project, when it lives in a git worktree
/// (i.e. `.git` is a *file* pointing at `<main_repo>/.git/worktrees/<name>/`,
/// not a regular `.git/` directory) or in a git submodule
/// (`<main_repo>/.git/modules/<name>/`).
///
/// Used by [`build_server_instructions`] to surface a "Worktree: branch X of
/// /main/repo" line in the Project Status block so the agent knows when it's
/// operating in an isolated worktree vs the main checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeInfo {
    /// Current branch name parsed from the worktree's `HEAD` file. `None` when
    /// HEAD is detached (a raw SHA rather than a `ref: refs/heads/...` line).
    pub branch: Option<String>,
    /// Filesystem path of the main repo this worktree belongs to, or of the
    /// superproject of a submodule: what lies above `.git` in the `gitdir:`
    /// pointer. It is the first half of an index key, not always the checkout that
    /// `root` was made from: for a linked worktree of a submodule it is the
    /// superproject, where `path_security::worktree_main_root` answers `None`.
    pub main_repo: Option<std::path::PathBuf>,
    /// The **git name** — the `<name>` in `gitdir: <main>/.git/worktrees/<name>`.
    /// For a submodule it is the whole path below `.git` (`modules/<name>`, and
    /// `worktrees/<wt>/modules/<name>` in a linked worktree), so no worktree has
    /// the name of a submodule. This is one segment of an index key, so each `/`
    /// in it is `%2F`.
    ///
    /// Git guarantees this is unique per repository, which the worktree's
    /// directory basename is not: `/a/wt` and `/b/wt` of the same repo share a
    /// basename but never share a git name. That distinction is load-bearing
    /// for `crate::retrieval::sync::worktree_ids`, which keys the delta index
    /// on it — two worktrees collapsing onto one delta project id means one
    /// worktree's sync prunes the other's chunks and then serves them from the
    /// wrong branch, classified `Healthy` with no warning.
    pub name: Option<String>,
}

/// The `gitdir:` pointer of the checkout `root`, absolute and with no `.` or `..`. A relative one is
/// read from the real path of `root`: behind a symbolic link, `..` is the parent of its target.
fn resolve_gitdir(root: &std::path::Path, pointer: &std::path::Path) -> std::path::PathBuf {
    use std::path::Component;

    let mut gitdir = match std::fs::canonicalize(root) {
        Ok(real) => crate::util::fs::strip_verbatim(&real).into_owned(),
        Err(_) => root.to_path_buf(),
    };
    for component in pointer.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                gitdir.pop();
            }
            // The root of an absolute pointer replaces what is there.
            other => gitdir.push(other),
        }
    }
    gitdir
}

/// [`WorktreeInfo::main_repo`] and [`WorktreeInfo::name`] as the resolved pointer `gitdir` gives them.
fn main_repo_and_name(gitdir: &std::path::Path) -> (Option<std::path::PathBuf>, Option<String>) {
    let parts: Vec<_> = gitdir.components().collect();
    let words: Vec<_> = parts
        .iter()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect();
    let words: Vec<&str> = words.iter().map(|w| w.as_ref()).collect();
    let last = gitdir.file_name().map(|s| s.to_string_lossy().into_owned());
    // The git folder of the repository. That of a bare one has any name, and only a submodule in one
    // of its worktrees needs it.
    let git_dir = words.iter().rposition(|w| *w == ".git").or_else(|| {
        words
            .windows(3)
            .position(|w| matches!(w, ["worktrees", _, "modules"]))?
            .checked_sub(1)
    });
    let name = match git_dir.map_or(&[][..], |at| &words[at + 1..]) {
        below @ (["modules", _, ..] | ["worktrees", _, "modules", ..]) => below.join("%2F"),
        // `<main_repo>/.git/worktrees/<name>`, and a worktree of a bare repository, which takes the
        // folder above the repository.
        _ => return (gitdir.ancestors().nth(3).map(Into::into), last),
    };
    (git_dir.map(|at| parts[..at].iter().collect()), Some(name))
}

/// Detect whether `root` is a git worktree or a submodule and return basic context if so.
///
/// Returns `None` when:
/// - `<root>/.git` does not exist (not a git repo at all).
/// - `<root>/.git` is a directory (regular checkout — not a worktree).
/// - Reading the `.git` pointer file fails.
///
/// Filesystem-only — no `git` subprocess. `git worktree add` writes a `.git` *file*
/// containing `gitdir: <main repo>/.git/worktrees/<name>`, and `git submodule add` one
/// containing `gitdir: <superproject>/.git/modules/<name>`. A relative pointer (every
/// submodule, and `worktree.useRelativePaths`) is relative to `root`, never to the working
/// directory of the process.
pub fn detect_worktree_info(root: &std::path::Path) -> Option<WorktreeInfo> {
    let dot_git = root.join(".git");
    let meta = std::fs::symlink_metadata(&dot_git).ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    let pointer = crate::util::fs::read_git_pointer(&dot_git)?;
    let gitdir_line = pointer
        .lines()
        .find_map(|l| l.strip_prefix("gitdir:").map(str::trim))?;
    let gitdir = resolve_gitdir(root, std::path::Path::new(gitdir_line));
    let (main_repo, name) = main_repo_and_name(&gitdir);

    // Branch comes from <gitdir>/HEAD: either `ref: refs/heads/<name>` or
    // a raw SHA (detached HEAD).
    let branch = crate::util::fs::read_git_pointer(&gitdir.join("HEAD")).and_then(|s| {
        s.trim()
            .strip_prefix("ref: refs/heads/")
            .map(|b| b.trim().to_string())
    });

    Some(WorktreeInfo {
        branch,
        main_repo,
        name,
    })
}

/// The two renderings of one project map: the same rows, with and without the names in the
/// `N more` row. `persistent_status_segments` chooses between them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectMap {
    /// `crate::map::render`.
    pub named: String,
    /// `crate::map::render_unnamed`.
    pub short: String,
}

/// Dynamic project status used to build server instructions.
#[derive(Debug)]
pub struct ProjectStatus {
    pub name: String,
    pub path: String,
    pub languages: Vec<String>,
    pub memories: Vec<String>,
    pub has_index: bool,
    pub system_prompt: Option<String>,
    /// The project map, a persistent status segment.
    pub map: Option<ProjectMap>,
    /// Other projects in the workspace, if this is a multi-project repo.
    /// None for single-project activations; Some([]) is never emitted.
    pub workspace: Option<Vec<WorkspaceProjectSummary>>,
    /// Git worktree context for the active project. `Some(...)` when the
    /// project root lives in a linked git worktree (a `.git` *file* pointing
    /// at the main repo's worktree dir). Surfaced in server_instructions so
    /// the agent can tell worktree from main-checkout — see
    /// [`detect_worktree_info`].
    pub worktree: Option<WorktreeInfo>,
}

pub(crate) const RAW_ONBOARDING_PROMPT: &str =
    include_str!(concat!(env!("OUT_DIR"), "/onboarding_prompt.md"));

/// Load a prompt template by name.
pub fn load_prompt(name: &str) -> String {
    match name {
        "onboarding_prompt.md" => RAW_ONBOARDING_PROMPT.to_string(),
        other => panic!("unknown prompt: {other}"),
    }
}

/// Context for building the onboarding prompt.
pub struct OnboardingContext<'a> {
    pub languages: &'a [String],
    pub top_level: &'a [String],
    pub key_files: &'a [String],
    pub ci_files: &'a [String],
    pub entry_points: &'a [String],
    pub test_dirs: &'a [String],
    pub index_ready: bool,
    pub index_files: usize,
    pub index_chunks: usize,
    /// Why the probe could not look at the semantic index. Then its state is unknown, not
    /// absent, and `index_ready` says nothing. `None` when the probe got an answer.
    pub index_unchecked: Option<&'a str>,
    pub projects: &'a [crate::workspace::DiscoveredProject],
    pub is_workspace: bool,
}

/// Format the gathered project facts (languages, top-level structure, entry points,
/// test dirs, CI files, key files, semantic index status, and — for workspaces — the
/// discovered projects table). Shared by the single-project onboarding prompt and the
/// workspace synthesis file.
pub(crate) fn format_gathered_project_data(ctx: &OnboardingContext) -> String {
    let workspace_mode = ctx.is_workspace && ctx.projects.len() > 1;
    let mut out = String::new();

    if !ctx.languages.is_empty() {
        out.push_str(&format!(
            "**Detected languages:** {}\n\n",
            ctx.languages.join(", ")
        ));
    }

    if !ctx.top_level.is_empty() {
        out.push_str(&format!(
            "**Top-level structure:**\n```\n{}\n```\n\n",
            ctx.top_level.join("\n")
        ));
    }

    if !ctx.entry_points.is_empty() {
        out.push_str(&format!(
            "**Entry points found:** {}\n\n",
            ctx.entry_points.join(", ")
        ));
    }

    if !ctx.test_dirs.is_empty() {
        out.push_str(&format!(
            "**Test directories:** {}\n\n",
            ctx.test_dirs.join(", ")
        ));
    }

    if !ctx.ci_files.is_empty() {
        out.push_str(&format!(
            "**CI config files:** {}\n\n",
            ctx.ci_files.join(", ")
        ));
    }

    if !ctx.key_files.is_empty() {
        out.push_str(&format!(
            "**Key files to read:**\n{}\n\n",
            ctx.key_files
                .iter()
                .map(|f| format!("- `{f}`"))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }

    if ctx.index_ready {
        out.push_str(&format!(
            "**Semantic index:** built ({} files, {} chunks)\n\n",
            ctx.index_files, ctx.index_chunks
        ));
    } else if let Some(reason) = ctx.index_unchecked {
        // The probe did not look, so "not built" would be a claim about an index it never saw.
        out.push_str(&format!(
            "**Semantic index:** could not be checked ({reason}). Run `codescout index --status` \
             before offering to build one, and offer it only if that reports no index.\n\n"
        ));
    } else {
        // The synthesis step of a workspace reads this after the printed steps built the index.
        out.push_str(
            "**Semantic index:** not built when this was written. If it still is not, \
             run `codescout index` (with `run_in_background=true` on a large repository): \
             `search_by_description` finds nothing without it.\n\n",
        );
    }

    if workspace_mode {
        out.push_str(&format!(
            "**Workspace mode:** {} projects detected\n\n",
            ctx.projects.len()
        ));
        out.push_str("**Discovered projects:**\n\n");
        out.push_str("| Project | Root | Languages | Build |\n");
        out.push_str("|---------|------|-----------|-------|\n");
        for p in ctx.projects {
            out.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                p.id,
                crate::util::fs::to_forward_slash(&p.relative_root),
                p.languages.join(", "),
                p.manifest.as_deref().unwrap_or("-"),
            ));
        }
        out.push('\n');
    }

    out
}

/// Build the single-project onboarding prompt, appending detected project information.
///
/// Multi-project workspaces use the printed steps, per-project prompt files, and
/// synthesis file built by `prompts::builders` (which appends `format_gathered_project_data`).
pub fn build_onboarding_prompt(ctx: &OnboardingContext) -> String {
    let mut prompt = load_prompt("onboarding_prompt.md");
    prompt.push_str("\n\n---\n\n");
    prompt.push_str(&format_gathered_project_data(ctx));
    prompt
}

/// Test-only guard text check: `true` when `text` holds an HTML comment that opens with `@seg`
/// (`<!-- @seg a -->`, and the typos `<!--@seg a-->` and `<!-- @segment a -->`). A `@seg` line is
/// for the author; no text that ships may hold one.
#[cfg(test)]
pub(crate) fn holds_seg_marker(text: &str) -> bool {
    text.match_indices("<!--")
        .any(|(at, opener)| text[at + opener.len()..].trim_start().starts_with("@seg"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_with_project_appends_status() {
        let status = ProjectStatus {
            name: "my-project".into(),
            path: "/home/user/my-project".into(),
            languages: vec!["rust".into(), "python".into()],
            memories: vec!["architecture".into(), "conventions".into()],
            has_index: true,
            map: None,
            system_prompt: None,
            workspace: None,
            worktree: None,
        };
        let result = build_server_instructions(Some(&status), &[]);
        assert!(result.contains("## Project Status"));
        // D: explicit activation banner — "Active project" wording surfaces the
        // implicit launch-time activation so agents don't have to infer it from
        // path stripping in tool output.
        assert!(
            result.contains("**Active project:** my-project at `/home/user/my-project`"),
            "missing Active project banner, got:\n{result}"
        );
        // Without worktree info present, NO worktree line should appear.
        assert!(
            !result.contains("Worktree:"),
            "non-worktree project must not emit a Worktree line, got:\n{result}"
        );

        // THE SPLIT, asserted from both sides. Languages / memories / index are
        // `Substitutable` and ride the tool response, so the persistent channel must
        // NOT carry them — and the response block must. Asserting only the second half
        // would pass with the segments duplicated in both: the same content spending
        // the one persistent budget twice.
        for absent in [
            "rust, python",
            "architecture, conventions",
            "Semantic index",
        ] {
            assert!(
                !result.contains(absent),
                "`{absent}` is Substitutable and must not spend instructions budget, got:\n{result}"
            );
        }
        let block = build_status_response_block(&status, &[], &[]).expect("substitutable block");
        assert!(block.contains("rust, python"), "{block}");
        assert!(block.contains("architecture, conventions"), "{block}");
        assert!(block.contains("Semantic index:** Built"), "{block}");
    }
    /// A complete stored index does not establish that a query embedding can be produced
    /// when the query runs, so the banner must not promise a working `search_by_description`.
    /// (docs/issues/archive/2026-11-10-semantic-ready-banner-unreachable-embedder.md)
    #[test]
    fn built_index_banner_does_not_promise_semantic_search_works() {
        let status = ProjectStatus {
            name: "my-project".into(),
            path: "/home/user/my-project".into(),
            languages: vec!["rust".into()],
            memories: vec![],
            has_index: true,
            map: None,
            system_prompt: None,
            workspace: None,
            worktree: None,
        };
        let block = build_status_response_block(&status, &[], &[]).expect("substitutable block");
        let line = block
            .lines()
            .find(|l| l.contains("Semantic index:"))
            .unwrap_or_else(|| panic!("no `Semantic index:` line in:\n{block}"));
        assert!(line.contains("Built"), "the stored index is built: {line}");
        assert!(
            !line.contains("ready"),
            "a stored index does not make semantic_search ready: {line}"
        );
        assert!(
            line.contains("embedder"),
            "the line must name the embedder as the other prerequisite: {line}"
        );
    }

    /// The onboarding and index nudges are `Substitutable`, so they ride the response
    /// block: an empty project is told what to run.
    #[test]
    fn build_with_no_memories_suggests_onboarding() {
        let status = ProjectStatus {
            name: "new-project".into(),
            path: "/tmp/new".into(),
            languages: vec![],
            memories: vec![],
            has_index: false,
            map: None,
            system_prompt: None,
            workspace: None,
            worktree: None,
        };
        let block =
            build_status_response_block(&status, &[], &[]).expect("nudges are substitutable");
        assert!(block.contains("run `codescout onboard`"), "{block}");
        assert!(block.contains("run `codescout index`"), "{block}");

        // And the anchor still arrives on the persistent channel, so an agent knows which
        // project the nudges are about even after a compaction eats the block.
        let result = build_server_instructions(Some(&status), &[]);
        assert!(
            result.contains("**Active project:** new-project at `/tmp/new`"),
            "{result}"
        );
    }

    /// The response block carries no anchors — they are the persistent channel's job, and
    /// duplicating them would be the same double-spend from the other direction. A separate
    /// test because it is the half a future edit is likelier to break: adding a segment to
    /// `build_project_status_segments` and forgetting its priority silently files it under
    /// whichever variant is declared first, which is `Substitutable`.
    #[test]
    fn the_response_block_carries_no_anchor_or_user_authored_segments() {
        let status = ProjectStatus {
            name: "my-project".into(),
            path: "/home/user/my-project".into(),
            languages: vec!["rust".into()],
            memories: vec!["architecture".into()],
            has_index: true,
            map: None,
            system_prompt: Some("Always run the integration suite.".into()),
            workspace: None,
            worktree: Some(WorktreeInfo {
                branch: Some("feat/x".into()),
                main_repo: Some(std::path::PathBuf::from("/tmp/main")),
                name: Some("x".into()),
            }),
        };
        let block = build_status_response_block(&status, &[], &[]).expect("substitutable block");
        assert!(
            !block.contains("Active project"),
            "the anchor must stay in the persistent channel: {block}"
        );
        assert!(
            !block.contains("Worktree:"),
            "the worktree banner is the one segment whose absence causes a wrong WRITE, and \
             a response-carried copy arrives too late for a first call that IS the write: \
             {block}"
        );
        assert!(
            !block.contains("Custom Instructions"),
            "UserAuthored stays persistent while it fits — the user's own rules are worth \
             more than a memories list when a compaction takes one of them: {block}"
        );

        // The persistent side carries exactly those three.
        let result = build_server_instructions(Some(&status), &[]);
        assert!(result.contains("**Worktree:** branch `feat/x`"), "{result}");
        assert!(result.contains("## Custom Instructions"), "{result}");
    }

    #[test]
    fn onboarding_prompt_contains_key_sections() {
        let prompt = load_prompt("onboarding_prompt.md");
        for heading in [
            "## Memories",
            "## Ask the user",
            "## What the response carries",
            "## Finish",
            "## Gathered Project Data",
        ] {
            assert!(prompt.contains(heading), "missing {heading}");
        }
    }

    /// A model menu names fields of each model option. A field the options JSON does not
    /// have makes the agent print an empty or invented value. Applies to every prompt that
    /// prints a menu (`opt.<field>`); a prompt without one passes.
    #[test]
    fn a_model_menu_names_only_fields_a_model_option_has() {
        let option = crate::hardware::ModelOption {
            target: crate::hardware::OptionTarget::Model {
                model: "local:x".into(),
            },
            label: "x".into(),
            dims: 1,
            context_tokens: 1,
            reason: "r".into(),
            available: true,
            recommended: true,
        };
        let json = serde_json::to_value(&option).unwrap();
        let synthesis =
            builders::build_synthesis_prompt(&[("api".to_string(), vec!["rust".to_string()])]);
        for (name, prompt) in [
            ("onboarding_prompt.md", load_prompt("onboarding_prompt.md")),
            ("workspace synthesis prompt", synthesis),
        ] {
            for part in prompt.split("opt.").skip(1) {
                let field: String = part
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                assert!(
                    json.get(&field).is_some(),
                    "{name} names `opt.{field}`, which a ModelOption does not serialize: {json}"
                );
            }
        }
    }

    /// `workspace(action="activate")` ignores `read_only`: every activation is read-write. A prompt
    /// that orders it tells the subagent a switch exists.
    #[test]
    fn no_onboarding_prompt_orders_a_read_only_switch_on_activate() {
        let sample_project = crate::workspace::DiscoveredProject {
            id: "api".to_string(),
            relative_root: std::path::PathBuf::from("api"),
            languages: vec!["rust".to_string()],
            manifest: Some("Cargo.toml".to_string()),
        };
        let synthesis =
            builders::build_synthesis_prompt(&[("api".to_string(), vec!["rust".to_string()])]);
        let per_project = builders::build_per_project_prompt(&sample_project, &[], None);
        let ws_instructions = builders::build_workspace_instructions(
            &[(
                "api".to_string(),
                ".codescout/tmp/onboarding-project-api.md".to_string(),
            )],
            ".codescout/tmp/onboarding-workspace-synthesis.md",
            true,
            true,
        );
        for (name, text) in [
            ("single-project prompt", load_prompt("onboarding_prompt.md")),
            ("per-project prompt", per_project),
            ("workspace synthesis prompt", synthesis),
            ("workspace instructions", ws_instructions),
        ] {
            assert!(
                !text.contains("read_only=false"),
                "the {name} orders read_only=false on activate, which the tool ignores"
            );
        }
    }

    #[test]
    fn build_onboarding_includes_languages() {
        let result = build_onboarding_prompt(&OnboardingContext {
            languages: &["rust".into(), "python".into()],
            top_level: &["src/".into(), "tests/".into()],
            key_files: &[],
            ci_files: &[],
            entry_points: &[],
            test_dirs: &[],
            index_ready: false,
            index_files: 0,
            index_chunks: 0,
            index_unchecked: None,
            projects: &[],
            is_workspace: false,
        });
        assert!(result.contains("rust, python"));
        assert!(result.contains("src/"));
    }

    #[test]
    fn build_onboarding_handles_empty() {
        let result = build_onboarding_prompt(&OnboardingContext {
            languages: &[],
            top_level: &[],
            key_files: &[],
            ci_files: &[],
            entry_points: &[],
            test_dirs: &[],
            index_ready: false,
            index_files: 0,
            index_chunks: 0,
            index_unchecked: None,
            projects: &[],
            is_workspace: false,
        });
        assert!(result.contains("## Memories"));
        assert!(!result.contains("Detected languages"));
    }

    #[test]
    fn build_onboarding_includes_gathered_context() {
        let result = build_onboarding_prompt(&OnboardingContext {
            languages: &["rust".into(), "python".into()],
            top_level: &["src/".into(), "tests/".into()],
            key_files: &["README.md".into(), "Cargo.toml".into(), "CLAUDE.md".into()],
            ci_files: &[".github/workflows/ci.yml".into()],
            entry_points: &["src/main.rs".into()],
            test_dirs: &["tests".into()],
            index_ready: false,
            index_files: 0,
            index_chunks: 0,
            index_unchecked: None,
            projects: &[],
            is_workspace: false,
        });
        assert!(result.contains("Cargo.toml"));
        assert!(result.contains("ci.yml"));
        assert!(result.contains("src/main.rs"));
        assert!(result.contains("Detected languages"));
    }

    #[test]
    /// BL-9. The renderer's job — emit `## Custom Instructions` after the status lines — is
    /// asserted on the rendered block, not on `build_server_instructions`: the MCP
    /// `instructions` field is capped at 2048 chars and a custom prompt does not fit
    /// alongside the static slice, so asserting there would assert that the trim is broken.
    fn build_with_system_prompt_appends_custom_section() {
        let status = ProjectStatus {
            name: "my-project".into(),
            path: "/tmp/my-project".into(),
            languages: vec![],
            memories: vec![],
            has_index: false,
            map: None,
            system_prompt: Some("Always use pytest.".into()),
            workspace: None,
            worktree: None,
        };
        let block = build_project_status_block(&status);
        assert!(block.contains("## Custom Instructions"));
        assert!(block.contains("Always use pytest."));
        // Custom instructions come after project status.
        let status_pos = block.find("## Project Status").unwrap();
        let custom_pos = block.find("## Custom Instructions").unwrap();
        assert!(custom_pos > status_pos);
    }

    /// BL-37: the user's own text must outlive a memories list that
    /// `memory(action="list")` reproduces on demand. That judgement is a CHANNEL
    /// ASSIGNMENT: `Substitutable` rides the tool response and `UserAuthored` keeps the
    /// persistent channel, so a future edit could quietly reverse it by re-tiering a
    /// segment.
    #[test]
    fn an_overflowing_status_keeps_the_user_s_own_text_over_a_substitutable_list() {
        let status = ProjectStatus {
            name: "my-project".into(),
            path: "/tmp/my-project".into(),
            languages: vec!["rust".into(), "python".into(), "typescript".into()],
            memories: vec![
                "architecture".into(),
                "conventions".into(),
                "development-commands".into(),
                "domain-glossary".into(),
                "gotchas".into(),
                "language-patterns".into(),
                "onboarding".into(),
                "project-overview".into(),
            ],
            has_index: false,
            map: None,
            system_prompt: Some("Always run the integration suite before pushing.".into()),
            workspace: None,
            worktree: None,
        };

        let rendered = build_server_instructions(Some(&status), &[]);
        assert!(
            rendered.contains("Always run the integration suite before pushing."),
            "the user's own instructions hold the persistent channel — it is the only \
             surface that survives a compaction, and nothing else shows them to the agent; \
             got:\n{rendered}"
        );
        assert!(
            !rendered.contains("architecture, conventions"),
            "and the memories list must NOT be there competing for it: \
             `memory(action=\"list\")` reproduces it on demand; got:\n{rendered}"
        );

        let block = build_status_response_block(&status, &[], &[]).expect("substitutable block");
        assert!(
            block.contains("architecture, conventions"),
            "the list is not lost, only re-homed — and it arrives WHOLE here: {block}"
        );
    }

    /// The worktree banner is the segment nothing else supplies, and its absence is not
    /// merely inconvenient: an agent that assumes the activated root is the canonical
    /// checkout commits to the wrong branch. It must outlive everything else in the
    /// persistent channel.
    ///
    /// Only `Map` and `UserAuthored` compete with the anchors, so forcing the trimming path takes
    /// a genuinely large custom prompt; the control below proves the fixture reaches it.
    #[test]
    fn an_overflowing_status_keeps_the_worktree_banner() {
        let status = ProjectStatus {
            name: "my-project".into(),
            path: "/tmp/wt/my-project".into(),
            languages: vec!["rust".into(), "python".into(), "typescript".into()],
            memories: vec!["architecture".into(), "conventions".into()],
            has_index: true,
            map: None,
            system_prompt: Some("Always run the integration suite before pushing. ".repeat(20)),
            workspace: None,
            worktree: Some(WorktreeInfo {
                branch: Some("feat/x".into()),
                main_repo: Some(std::path::PathBuf::from("/tmp/main")),
                name: Some("x".into()),
            }),
        };

        let rendered = build_server_instructions(Some(&status), &[]);
        assert!(
            rendered.contains("trimmed"),
            "the fixture must overflow or this test proves nothing; got:\n{rendered}"
        );
        assert!(
            rendered.contains("**Worktree:**"),
            "a dropped worktree banner sends commits to the wrong branch; got:\n{rendered}"
        );
        assert!(
            rendered.chars().count() <= CLIENT_INSTRUCTIONS_CHAR_LIMIT - CHANNEL_SAFETY_MARGIN,
            "and the hard guarantee still holds under the tiering; got {} chars",
            rendered.chars().count()
        );
    }

    /// `persistent_status_segments` promises that `UserAuthored` overflows to the response
    /// channel when it does not fit. A custom prompt larger than the dynamic budget
    /// (`channel_budget(SERVER_INSTRUCTIONS)`) must arrive, not only be named in the trim note: a project's
    /// `.codescout/system-prompt.md` can hold the only statement of how to call a tool
    /// (friction U-58).
    ///
    /// Asserted from both sides: the text is NOT in the persistent channel (the trim note stays),
    /// and it arrives WHOLE in the response block, once. A fixture that fits is covered by
    /// `the_response_block_carries_no_anchor_or_user_authored_segments`.
    #[test]
    fn a_custom_prompt_that_does_not_fit_the_instructions_channel_arrives_in_the_response_block() {
        let prompt = "Always run the integration suite before pushing. ".repeat(20);
        let status = ProjectStatus {
            name: "my-project".into(),
            path: "/tmp/my-project".into(),
            languages: vec!["rust".into()],
            memories: vec![],
            has_index: true,
            map: None,
            system_prompt: Some(prompt.clone()),
            workspace: None,
            worktree: None,
        };

        let rendered = build_server_instructions(Some(&status), &[]);
        assert!(
            rendered.contains("status trimmed: custom instructions"),
            "the fixture must overflow the persistent channel, or this test proves nothing; \
             got:\n{rendered}"
        );
        assert!(
            !rendered.contains("Always run the integration suite"),
            "a prompt that was dropped must not also sit in the persistent channel; \
             got:\n{rendered}"
        );

        let block = build_status_response_block(&status, &[], &[]).expect("a response block");
        assert!(
            block.contains(prompt.trim_end()),
            "the prompt that left the persistent channel must arrive in the response block, \
             whole: {block}"
        );
        assert_eq!(
            block.matches("Always run the integration suite").count(),
            20,
            "and exactly once, not twice: {block}"
        );
        assert!(block.contains("## Custom Instructions"), "{block}");
    }

    /// A small map in the shape `crate::map::render` returns, for the channel tests.
    const SMALL_MAP: &str = "Project map (read before searching):\n- commands: memory development-commands\n- anything else to record: codescout box add";

    /// Every project gets the shell door in its status, on the first response, and not in the
    /// persistent channel, which it would crowd. The refusal note and the status line share one
    /// text.
    #[test]
    fn the_status_carries_the_doc_door() {
        let status = status_with_map(None, None);
        let block = build_status_response_block(&status, &[], &[]).expect("status block");
        assert!(block.contains(DOOR_RULE), "{block}");
        assert!(
            !build_server_instructions(Some(&status), &[]).contains(DOOR_RULE),
            "the door rides the response block, not the 2048-character channel"
        );

        let note = door_note("call doc(action=\"find\")").expect("a refusal note");
        let tail = |s: &str| {
            s.split_once(" is the same fields")
                .map(|(_, t)| t.to_string())
        };
        assert_eq!(
            tail(note),
            tail(DOOR_RULE),
            "the note and the rule name one command"
        );
        assert!(door_note("no tool is named here").is_none());
    }

    /// A rename here leaves a project's custom instructions behind. The block that serves them
    /// says so first, whether or not they travelled in the instructions channel.
    #[test]
    fn the_response_block_warns_when_the_custom_instructions_name_a_retired_call() {
        for prompt in [
            "Use `read_markdown` for docs.".to_string(),
            format!(
                "{}\nUse `read_markdown` for docs.",
                "A long rule. ".repeat(300)
            ),
        ] {
            let status = status_with_map(None, Some(prompt));
            let block = build_status_response_block(&status, &[], &[]).expect("a response block");
            assert!(
                block.starts_with("\n## Project Status (details)\n⚠ The custom instructions"),
                "{block}"
            );
        }

        let clean = status_with_map(None, Some("Use `read_file` for docs.".into()));
        let block = build_status_response_block(&clean, &[], &[]).expect("a response block");
        assert!(!block.contains('⚠'), "{block}");
    }

    fn status_with_map(map: Option<&str>, prompt: Option<String>) -> ProjectStatus {
        ProjectStatus {
            name: "my-project".into(),
            path: "/tmp/my-project".into(),
            languages: vec!["rust".into()],
            memories: vec![],
            has_index: true,
            map: map.map(|m| ProjectMap {
                named: m.to_string(),
                short: m.to_string(),
            }),
            system_prompt: prompt,
            workspace: None,
            worktree: None,
        }
    }

    /// A server that withholds tools cuts the status lines codescout wrote and keeps the user's
    /// own text whole, whatever it names.
    #[test]
    fn withheld_tools_cut_codescout_status_lines_and_keep_the_users_text() {
        let map = "Project map:\n- commands: memory development-commands\n- bugs: codescout box quality/bugs";
        let mut status = status_with_map(Some(map), Some("Always ask `memory` first.".into()));
        // A namespaced topic makes the memories line name `memory(action="list")`.
        status.memories = vec!["architecture".into(), "research/a".into()];
        let withheld: Vec<String> = ["memory"].map(String::from).to_vec();

        let instructions = build_server_instructions(Some(&status), &withheld);
        assert!(
            instructions.contains("Always ask `memory` first."),
            "{instructions}"
        );
        assert!(
            !instructions.contains("- commands: memory"),
            "{instructions}"
        );
        assert!(
            instructions.contains("- bugs: codescout box quality/bugs"),
            "{instructions}"
        );

        let uncut = build_status_response_block(&status, &[], &[]).expect("a response block");
        assert!(uncut.contains("**Memories:**"), "{uncut}");
        let block = build_status_response_block(&status, &[], &withheld).expect("a response block");
        assert!(!block.contains("**Memories:**"), "{block}");
        assert!(block.contains("**Languages:** rust"), "{block}");
    }

    /// The map is persistent: `persistent_status_segments` keeps it, it sits before the user's
    /// prompt, and it is dropped after the prompt is (declared after `UserAuthored`).
    #[test]
    fn the_map_is_in_the_persistent_segments() {
        let status = status_with_map(Some(SMALL_MAP), Some("Use pytest.".into()));
        let segments = persistent_status_segments(&status, &[]);
        let labels: Vec<&str> = segments.iter().map(|s| s.label).collect();
        let map_at = labels
            .iter()
            .position(|l| *l == "map")
            .expect("a map segment");
        let prompt_at = labels
            .iter()
            .position(|l| *l == "custom instructions")
            .expect("a prompt segment");
        assert!(
            map_at < prompt_at,
            "the map precedes the prompt: {labels:?}"
        );
        assert_eq!(segments[map_at].priority, StatusPriority::Map);
        assert_eq!(segments[map_at].text, format!("\n\n{SMALL_MAP}\n"));
        assert!(StatusPriority::UserAuthored < StatusPriority::Map);
        assert!(StatusPriority::Map < StatusPriority::Anchor);

        let none = status_with_map(None, None);
        assert!(
            !persistent_status_segments(&none, &[])
                .iter()
                .any(|s| s.label == "map"),
            "no map, no segment"
        );
    }

    /// A prompt of 5800 bytes cannot fit the 2048-character channel. It is dropped, the map
    /// is not, and the prompt arrives whole in the response block.
    #[test]
    fn a_5800_byte_prompt_overflows_and_the_map_stays() {
        let prompt = "Always run the integration suite before pushing.\n".repeat(119);
        assert!(prompt.len() >= 5800, "{}", prompt.len());
        let status = status_with_map(Some(SMALL_MAP), Some(prompt.clone()));

        let rendered = build_server_instructions(Some(&status), &[]);
        assert!(rendered.contains(SMALL_MAP), "the map stays: {rendered}");
        assert!(
            rendered.contains("status trimmed: custom instructions"),
            "{rendered}"
        );
        assert!(!rendered.contains("Always run the integration suite"));

        let block = build_status_response_block(&status, &[], &[]).expect("a response block");
        assert!(
            block.contains(prompt.trim_end()),
            "the prompt arrives whole"
        );
        assert!(
            !block.contains("Project map"),
            "the map is not repeated in the response channel: {block}"
        );
    }

    #[test]
    fn a_prompt_that_fits_keeps_both() {
        let status = status_with_map(Some(SMALL_MAP), Some("Use pytest.".into()));
        let rendered = build_server_instructions(Some(&status), &[]);
        assert!(rendered.contains(SMALL_MAP), "{rendered}");
        assert!(rendered.contains("Use pytest."), "{rendered}");
        assert!(!rendered.contains("status trimmed"), "{rendered}");
        let block = build_status_response_block(&status, &[], &[]).expect("memories list");
        assert!(!block.contains("Project map"), "{block}");
        assert!(!block.contains("Use pytest."), "{block}");
    }

    /// A map that does not fit the persistent channel overflows to the response block, like a
    /// prompt does: named in the trim note, carried whole, once.
    #[test]
    fn a_map_that_does_not_fit_overflows_to_the_response_block() {
        let big_map = format!(
            "Project map (read before searching):\n{}",
            "- a row that is long enough to overflow the dynamic budget\n".repeat(60)
        );
        let status = status_with_map(Some(&big_map), None);

        let rendered = build_server_instructions(Some(&status), &[]);
        assert!(
            rendered.contains("status trimmed: map"),
            "the trim note names the map: {rendered}"
        );
        assert!(!rendered.contains("Project map"), "{rendered}");

        let block = build_status_response_block(&status, &[], &[]).expect("a response block");
        assert!(block.contains(big_map.trim_end()), "whole: {block}");
        assert_eq!(block.matches("Project map").count(), 1, "once: {block}");
    }

    /// With a real map and a prompt that has to go, the hard channel guarantee holds.
    #[test]
    fn the_whole_instructions_text_stays_under_2048_characters_with_a_map() {
        for prompt in [
            None,
            Some("Use pytest.".to_string()),
            Some("Always run the integration suite before pushing.\n".repeat(119)),
        ] {
            for map in [SMALL_MAP.to_string(), "- a map row of text\n".repeat(200)] {
                let status = status_with_map(Some(&map), prompt.clone());
                let rendered = build_server_instructions(Some(&status), &[]);
                assert!(
                    rendered.chars().count()
                        <= CLIENT_INSTRUCTIONS_CHAR_LIMIT - CHANNEL_SAFETY_MARGIN,
                    "{} chars",
                    rendered.chars().count()
                );
            }
        }
    }

    /// The two renderings of this repository's shape: 3 named memory rows, 25 more topics, 2
    /// named boxes (the row cap drops frictions), 39 more collections. The three largest of
    /// them carry this repository's real addresses.
    fn realistic_map() -> ProjectMap {
        use crate::map::{BoxRow, MapSources};
        let row = |address: &str, template: Option<&str>, entries: usize| BoxRow {
            address: address.to_string(),
            key: address.rsplit('/').next().unwrap().to_string(),
            template: template.map(str::to_string),
            entries,
        };
        let mut memories: Vec<String> = ["development-commands", "gotchas", "architecture"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        memories.extend((0..25).map(|i| format!("topic-{i}")));
        let mut boxes = vec![
            row("knowledge/adr", Some("adr"), 40),
            row("knowledge/prompt-surface-measurement-session-log", None, 10),
        ];
        boxes.extend((0..36).map(|i| row(&format!("misc/c{i}"), None, 1)));
        boxes.push(row("quality/bugs", None, 50));
        boxes.push(row("quality/frictions", None, 30));
        boxes.push(row("runtime/residuals", None, 20));
        let sources = MapSources {
            memories,
            boxes,
            entry_points: None,
        };
        let map = ProjectMap {
            named: crate::map::render(&sources),
            short: crate::map::render_unnamed(&sources),
        };
        assert!(map.named.contains("25 more topics"), "{}", map.named);
        assert!(
            map.named.contains(
                "- 39 more: quality/frictions, runtime/residuals, \
                 knowledge/prompt-surface-measurement-session-log (codescout box)"
            ),
            "{}",
            map.named
        );
        assert!(
            map.short.contains("- 39 more collections: codescout box"),
            "{}",
            map.short
        );
        map
    }

    /// A status of this repository carrying `map` beside a prompt too large for the channel.
    fn realistic_status(map: &ProjectMap, path: &str, main_repo: Option<&str>) -> ProjectStatus {
        let mut status = status_with_map(None, Some("y".repeat(5832)));
        status.map = Some(map.clone());
        status.name = "codescout".into();
        status.path = path.into();
        status.worktree = main_repo.map(worktree_of);
        status
    }

    fn worktree_of(path: &str) -> WorktreeInfo {
        WorktreeInfo {
            branch: Some("feat/onboarding-generated-map".into()),
            main_repo: Some(std::path::PathBuf::from(path)),
            name: Some("onboarding-map".into()),
        }
    }

    /// The load-bearing case: a realistic map beside the 5,832-byte prompt, in the main checkout.
    /// The prompt moves to the response block; the named map stays persistent; the text fits.
    #[test]
    fn a_realistic_map_stays_persistent_when_a_5832_byte_prompt_overflows() {
        let map = realistic_map();
        let status = realistic_status(&map, "/home/marius/work/claude/codescout", None);

        let rendered = build_server_instructions(Some(&status), &[]);
        assert!(rendered.contains(&map.named), "named: {rendered}");
        assert!(
            rendered.contains("status trimmed: custom instructions"),
            "{rendered}"
        );
        assert!(
            rendered.chars().count() <= CLIENT_INSTRUCTIONS_CHAR_LIMIT - CHANNEL_SAFETY_MARGIN,
            "{} chars",
            rendered.chars().count()
        );
        let block = build_status_response_block(&status, &[], &[]).expect("a response block");
        assert!(
            block.contains(&"y".repeat(5832)),
            "the prompt arrives whole"
        );
        assert!(!block.contains("Project map"), "{block}");
    }

    /// Beside the worktree banner the map is persistent: named where it fits, and without its
    /// names where long paths leave no room for them.
    #[test]
    fn beside_a_worktree_banner_the_map_stays_persistent_named_only_where_it_fits() {
        let map = realistic_map();
        // The long path is found, not fixed: the first path length at which the named map no
        // longer fits beside the banner. A fixed length would pass only for one static slice
        // size, and every edit of the static slice would move it.
        let long_path = (1..=40)
            .map(|n| {
                format!(
                    "/home/someone/.cache/cc-tmp/claude-1000/-home-someone-work-claude-codescout/{}/scratchpad/absent-wt",
                    "f25ed590-cec2-4d5a-a86d-56f3158f5172/".repeat(n)
                )
            })
            .find(|p| {
                let status = realistic_status(&map, p, Some("/home/someone/work/claude/codescout"));
                !build_server_instructions(Some(&status), &[]).contains(&map.named)
            })
            .expect("some path is long enough to drop the names");
        for (path, main, named) in [
            (
                "/home/marius/work/claude/codescout/.worktrees/onboarding-map".to_string(),
                "/home/marius/work/claude/codescout",
                true,
            ),
            (long_path, "/home/someone/work/claude/codescout", false),
        ] {
            let status = realistic_status(&map, &path, Some(main));
            let rendered = build_server_instructions(Some(&status), &[]);
            let (kept, other) = if named {
                (&map.named, &map.short)
            } else {
                (&map.short, &map.named)
            };
            assert!(rendered.contains("**Worktree:**"), "{rendered}");
            assert!(rendered.contains(kept), "{path}: {rendered}");
            assert!(!rendered.contains(other), "{path}: {rendered}");
            assert!(
                rendered.chars().count() <= CLIENT_INSTRUCTIONS_CHAR_LIMIT - CHANNEL_SAFETY_MARGIN,
                "{} chars",
                rendered.chars().count()
            );
            let block = build_status_response_block(&status, &[], &[]).expect("a response block");
            assert!(!block.contains("Project map"), "{block}");
        }
    }

    /// The names cost no other segment its place: a prompt that fits beside the short map and
    /// not beside the named one stays persistent, and the map goes without its names.
    #[test]
    fn a_prompt_that_fits_beside_the_short_map_is_not_pushed_out_by_the_names() {
        let map = realistic_map();
        let mut status = realistic_status(&map, "/home/marius/work/claude/codescout", None);
        status.system_prompt = Some(String::new());
        let empty: usize = persistent_status_segments(&status, &[])
            .iter()
            .filter(|s| s.priority != StatusPriority::Map)
            .map(|s| s.text.chars().count())
            .sum();
        // The largest prompt that fits beside the short map.
        let room =
            channel_budget(SERVER_INSTRUCTIONS) - empty - map_text(&map.short).chars().count();
        let prompt = "z".repeat(room);
        status.system_prompt = Some(prompt.clone());

        let rendered = build_server_instructions(Some(&status), &[]);
        assert!(rendered.contains(&prompt), "the prompt stays: {rendered}");
        assert!(rendered.contains(&map.short), "short: {rendered}");
        assert!(!rendered.contains("status trimmed"), "{rendered}");
        let block = build_status_response_block(&status, &[], &[]);
        assert!(
            !block.is_some_and(|b| b.contains("Project map") || b.contains(&prompt)),
            "nothing overflows"
        );
    }

    /// At every path length the two channels agree: the map is in exactly one of them, once,
    /// named while it fits, then short, then carried named in the response block.
    #[test]
    fn at_every_path_length_the_map_is_in_exactly_one_channel_once() {
        let map = realistic_map();
        let mut seen = Vec::new();
        for len in 1..600 {
            let status = realistic_status(&map, &"p".repeat(len), None);
            let rendered = build_server_instructions(Some(&status), &[]);
            let block = build_status_response_block(&status, &[], &[]).expect("a response block");
            let count =
                rendered.matches("Project map").count() + block.matches("Project map").count();
            assert_eq!(count, 1, "path length {len}: {rendered}\n{block}");
            let form = if rendered.contains(&map.named) {
                "named"
            } else if rendered.contains(&map.short) {
                "short"
            } else {
                assert!(block.contains(&map.named), "path length {len}: {block}");
                "response"
            };
            if seen.last() != Some(&form) {
                seen.push(form);
            }
        }
        assert_eq!(seen, ["named", "short", "response"]);
    }

    /// The degraded path: a map larger than what is left after the anchors, the trim note and the
    /// static slice does not fit; it overflows whole to the response block and the note names it.
    #[test]
    fn a_map_larger_than_the_remaining_budget_overflows_whole_and_the_note_names_it() {
        let bare = status_with_map(None, None);
        let anchors: usize = build_project_status_segments(&bare)
            .iter()
            .filter(|s| s.priority == StatusPriority::Anchor)
            .map(|s| s.text.chars().count())
            .sum();
        let note = trim_note(&["map"]).chars().count();
        let room = channel_budget(SERVER_INSTRUCTIONS) - anchors - note;
        // One line more than the room that is left.
        let map = format!("Project map (read before searching):\n{}", "m".repeat(room));
        assert!(map.chars().count() + 2 > room);
        let status = status_with_map(Some(&map), None);

        let rendered = build_server_instructions(Some(&status), &[]);
        assert!(
            rendered.contains("status trimmed: map"),
            "the note names the map: {rendered}"
        );
        assert!(!rendered.contains("Project map"), "{rendered}");
        assert!(rendered.chars().count() <= CLIENT_INSTRUCTIONS_CHAR_LIMIT - CHANNEL_SAFETY_MARGIN);
        let block = build_status_response_block(&status, &[], &[]).expect("a response block");
        assert!(block.contains(&map), "whole: {block}");
        assert_eq!(block.matches("Project map").count(), 1);
    }

    /// U-58: a refusal that says `doc(action="get", …)` names a tool the agent cannot call. The note
    /// says what the same words are through the shell.
    #[test]
    fn a_refusal_that_names_doc_gets_the_door_note() {
        let refusal = r#"Use artifact tools instead: • Read: doc(action="get", id="x")"#;
        let note = door_note(refusal).expect("a note");
        assert!(note.contains("codescout call doc"), "{note}");
        assert!(
            note.contains("--schema"),
            "the note says where the fields are listed: {note}"
        );
        assert!(
            note.contains("codescout call doc help"),
            "the note names the help form that lists the actions and an action's fields: {note}"
        );
        assert!(note.contains("not MCP tools"), "{note}");
    }

    #[test]
    fn a_refusal_that_does_not_name_doc_gets_no_door_note() {
        for refusal in [
            "IL-3 gate condition: a pipe is refused",
            "the word doc alone, and a doc( with no action",
            "documentation for doc is elsewhere",
        ] {
            assert_eq!(door_note(refusal), None, "{refusal}");
        }
    }

    /// A trim that says only "something went" tells the agent to distrust the whole block.
    /// One that names the segment tells it which route to take instead. The naming is the
    /// difference between a warning and an instruction.
    ///
    /// Being told what you lost is second best to not losing it: the `Substitutable`
    /// segments arrive whole on the response channel, and the companion assertion below
    /// checks that.
    #[test]
    fn a_trim_names_what_it_dropped() {
        let status = ProjectStatus {
            name: "my-project".into(),
            path: "/tmp/my-project".into(),
            languages: vec!["rust".into(), "kotlin".into()],
            memories: (0..30).map(|i| format!("memory-topic-{i}")).collect(),
            has_index: true,
            map: None,
            // A droppable segment of the persistent channel (no map here), sized to force it.
            system_prompt: Some("Always run the integration suite before pushing. ".repeat(20)),
            workspace: None,
            worktree: None,
        };

        let rendered = build_server_instructions(Some(&status), &[]);
        assert!(
            rendered.contains("status trimmed: "),
            "the note must name the losses, not just announce one; got:\n{rendered}"
        );
        assert!(
            rendered.contains("custom instructions"),
            "with the substitutable tier re-homed, custom instructions is the only segment \
             a trim can still take — and the agent has no other route to it, so being told \
             is the whole remedy; got:\n{rendered}"
        );

        // The `Substitutable` segments are delivered in full on the response channel,
        // not dropped.
        let block = build_status_response_block(&status, &[], &[]).expect("substitutable block");
        assert!(
            block.contains("kotlin"),
            "the substitutable segments (here the `kotlin` language) must ARRIVE, not be \
             named in a trim note: {block}"
        );
        assert!(
            !block.contains("trimmed"),
            "and the response channel has no cap, so nothing there is trimmed: {block}"
        );
    }

    /// The note competes with the content it reports on, so its size is a budget
    /// decision rather than a wording preference. Pinned with REALISTIC labels, because
    /// the sibling bound uses one-character names, under which a 116-char note fits.
    ///
    /// It pins the note's cost only, not an eviction the note causes (R-102).
    #[test]
    fn the_trim_note_stays_small_next_to_the_budget_it_reports_on() {
        // Realistic labels, at realistic length.
        let note = trim_note(&[
            "kotlin known issues",
            "workspace table",
            "index status",
            "memories",
        ]);
        assert!(
            note.contains("kotlin known issues, workspace table, index status, +1 more"),
            "got: {note}"
        );

        // The dynamic budget is `channel_budget(SERVER_INSTRUCTIONS)`: the 2048-char limit, less
        // the safety margin, less the static slice. A status line runs 40–85, so a note past ~90 spends a line's worth of room on
        // bookkeeping. A wording like "status trimmed to fit the MCP instructions
        // channel: …" measures 116 here, and is what this bound refuses.
        assert!(
            note.chars().count() <= 90,
            "the note costs {} chars of the dynamic budget, a status line's worth of \
             bookkeeping: {note}",
            note.chars().count()
        );
    }

    /// The note grows with the losses it reports, so an uncapped one can consume the
    /// budget it exists to explain. Three names carry the signal; a count carries the rest.
    #[test]
    fn the_trim_note_caps_the_names_it_lists() {
        let none = trim_note(&[]);
        assert!(none.is_empty(), "no drops, no note");

        let two = trim_note(&["memories", "languages"]);
        assert!(two.contains("memories, languages"));
        assert!(
            !two.contains("more"),
            "two names fit without a count: {two}"
        );

        let five = trim_note(&["a", "b", "c", "d", "e"]);
        assert!(five.contains("a, b, c, +2 more"), "got: {five}");
        assert!(
            five.chars().count() < 90,
            "the note must stay small next to the dynamic budget it reports on: {five}"
        );
    }

    #[test]
    fn build_without_system_prompt_has_no_custom_section() {
        let status = ProjectStatus {
            name: "my-project".into(),
            path: "/tmp/my-project".into(),
            languages: vec![],
            memories: vec![],
            has_index: false,
            map: None,
            system_prompt: None,
            workspace: None,
            worktree: None,
        };
        let result = build_server_instructions(Some(&status), &[]);
        assert!(!result.contains("## Custom Instructions"));
    }

    #[test]
    fn build_with_workspace_appends_project_table() {
        let status = ProjectStatus {
            name: "edproj-backend".into(),
            path: "/workspace/edproj-backend".into(),
            languages: vec!["kotlin".into()],
            memories: vec![],
            has_index: false,
            map: None,
            system_prompt: None,
            workspace: Some(vec![
                WorkspaceProjectSummary {
                    id: "edproj-backend".into(),
                    root: ".".into(),
                    languages: vec!["kotlin".into()],
                    depends_on: vec![],
                },
                WorkspaceProjectSummary {
                    id: "mcp-server".into(),
                    root: "mcp-server/".into(),
                    languages: vec!["typescript".into()],
                    depends_on: vec![],
                },
                WorkspaceProjectSummary {
                    id: "python-services".into(),
                    root: "python-services/".into(),
                    languages: vec!["python".into()],
                    depends_on: vec!["mcp-server".into()],
                },
            ]),
            worktree: None,
        };
        // Asserted on the RENDERER, not on `build_server_instructions`: a workspace
        // table cannot fit the 2048-char MCP instructions channel alongside the static
        // slice, so the shipped surface trims it with a note (BL-9). Testing the whole
        // render here would be asserting that the trim is broken.
        let block = build_project_status_block(&status);
        assert!(block.contains("## Workspace Projects"));
        assert!(block.contains("mcp-server"));
        assert!(block.contains("python-services"));
        assert!(block.contains("python-services/"));
        // depends_on rendered for python-services
        assert!(block.contains("mcp-server"));
        // Scoping hint names only params the tools actually advertise. `symbols`
        // advertises no `project` param and silently ignores one, so a substring check
        // that both spellings satisfy (`contains("project: \"<id>\"")`) is not enough.
        assert!(block.contains("project_id: \"<id>\""));
        assert!(
            !block.contains("` in `symbols`"),
            "`symbols` advertises no project param — naming one here sends agents a param \
                 that is silently ignored: {block}"
        );
    }

    #[test]
    fn build_with_single_project_no_workspace_table() {
        // workspace: None → no table emitted even if the field is absent
        let status = ProjectStatus {
            name: "solo".into(),
            path: "/solo".into(),
            languages: vec!["rust".into()],
            memories: vec![],
            has_index: false,
            map: None,
            system_prompt: None,
            workspace: None,
            worktree: None,
        };
        let result = build_server_instructions(Some(&status), &[]);
        assert!(!result.contains("## Workspace Projects"));
    }

    #[test]
    fn build_onboarding_shows_index_built() {
        let result = build_onboarding_prompt(&OnboardingContext {
            languages: &["rust".into()],
            top_level: &[],
            key_files: &[],
            ci_files: &[],
            entry_points: &[],
            test_dirs: &[],
            index_ready: true,
            index_files: 42,
            index_chunks: 350,
            index_unchecked: None,
            projects: &[],
            is_workspace: false,
        });
        assert!(result.contains("Semantic index:** built (42 files, 350 chunks)"));
        // The data line states the stored fact; it never calls a stored index ready, because
        // stored chunks say nothing about the embedder answering a query.
        assert!(!result.contains("Semantic index is ready"), "{result}");
    }

    #[test]
    fn build_onboarding_shows_index_not_built() {
        let result = build_onboarding_prompt(&OnboardingContext {
            languages: &["rust".into()],
            top_level: &[],
            key_files: &[],
            ci_files: &[],
            entry_points: &[],
            test_dirs: &[],
            index_ready: false,
            index_files: 0,
            index_chunks: 0,
            index_unchecked: None,
            projects: &[],
            is_workspace: false,
        });
        assert!(result.contains("Semantic index:** not built"));
        assert!(
            result.contains("run `codescout index`"),
            "the line names the command that builds it: {result}"
        );
    }
    /// A probe that could not look (no retrieval client, a failed statistics call) knows nothing
    /// about the index, so the prompt must not say "not built": the agent then offers to build an
    /// index that may exist. The line names why the check failed and routes to `codescout index --status`.
    /// BUG docs/issues/archive/2026-11-11-onboarding-probe-failure-is-reported-as-index-not-built.md
    #[test]
    fn build_onboarding_does_not_call_an_unchecked_index_not_built() {
        let render = |ready: bool, unchecked: Option<&str>| {
            build_onboarding_prompt(&OnboardingContext {
                languages: &["rust".into()],
                top_level: &[],
                key_files: &[],
                ci_files: &[],
                entry_points: &[],
                test_dirs: &[],
                index_ready: ready,
                index_files: 0,
                index_chunks: 0,
                index_unchecked: unchecked,
                projects: &[],
                is_workspace: false,
            })
        };
        let unchecked = render(false, Some("the retrieval client could not be created"));
        assert!(
            unchecked.contains(
                "**Semantic index:** could not be checked (the retrieval client could not be created)"
            ),
            "{unchecked}"
        );
        assert!(
            unchecked.contains("codescout index --status"),
            "{unchecked}"
        );
        assert!(
            !unchecked.contains("Semantic index:** not built"),
            "{unchecked}"
        );

        // The two answers the probe can get keep their wording.
        assert!(render(false, None).contains("Semantic index:** not built"));
        assert!(!render(false, None).contains("could not be checked"));
    }

    #[test]
    fn onboarding_prompt_includes_workspace_projects() {
        use std::path::PathBuf;
        let projects = vec![
            crate::workspace::DiscoveredProject {
                id: "api".to_string(),
                relative_root: PathBuf::from("api"),
                languages: vec!["rust".to_string()],
                manifest: Some("Cargo.toml".to_string()),
            },
            crate::workspace::DiscoveredProject {
                id: "frontend".to_string(),
                relative_root: PathBuf::from("frontend"),
                languages: vec!["typescript".to_string()],
                manifest: Some("package.json".to_string()),
            },
        ];
        let ctx = OnboardingContext {
            languages: &["rust".to_string(), "typescript".to_string()],
            top_level: &["api/".to_string(), "frontend/".to_string()],
            key_files: &[],
            ci_files: &[],
            entry_points: &["api/src/main.rs".to_string()],
            test_dirs: &[],
            index_ready: false,
            index_files: 0,
            index_chunks: 0,
            index_unchecked: None,
            projects: &projects,
            is_workspace: true,
        };
        let gathered = format_gathered_project_data(&ctx);
        assert!(gathered.contains("**Workspace mode:** 2 projects detected"));
        assert!(gathered.contains("**Discovered projects:**"));
        assert!(gathered.contains("api"));
        assert!(gathered.contains("frontend"));
    }

    /// No project gets language-specific warnings pushed at it, a Kotlin project included.
    ///
    /// Not narrowed to Kotlin-only projects either: such a block buys nothing at any
    /// trigger, because `detect_fatal_stderr` (`src/lsp/client.rs`) raises a
    /// `RecoverableError` naming the condition and the fix at the moment it happens.
    /// Pre-loading an explanation of a self-announcing error is cost without benefit.
    #[test]
    fn no_language_specific_warnings_are_pushed_at_any_project() {
        let kotlin = ProjectStatus {
            name: "test".into(),
            path: "/tmp/test".into(),
            languages: vec!["kotlin".into(), "java".into()],
            memories: vec![],
            has_index: false,
            map: None,
            system_prompt: None,
            workspace: None,
            worktree: None,
        };
        assert!(
            !build_project_status_block(&kotlin).contains("kotlin-lsp"),
            "a Kotlin project must not be pushed an explanation of an error that already \
             explains itself"
        );
        assert!(
            !build_server_instructions(Some(&kotlin), &[]).contains("kotlin-lsp"),
            "and it must not reach the persistent channel"
        );
        assert!(
            !build_status_response_block(&kotlin, &[], &[])
                .unwrap_or_default()
                .contains("kotlin-lsp"),
            "nor the response channel — no language warning is re-homed somewhere less \
             visible"
        );

        // The trigger is pinned too: `languages` is what a repo CONTAINS, not what it is
        // written in. A Rust project with Kotlin fixtures is not a Kotlin project.
        let rust_with_fixtures = ProjectStatus {
            languages: vec!["rust".into(), "kotlin".into(), "markdown".into()],
            ..kotlin
        };
        assert!(
            !build_project_status_block(&rust_with_fixtures).contains("kotlin-lsp"),
            "a Rust project that merely contains .kt fixtures is not a Kotlin project"
        );
    }

    #[test]
    fn build_with_worktree_emits_worktree_banner() {
        // C: when ProjectStatus carries WorktreeInfo, the Project Status block
        // must surface a "Worktree: branch X of /main/repo" line so the agent
        // knows it's in a linked worktree, not the main checkout.
        let status = ProjectStatus {
            name: "edproj-backend".into(),
            path: "/home/user/repo/.worktrees/weekly-pattern".into(),
            languages: vec!["kotlin".into()],
            memories: vec![],
            has_index: false,
            map: None,
            system_prompt: None,
            workspace: None,
            worktree: Some(WorktreeInfo {
                branch: Some("weekly-pattern".into()),
                main_repo: Some(std::path::PathBuf::from("/home/user/repo")),
                name: Some("weekly-pattern".into()),
            }),
        };
        let result = build_server_instructions(Some(&status), &[]);
        assert!(
            result.contains("**Worktree:** branch `weekly-pattern` of `/home/user/repo`"),
            "missing worktree banner, got:\n{result}"
        );
    }

    #[test]
    fn build_with_detached_worktree_renders_placeholder() {
        // Edge case: HEAD is detached (raw SHA, not `ref: refs/heads/...`).
        // The banner should still emit with a clear "<detached HEAD>" marker
        // rather than silently dropping the worktree line.
        let status = ProjectStatus {
            name: "wt".into(),
            path: "/some/path".into(),
            languages: vec![],
            memories: vec![],
            has_index: false,
            map: None,
            system_prompt: None,
            workspace: None,
            worktree: Some(WorktreeInfo {
                branch: None,
                main_repo: Some(std::path::PathBuf::from("/main")),
                name: Some("wt".into()),
            }),
        };
        let result = build_server_instructions(Some(&status), &[]);
        assert!(
            result.contains("**Worktree:** branch `<detached HEAD>` of `/main`"),
            "detached HEAD placeholder missing, got:\n{result}"
        );
    }

    #[test]
    fn detect_worktree_info_identifies_linked_worktree() {
        // Build a fake worktree fixture on disk:
        //   <tmp>/main/.git/worktrees/feat/HEAD       — ref: refs/heads/feat
        //   <tmp>/wt/.git                              — gitdir: <tmp>/main/.git/worktrees/feat
        // detect_worktree_info(<tmp>/wt) must return Some with both branch
        // and main_repo populated correctly.
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main");
        let wt = dir.path().join("wt");
        let worktree_meta = main.join(".git").join("worktrees").join("feat");
        std::fs::create_dir_all(&worktree_meta).unwrap();
        std::fs::write(worktree_meta.join("HEAD"), "ref: refs/heads/feat\n").unwrap();
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}\n", worktree_meta.display()),
        )
        .unwrap();

        let info = detect_worktree_info(&wt).expect("worktree should be detected");
        assert_eq!(info.branch.as_deref(), Some("feat"));
        assert_eq!(info.main_repo.as_deref(), Some(main.as_path()));
        // The git worktree name is the last gitdir segment -- `feat` here,
        // deliberately DIFFERENT from the checkout directory's basename
        // (`wt`), so reading `name` off the wrong end of the path fails.
        // `retrieval::sync::worktree_key` keys the delta index on this.
        assert_eq!(info.name.as_deref(), Some("feat"));
    }

    // mutation: leave a relative pointer as it is, or read `<main>` and the name at a fixed depth.
    // docs/boxes/runtime/residuals/2026-12-30-detect-worktree-info-does-not-resolve-a-relative-gitdir-of-a.md
    #[test]
    fn a_relative_gitdir_is_read_from_the_checkout_and_not_from_the_working_directory() {
        // `<checkout>`, the pointer git writes in it (git 2.x, measured), and `(<main>, <name>)`.
        for (checkout, pointer, main, name) in [
            (
                "superproj/member",
                "../.git/modules/member",
                Some("superproj"),
                "modules%2Fmember",
            ),
            // Only the last `.git` is the one of the superproject.
            (
                "odd/.git/superproj/deep/member",
                "../../.git/modules/deep/member",
                Some("odd/.git/superproj"),
                "modules%2Fdeep%2Fmember",
            ),
            // The name of a submodule is its path, so `a/x` and `b/x` are two names. It starts with
            // `modules`, so a worktree `member` is a third. It is one segment of an index key, so it
            // holds no `/`.
            (
                "superproj/deep/member",
                "../../.git/modules/deep/member",
                Some("superproj"),
                "modules%2Fdeep%2Fmember",
            ),
            // A submodule of a submodule.
            (
                "superproj/deep/member/inner",
                "../../../.git/modules/deep/member/modules/inner",
                Some("superproj"),
                "modules%2Fdeep%2Fmember%2Fmodules%2Finner",
            ),
            // `git worktree add` with `worktree.useRelativePaths`.
            (
                "wt",
                "../superproj/.git/worktrees/feat",
                Some("superproj"),
                "feat",
            ),
            // A linked worktree of a submodule, and a submodule in a linked worktree, also of a bare
            // repository: each has a name that no other checkout of the repository has.
            (
                "subwt",
                "../superproj/.git/modules/deep/member/worktrees/feat",
                Some("superproj"),
                "modules%2Fdeep%2Fmember%2Fworktrees%2Ffeat",
            ),
            (
                "superwt/member",
                "../../superproj/.git/worktrees/superwt/modules/member",
                Some("superproj"),
                "worktrees%2Fsuperwt%2Fmodules%2Fmember",
            ),
            (
                "superwt/member",
                "../../srv/bare/worktrees/superwt/modules/member",
                Some("srv"),
                "worktrees%2Fsuperwt%2Fmodules%2Fmember",
            ),
            // A worktree of a bare repository is keyed by the folder above it, as before.
            ("wt", "../srv/repo.git/worktrees/feat", Some("srv"), "feat"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let base = std::fs::canonicalize(dir.path()).unwrap();
            let base = crate::util::fs::strip_verbatim(&base);
            let root = base.join(checkout);
            std::fs::create_dir_all(&root).unwrap();
            std::fs::write(root.join(".git"), format!("gitdir: {pointer}\n")).unwrap();
            let admin = root.join(pointer);
            std::fs::create_dir_all(&admin).unwrap();
            std::fs::write(admin.join("HEAD"), "ref: refs/heads/feat\n").unwrap();

            let info = detect_worktree_info(&root).unwrap();
            assert_eq!(info.main_repo, main.map(|m| base.join(m)), "{pointer}");
            assert_eq!(info.name.as_deref(), Some(name), "{pointer}");
            assert_eq!(info.branch.as_deref(), Some("feat"), "{pointer}");

            // The absolute spelling, which older versions of git write, reads the same.
            let admin = std::fs::canonicalize(&admin).unwrap();
            let admin = crate::util::fs::strip_verbatim(&admin);
            std::fs::write(root.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
            assert_eq!(detect_worktree_info(&root).unwrap(), info, "{pointer}");
        }
    }

    // mutation: join the pointer with the path as typed, so `..` goes to the parent of the link.
    #[cfg(unix)]
    #[test]
    fn a_relative_gitdir_is_read_from_the_real_checkout_behind_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(dir.path()).unwrap();
        let member = base.join("superproj/member");
        std::fs::create_dir_all(&member).unwrap();
        std::fs::write(member.join(".git"), "gitdir: ../.git/modules/member\n").unwrap();
        let link = base.join("elsewhere/link");
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&member, &link).unwrap();
        let info = detect_worktree_info(&link).unwrap();
        assert_eq!(info.main_repo, Some(base.join("superproj")));
    }

    #[test]
    fn detect_worktree_info_returns_none_for_regular_checkout() {
        // A real checkout has `.git` as a directory, not a file. Detector
        // must return None so the banner stays absent.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        assert!(
            detect_worktree_info(dir.path()).is_none(),
            "regular checkout must not be classified as a worktree"
        );
    }

    #[test]
    fn detect_worktree_info_returns_none_when_no_git() {
        // Plain directory with no .git at all — defensive: returns None
        // rather than panicking on a missing path.
        let dir = tempfile::tempdir().unwrap();
        assert!(detect_worktree_info(dir.path()).is_none());
    }

    #[test]
    fn guide_topics_have_bodies() {
        for &topic in crate::prompts::GUIDE_TOPICS {
            let body = crate::prompts::topic_body(topic).unwrap_or_else(|| {
                panic!(
                    "GUIDE_TOPICS lists '{topic}' but topic_body returned None — \
                     add a match arm with assembled!(\"guides/{topic}.md\")"
                )
            });
            assert!(!body.is_empty(), "topic '{topic}' has an empty body");
        }
    }

    /// `(label, raw text)` of each prompt file or `source.md` surface slice that is split into
    /// `<!-- @seg -->` segments; each content task appends the files it segments. A function, not a
    /// const: a surface slice comes from `extract_surface`, which is not `const`.
    fn segmented() -> Vec<(&'static str, &'static str)> {
        /// One entry from one literal: the label is `src/prompts/` plus the path and the text is
        /// the file at that path, so a label cannot name another file than its text. The call
        /// of the file macro stays a literal at the call site, which is what
        /// `tests/packaged_includes.rs` and `src/librarian/code_refs.rs` read; the macro name is
        /// matched, not written, so the scans find no call in this macro body.
        macro_rules! prompt_file {
            ($mac:ident ! ($path:literal)) => {
                (concat!("src/prompts/", $path), $mac!($path))
            };
        }
        let surface = |name| {
            crate::prompts::source::extract_surface(crate::prompts::source::SOURCE, name)
                .unwrap_or_else(|| panic!("source.md has no surface {name}"))
        };
        vec![
            (
                "src/prompts/source.md#server_instructions",
                surface("server_instructions"),
            ),
            (
                "src/prompts/source.md#onboarding_prompt",
                surface("onboarding_prompt"),
            ),
            prompt_file!(include_str!("guides/project-activation-bootstrap.md")),
            prompt_file!(include_str!(
                "guides/project-activation-bootstrap-subagent.md"
            )),
            prompt_file!(include_str!(
                "guides/project-activation-bootstrap-reminder.md"
            )),
            prompt_file!(include_str!("guides/iron-laws-detail.md")),
            prompt_file!(include_str!("guides/librarian.md")),
            prompt_file!(include_str!("guides/librarian-runtime.md")),
            prompt_file!(include_str!("guides/tracker-conventions.md")),
            prompt_file!(include_str!("guides/scribe.md")),
            prompt_file!(include_str!("guides/context-miner.md")),
            prompt_file!(include_str!("guides/write-answers.md")),
            prompt_file!(include_str!("guides/scripting.md")),
            prompt_file!(include_str!("guides/progressive-disclosure.md")),
            prompt_file!(include_str!("guides/symbol-navigation.md")),
            prompt_file!(include_str!("guides/workspace-state.md")),
        ]
    }

    /// Lines of `text` that open an HTML comment about `@seg` and are not a `@seg` marker, such
    /// as `<!--@seg a -->`, `<!-- @segment a -->`, `<!-- @seg a-->` and `<!-- @seg -->`: an author's
    /// typo that the parser reads as prose, so the text below it joins the segment above.
    fn seg_near_misses(text: &str) -> Vec<String> {
        text.lines()
            .map(str::trim)
            .filter(|line| {
                line.starts_with("<!--")
                    && line.contains("@seg")
                    && !crate::markdown::prompt_markers::is_seg_marker_line(line)
            })
            .map(str::to_string)
            .collect()
    }

    /// The names of the `@surface` lines of `source`, in order.
    fn surface_names(source: &str) -> Vec<String> {
        source
            .lines()
            .filter_map(|line| {
                line.trim()
                    .strip_prefix("<!-- @surface ")?
                    .strip_suffix(" -->")
            })
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn a_seg_near_miss_is_reported_and_a_marker_is_not() {
        let text = "<!-- @seg ok -->\nbody\n<!--@seg a -->\n<!-- @segment a -->\n\
                    <!-- @seg a-->\n  <!-- @seg -->\nprose <!-- @seg inline --> prose\n";
        assert_eq!(
            seg_near_misses(text),
            [
                "<!--@seg a -->",
                "<!-- @segment a -->",
                "<!-- @seg a-->",
                "<!-- @seg -->"
            ]
        );
        for line in [
            "<!--@seg a -->",
            "<!-- @segment a -->",
            "<!-- @seg a-->",
            "<!-- @seg -->",
        ] {
            assert!(holds_seg_marker(line), "the guard misses {line:?}");
        }
        assert!(!holds_seg_marker("a <!-- note --> and @seg elsewhere"));
    }

    #[test]
    fn no_segmented_text_holds_a_seg_near_miss() {
        for (label, raw) in segmented() {
            let near = seg_near_misses(raw);
            assert!(near.is_empty(), "{label} holds a marker typo: {near:?}");
        }
    }

    #[test]
    fn surface_names_lists_the_surface_lines() {
        assert_eq!(
            surface_names(
                "<!-- @surface one -->\n<!-- @seg a -->\nA\n<!-- @end -->\n \
                 <!-- @surface two -->\nprose <!-- @surface no --> prose\n<!-- @end -->\n"
            ),
            ["one", "two"]
        );
        assert_eq!(
            surface_names(crate::prompts::source::SOURCE),
            ["server_instructions", "onboarding_prompt"]
        );
    }

    /// Names that open more than one segment over a whole text, each once. `segments` checks
    /// one slice; `source.md` holds two surfaces, and the anchor `source.md#@name` reads the
    /// whole file.
    fn ambiguous_segment_names(text: &str) -> Vec<String> {
        use crate::markdown::prompt_markers::{
            is_seg_marker_line, marker_lines, segment_text, SegmentLookup,
        };
        let mut out: Vec<String> = Vec::new();
        for line in marker_lines(text).iter().filter(|l| is_seg_marker_line(l)) {
            let name = line
                .strip_prefix("<!-- @seg ")
                .and_then(|rest| rest.strip_suffix(" -->"))
                .expect("a seg marker line has the marker shape");
            if matches!(segment_text(text, name), Err(SegmentLookup::Ambiguous(_)))
                && !out.iter().any(|seen| seen == name)
            {
                out.push(name.to_string());
            }
        }
        out
    }

    #[test]
    fn a_segment_name_is_unique_over_the_whole_source_md() {
        let dup = ambiguous_segment_names(
            "<!-- @surface one -->\n<!-- @seg a -->\nA\n<!-- @end -->\n\
             <!-- @surface two -->\n<!-- @seg a -->\nB\n<!-- @seg c -->\nC\n<!-- @end -->\n",
        );
        assert_eq!(
            dup,
            ["a"],
            "the detector must see a name repeated across surfaces"
        );
        let ambiguous = ambiguous_segment_names(crate::prompts::source::SOURCE);
        assert!(
            ambiguous.is_empty(),
            "source.md segment names open more than one segment (the anchor `source.md#@name` \
             is Ambiguous): {ambiguous:?}"
        );
    }

    #[test]
    fn every_segmented_text_is_covered() {
        for (label, raw) in segmented() {
            if let Err(e) = crate::markdown::prompt_markers::segments(raw) {
                panic!("{label} does not parse into segments: {e}");
            }
        }
    }

    /// Labels in `scope` that `labels` lacks, and labels not in `scope`, one line each.
    fn scope_mismatches(scope: &[String], labels: &[&str]) -> Vec<String> {
        let mut out: Vec<String> = scope
            .iter()
            .filter(|s| !labels.contains(&s.as_str()))
            .map(|s| format!("{s} is in scope and has no segments"))
            .collect();
        out.extend(
            labels
                .iter()
                .filter(|l| !scope.iter().any(|s| s == *l))
                .map(|l| format!("{l} is segmented and is not in scope")),
        );
        out
    }

    /// The scope is read, not listed: every `@surface` of `source.md`, every `*.md` of
    /// `src/prompts/` that is not out of scope, and every `*.md` in `src/prompts/guides/`. A
    /// surface, a prompt file or a guide added without segments fails here.
    #[test]
    fn segmented_covers_the_whole_scope() {
        // Out of scope in `src/prompts/`: `source.md` (its surfaces are in scope, not the file)
        // and the authors' README.
        const OUT_OF_SCOPE: [&str; 2] = ["source.md", "README.md"];

        // The check can fail: a scope that holds a guide `labels` lacks, and a label no scope
        // holds, are both reported.
        let synthetic = scope_mismatches(
            &["src/prompts/guides/new.md".to_string(), "a".to_string()],
            &["a", "gone"],
        );
        assert_eq!(
            synthetic,
            [
                "src/prompts/guides/new.md is in scope and has no segments",
                "gone is segmented and is not in scope"
            ]
        );

        let prompts_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/prompts");
        let md_files = |dir: &std::path::Path| -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(dir)
                .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
                .map(|entry| entry.expect("dir entry").path())
                .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "md"))
                .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        };
        let mut scope: Vec<String> = surface_names(crate::prompts::source::SOURCE)
            .iter()
            .map(|name| format!("src/prompts/source.md#{name}"))
            .collect();
        scope.extend(
            md_files(&prompts_dir)
                .into_iter()
                .filter(|name| !OUT_OF_SCOPE.contains(&name.as_str()))
                .map(|name| format!("src/prompts/{name}")),
        );
        scope.extend(
            md_files(&prompts_dir.join("guides"))
                .into_iter()
                .map(|name| format!("src/prompts/guides/{name}")),
        );
        let labels: Vec<&str> = segmented().into_iter().map(|(label, _)| label).collect();
        let mismatches = scope_mismatches(&scope, &labels);
        assert!(
            mismatches.is_empty(),
            "the segmented list and the prompt scope differ: {mismatches:#?}"
        );
        assert_eq!(
            labels.len(),
            scope.len(),
            "a label is listed twice in segmented()"
        );
    }

    /// A `@seg` line is for the author. Nothing a model is handed may hold one: guides and the
    /// onboarding prompt are assembled and stripped at build time, as are the server instructions.
    #[test]
    fn no_shipped_guide_text_holds_a_seg_marker() {
        for &topic in crate::prompts::GUIDE_TOPICS {
            let body = crate::prompts::topic_body(topic).unwrap();
            assert!(
                !holds_seg_marker(body),
                "guide '{topic}' ships a @seg marker"
            );
        }
        let shipped: [(&str, &str); 4] = [
            ("SUBAGENT_OPENING_BODY", SUBAGENT_OPENING_BODY.as_str()),
            ("REMINDER_OPENING_BODY", REMINDER_OPENING_BODY.as_str()),
            ("SERVER_INSTRUCTIONS", SERVER_INSTRUCTIONS),
            ("onboarding_prompt.md", &load_prompt("onboarding_prompt.md")),
        ];
        for (label, text) in shipped {
            assert!(!holds_seg_marker(text), "{label} ships a @seg marker");
        }
    }

    /// The public list is a view of the registry plus `box`, whose body is built at call time. The
    /// guard's topic stays registered: `GuideIndex` reads `GUIDE_TOPICS`, and a topic that leaves
    /// it takes its `serves:` sections, and the pre-call hold they feed, with it.
    #[test]
    fn public_topics_are_registered_and_the_guard_topic_stays() {
        assert_eq!(
            crate::prompts::PUBLIC_GUIDE_TOPICS,
            ["box", "scribe", "context-miner"]
        );
        for &topic in crate::prompts::PUBLIC_GUIDE_TOPICS {
            if topic != "box" {
                assert!(
                    crate::prompts::GUIDE_TOPICS.contains(&topic),
                    "public topic '{topic}' is not in the registry"
                );
            }
        }
        assert!(crate::prompts::GUIDE_TOPICS.contains(&"librarian"));
        assert!(!crate::prompts::GUIDE_TOPICS.contains(&"untrusted-content"));
    }

    /// An agent that reads an advertising text and follows its `get_guide("X")` pointer must reach
    /// a topic `get_guide` lists. The scope is the texts an agent is handed or told to read: the
    /// server slice, the openers, shipped guide bodies, onboarding templates, the manual page,
    /// the project's own prompt files and the tool description.
    #[test]
    fn no_advertising_text_names_a_non_public_guide() {
        use crate::tools::Tool as _;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut texts: Vec<(String, String)> = [
            "src/prompts/source.md",
            "src/prompts/guides/project-activation-bootstrap-subagent.md",
            "src/prompts/guides/project-activation-bootstrap-reminder.md",
            "docs/manual/src/tools/get-guide.md",
            ".codescout/system-prompt.md",
            ".codescout/harness.md",
            "CLAUDE.md",
        ]
        .iter()
        .map(|rel| {
            let text = std::fs::read_to_string(root.join(rel))
                .unwrap_or_else(|e| panic!("{rel} cannot be read: {e}"));
            (rel.to_string(), text)
        })
        .collect();
        texts.push((
            "workspace synthesis prompt".into(),
            builders::build_synthesis_prompt(&[("api".to_string(), vec!["rust".to_string()])]),
        ));
        texts.extend(crate::prompts::GUIDE_TOPICS.iter().map(|&topic| {
            (
                format!("guide body: {topic}"),
                crate::prompts::topic_body(topic).unwrap().into(),
            )
        }));
        texts.push((
            "the get_guide description".into(),
            crate::tools::guide::GetGuide::new()
                .description()
                .to_string(),
        ));
        let mut hits = Vec::new();
        for (name, text) in &texts {
            for (n, line) in text.lines().enumerate() {
                let mut rest = line;
                while let Some(i) = rest.find("get_guide(") {
                    rest = &rest[i + "get_guide(".len()..];
                    let arg = rest.trim_start_matches(['\\', ' ']);
                    let Some(quote) = arg.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
                        continue;
                    };
                    let topic: String = arg[1..]
                        .chars()
                        .take_while(|c| c.is_ascii_lowercase() || *c == '-')
                        .collect();
                    if !topic.is_empty()
                        && arg[1 + topic.len()..].starts_with(quote)
                        && !crate::prompts::PUBLIC_GUIDE_TOPICS.contains(&topic.as_str())
                    {
                        hits.push(format!(
                            "{name}:{}: get_guide({quote}{topic}{quote})",
                            n + 1
                        ));
                    }
                }
            }
        }
        assert!(
            hits.is_empty(),
            "advertising text names a topic get_guide does not list ({:?}):\n{}",
            crate::prompts::PUBLIC_GUIDE_TOPICS,
            hits.join("\n")
        );
    }

    /// The verification sentence is a measured string (prompt-engineering `conclude-last`, arm
    /// `s1-shipped-bootstrap`): a rewording is a new, unmeasured text. A check for the two words
    /// `ALWAYS VERIFY` alone stays green when the sentence goes and the heading keeps them.
    #[test]
    fn the_opener_states_the_measured_verification_sentence() {
        let full = crate::prompts::topic_body("project-activation-bootstrap").unwrap();
        let flat = full.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.contains(
                "**Do not hypothesise but ALWAYS VERIFY. Do not state what a doc, a memory, or a \
             prior belief says the code does — open the artifact or run the command, and ALWAYS \
             VERIFY.**"
            ),
            "{flat}"
        );
    }

    /// Bug and tracking work goes to the box CLI: the opener names no catalog query for bugs, no
    /// topic list and no fetch of another guide, and it works in a project whatever its boxes are
    /// called (`codescout box find` searches every live box).
    #[test]
    fn the_openers_send_tracking_work_to_boxes() {
        let full = crate::prompts::topic_body("project-activation-bootstrap").unwrap();
        assert!(full.contains(r#"codescout box find "<words>""#), "{full}");
        for banned in [
            r#"kind="bug""#,
            "untrusted-content",
            "error-handling",
            "progressive-disclosure",
        ] {
            assert!(!full.contains(banned), "the bootstrap still says {banned}");
        }
        let short = crate::prompts::SUBAGENT_OPENING_BODY.as_str();
        assert!(
            !full.lines().any(|line| line.contains(".- ")),
            "a list item is glued to the end of the one before it: {full}"
        );
        assert!(short.contains("codescout box"), "{short}");
        assert!(!short.contains("project-activation-bootstrap"), "{short}");
    }

    /// ADR 2026-12-21: the session opener and restart reminder prefer `codescout box memories list`,
    /// keep `memory(action="list")` only as the topic-store fallback, name no deleted hardcoded
    /// topic (`architecture`, `gotchas`, `conventions`), and both retain `codescout box memories list`
    /// plus `reconnaissance` when `memory` is withheld.
    #[test]
    fn the_openers_prefer_the_memories_box_and_keep_the_box_line_under_withholding() {
        let full = crate::prompts::topic_body("project-activation-bootstrap").unwrap();
        let reminder = crate::prompts::REMINDER_OPENING_BODY.as_str();
        let withheld = [String::from("memory")];
        for (label, text) in [("bootstrap", full), ("reminder", reminder)] {
            assert!(
                text.contains("codescout box memories list"),
                "{label} must prefer `codescout box memories list`: {text}"
            );
            assert!(
                text.contains(r#"memory(action="list")"#),
                "{label} must keep `memory(action=\"list\")` for topic-store repos: {text}"
            );
            for deleted in ["architecture", "gotchas", "conventions"] {
                assert!(
                    !text.contains(deleted),
                    "{label} still hardcodes deleted topic {deleted:?}: {text}"
                );
            }
            let cut = crate::prompts::withhold::withhold_prose(text, &withheld);
            assert!(
                crate::prompts::withhold::holds_prose(&cut),
                "withholding `memory` must not erase {label}: {cut:?}"
            );
            assert!(
                cut.contains("codescout box memories list"),
                "withholding `memory` must not drop `codescout box memories list` in {label}: {cut}"
            );
            assert!(
                cut.contains("reconnaissance"),
                "withholding `memory` must not drop `reconnaissance` in {label}: {cut}"
            );
            assert!(
                !cut.contains("memory("),
                "withholding `memory` must cut the topic-store fallback in {label}: {cut}"
            );
        }
    }

    /// Pin the usage and safety details in the scripting reference.
    #[test]
    fn scripting_guide_carries_its_required_content_within_its_size_cap() {
        let body = assembled!("guides/scripting.md");
        assert!(
            body.len() <= 2150,
            "the scripting guide is {} bytes; the cap is 2150 — shorten wording, \
             never a required item",
            body.len()
        );
        assert!(body.is_ascii(), "the scripting guide is plain ASCII");
        for required in [
            "three or more dependent",
            "codescout py -",
            "codescout py add",
            "from codescout import doc",
            // The example's own line, not the prose bullet: the `doc_tool_refs` exemption is
            // keyed on exactly this text.
            "doc.find_iter(kind=\"bug\", status=\"open\")",
            "CodescoutError",
            "help(doc)",
            "codescout call doc --schema",
            "codescout call doc help [<action>]",
            "A one-off script goes on stdin; a script worth keeping is committed in the repository.",
            "Exit code 70 marks a runner failure",
            "bad command line",
            // A run that a signal stopped exits 128 + signal (M-8).
            "or 128+n when signal n stopped the run",
            "`semantic`",
            "`doc.find` once with a `limit`",
            "Every method except `find_iter` returns the tool's JSON unchanged",
            "`find_iter` yields the items",
            "A script runs with your full rights",
            // The first run installs what the committed manifest declares.
            "installs the packages its committed manifest declares",
            "read `.codescout/py/requirements.txt` first",
            // A manifest cannot include files: `-r` and `-c` lines are refused.
            "A manifest cannot include files: an `-r` or `-c` line is refused (exit 70).",
            // A setup outlives the default `run_command` timeout.
            "give it a `timeout_secs`",
            "a killed setup or `add` restarts from nothing",
            "Outside `run_command`, call `codescout` by absolute path unless it is on PATH",
            "It reads every page before it yields, so a loop may update rows",
            "Pass no `workspace`",
        ] {
            assert!(
                body.contains(required),
                "the scripting guide must contain `{required}`"
            );
        }
        // `help(codescout)` lists the module's names, not the `doc` methods.
        assert!(
            !body.contains("help(codescout)"),
            "the scripting guide must point at `help(doc)`, not `help(codescout)`"
        );
        // A kept script has no single home: the guide must not name one.
        for home in [".codescout/box/scripts", ".codescout/scripts"] {
            assert!(
                !body.contains(home),
                "the scripting guide must not name `{home}`"
            );
        }
    }

    /// The `scribe` guide is the launch recipe the parent follows and the contract a background
    /// fork reads. It is pull-only, so its text is all an agent gets: pin each commitment, the
    /// 2,200-byte size the guide is held to, and the words a guide may not carry (README rules 9
    /// and 10).
    #[test]
    fn scribe_guide_carries_its_required_content_within_its_size_cap() {
        let body = crate::prompts::topic_body("scribe").expect("scribe has a body");
        assert!(
            body.len() <= 2200,
            "the scribe guide is {} bytes; the cap is 2200 — shorten wording, never a required item",
            body.len()
        );
        assert!(body.is_ascii(), "the scribe guide is plain ASCII");
        for required in [
            "subagent_type=\"fork\"",
            "get_guide('scribe')",
            // The anti-goal and the two limits of the scribe: a note stays inline, and the fork
            // never carries on the parent's work.
            "Make a smaller job yourself, a one-line note included.",
            "Do not continue the parent's task.",
            "File only what the brief names.",
            // The threshold is a count: a fork re-reads the parent prefix, so it pays only for
            // a job of about ten entries.
            "about ten entries or twenty box writes",
            "you write to no box and commit no box path",
            "make the edit yourself at your next pause",
            "git add -- <path>",
            "Never a bare `git add -A`",
            "A printed git line names its paths: run it as printed.",
            // A batched box commits at a flush, and a linked worktree needs `--project`.
            "run `codescout box flush` before you reply",
            // A linked worktree writes in place; only a refusal sends the write to main.
            "Write in the current checkout.",
            "Only when the box refuses a linked worktree, put `--project <main>` right after `box`",
            "A verb that prints a git line commits nothing: run that line.",
            "Touch no code.",
            "At most three lines: the keys filed, the paths committed, anything you refused.",
        ] {
            assert!(
                body.contains(required),
                "the scribe guide must contain `{required}`"
            );
        }
        // A guide states the current situation (rule 9) and names nothing only this checkout has
        // (rule 10).
        for banned in [
            // A fork always runs in the background; the parameter is not in every `Agent` schema.
            "run_in_background",
            "more than about two calls",
            "was removed",
            "formerly",
            "no longer",
            "used to",
            "since ",
            "docs/",
            "src/",
            ".codescout/",
        ] {
            assert!(
                !body.contains(banned),
                "the scribe guide must not contain `{banned}`"
            );
        }
    }

    /// The `context-miner` guide is the Haiku miner's whole contract: the brief shape, the two
    /// depth budgets, the scope limit and the shape of what it files. A required item that
    /// leaves the copy leaves the contract.
    #[test]
    fn context_miner_guide_carries_its_contract_within_its_size_cap() {
        let body = crate::prompts::topic_body("context-miner").expect("context-miner has a body");
        assert!(body.len() <= 4000, "guide is {} B", body.len());
        assert!(body.is_ascii());
        for required in [
            "Answer:",
            "Evidence:",
            "Known:",
            "Contradictions:",
            "Not searched / empty:",
            "Filed:",
            "`fast`: about 8 tool calls",
            "`deep`: about 30",
            "outside this project",
            "codescout box miner add",
            "**Rule:**",
            "**Applies when:**",
            "**Because:**",
            "The prompt you were sent names the question",
            "Count the calls after STEP 2.",
            "--kind win",
            "--kind lesson",
            "there is no miner box, file nothing and copy the Filed line it gives",
            // The brief size is a hard limit the miner can count: an eval of 23 runs measured 9 of 11
            // `fast` briefs over 2,000 bytes under the old "about 1,500 bytes".
            "Size is a hard limit: `fast` 2,000 bytes, `deep` 4,000.",
            "`fast`: Answer 3 lines or fewer, at most 4 Evidence lines",
            "`deep`: at most 10 Evidence lines",
            "200 characters or fewer",
            "cut Evidence lines first",
        ] {
            assert!(body.contains(required), "guide lacks {required}");
        }
        // The old soft size is gone: a second, softer limit would contradict the hard one.
        assert!(!body.contains("about 1,500 bytes"));
        // The word "brief" means the output only; the input is "the prompt you were sent".
        assert!(!body.contains("Your brief names"));
    }

    #[test]
    fn subagent_opening_body_is_a_pointer_and_keeps_always_verify() {
        // The `SubagentStart` hook hands every stamped subagent the STEP 1–4
        // codescout guidance. This body adds only the box pointer and the verification line
        // that the opener carries (`session_opens_with_bootstrap_from_a_non_workspace_tool`).
        let b = SUBAGENT_OPENING_BODY.as_str();
        assert!(b.len() <= 400, "pointer body is {} B", b.len());
        assert!(b.contains("ALWAYS VERIFY"));
        assert!(b.contains("codescout box"));
        assert!(
            b.contains("STEP 1–4"),
            "the pointer names the hook's current STEP 1–4 guidance"
        );
        assert!(
            !b.contains("EXPLORATION PROTOCOL"),
            "retired EXPLORATION PROTOCOL heading was removed from subagent-guidance.mjs"
        );
    }

    /// Iron Law 3 does not refuse a foreground pipe ending in a terminal filter (it runs through
    /// a capture); the progressive-disclosure guide must say so. Pins the three things that carry
    /// the meaning: the capture handle (`unfiltered_output`), the background case
    /// (`run_in_background`, which names the same handle when the job ends), and the absence of an unconditional "blocked" sentence.
    #[test]
    fn progressive_disclosure_guide_states_the_foreground_pipe_capture() {
        let body = crate::prompts::topic_body("progressive-disclosure").expect("guide body");
        assert!(
            body.contains("unfiltered_output"),
            "the guide must name the capture handle a foreground filter pipe returns"
        );
        assert!(
            body.contains("run_in_background"),
            "the guide must say what a background pipe keeps"
        );
        assert!(
            !body.contains("Server-side enforcement blocks this"),
            "an unconditional claim that a pipe into a trimmer is blocked is false for a \
             foreground pipe ending in a terminal filter"
        );
    }
    /// The pipe-capture mechanics (the capture's limits, `capture_incomplete`, `filter_not_run`,
    /// the full list of refused forms) are owned by `iron-laws-detail`. The overflow guide states the
    /// part a reader of an overflow needs, the `unfiltered_output` handle and that a pipe the capture
    /// cannot serve is refused. Restating the rest would add its bytes to every
    /// delivery of this guide (bug 7579b32b1cd2362f).
    #[test]
    fn progressive_disclosure_guide_teaches_the_pipe_fallback_without_internal_capture_details() {
        let pd = crate::prompts::topic_body("progressive-disclosure").expect("guide body");
        let owner = assembled!("guides/iron-laws-detail.md");
        for key in [
            "capture_incomplete",
            "filter_not_run",
            "unfiltered_truncated",
        ] {
            assert!(
                owner.contains(key),
                "`{key}` must stay documented where the pipe mechanics are owned"
            );
            assert!(
                !pd.contains(key),
                "`{key}` is restated in progressive-disclosure; it belongs to iron-laws-detail"
            );
        }
        assert!(
            pd.contains("unfiltered_output"),
            "the overflow guide must name the buffer returned with a captured pipe"
        );
    }

    /// The guide must carry the background-job recipe: the handle and record a spawn returns, the
    /// wake the companion hook sends, and the warning not to read a handle whose server has ended.
    /// The strings are the ones `wake-on-job-end.mjs` emits (`wakeMessage`) and the spawn response
    /// carries (`output_id`, `record`).
    #[test]
    fn progressive_disclosure_guide_states_the_background_job_recipe() {
        let body = crate::prompts::topic_body("progressive-disclosure").expect("guide body");
        for needle in [
            "## Background jobs",
            "wake at a time or on a condition",
            "sleep 300",
            "exited 124",
            "@bg_N",
            "`record`",
            "wakes the idle session",
            "terminated by signal",
            "has ended, do not read",
            "stays `running` for good",
            "did not start",
            "After 120 minutes",
            "run_command(\"tail -1 @bg_N\")",
            "that read starts a new",
            "120-minute watcher",
            "The 120-minute rule",
            "tail --pid=<pid> -f /dev/null",
            "pgrep -f",
            "pkill -f",
            "[e]val_run",
        ] {
            assert!(
                body.contains(needle),
                "the progressive-disclosure guide must keep the background-job recipe: missing {needle:?}"
            );
        }
    }

    /// `PULL_ONLY_GUIDE_TOPICS` membership and reason-quality checks. Gate 2
    /// (`every_observed_shape_of_a_declaring_topic_has_a_section`, `src/server.rs`) is
    /// scoped to topics that have opted into section grain (`GUIDE_INDEX.declares(topic)`),
    /// so it says nothing about the whole-topic entries in `PULL_ONLY_GUIDE_TOPICS`.
    /// These checks live here rather than in `src/server.rs` because neither needs a
    /// running `Server`.
    #[test]
    fn pull_only_guide_topics_are_registered_with_real_reasons() {
        for (topic, reason) in crate::prompts::PULL_ONLY_GUIDE_TOPICS {
            assert!(
                crate::prompts::GUIDE_TOPICS.contains(topic)
                    && crate::prompts::PUBLIC_GUIDE_TOPICS.contains(topic),
                "a pull-only topic must be registered and public: `{topic}`"
            );
            assert!(
                reason.len() > 40,
                "the reason for `{topic}` must say why it is pull-only; a placeholder \
                     turns this check into a silent default. Got: {reason:?}"
            );
        }
    }

    /// Mirrors the check above for `SECTION_WAIVERS`: every waiver must name a
    /// registered guide topic and carry a real, non-placeholder reason. A waiver with
    /// a placeholder reason is indistinguishable from no waiver at all — it would
    /// silence Gate 2/5 without saying why, which is the same failure mode the
    /// `> 40` convention on `PULL_ONLY_GUIDE_TOPICS` exists to catch.
    #[test]
    fn section_waivers_are_registered_with_real_reasons() {
        for (topic, heading, reason) in crate::prompts::SECTION_WAIVERS {
            assert!(
                crate::prompts::GUIDE_TOPICS.contains(topic),
                "SECTION_WAIVERS names topic `{topic}` for heading `{heading}`, which \
                     is not a registered guide topic — a rename or removal left it behind."
            );
            assert!(
                reason.len() > 40,
                "the reason for waiving `{topic}` § `{heading}` must say why; a \
                     placeholder turns this waiver into a silent gap. Got: {reason:?}"
            );
            // A parenthesised heading is a shape-level row (Gate 2), not a section.
            if !heading.starts_with('(') {
                let entry = crate::prompts::guide_index::GUIDE_INDEX
                    .topic(topic)
                    .unwrap_or_else(|| panic!("`{topic}` has no index entry"));
                assert!(
                    entry.sections.iter().any(|s| s.heading == *heading),
                    "SECTION_WAIVERS waives `{topic}` § `{heading}`, which is not a heading \
                     in that guide — a rename left a dead row that waives nothing."
                );
            }
        }
    }
    /// A shape-level waiver resolves on a WHOLE word of its reason, never a substring.
    /// `contains` is monotone under widening: it reads the bare shape `doc` as waived when
    /// the unrelated `doc(action="find")` sits in another reason, so a waiver nobody wrote for
    /// `doc` silences it. Each case below is one the substring form gets wrong or right for
    /// the wrong reason.
    #[test]
    fn waiver_reason_names_a_shape_as_a_whole_word_not_a_substring() {
        use crate::prompts::waiver_reason_names_shape as names;
        // Punctuation and backticks around the word do not hide it.
        assert!(names(
            "covers doc.move, doc.link and `doc.augment`.",
            "doc.move"
        ));
        assert!(names(
            "covers doc.move, doc.link and `doc.augment`.",
            "doc.augment"
        ));
        assert!(names("the bare `doc` tool key", "doc"));
        // A prefix, a suffix and a call form that merely contains the shape do not name it.
        assert!(!names("covers doc.find_all only", "doc.find"));
        assert!(!names("covers redoc.find only", "doc.find"));
        assert!(!names("meant doc(action=\"find\") instead", "doc"));
        assert!(!names("see docs/issues/x.md for doc.* shapes", "doc"));
    }

    /// The real consequences of whole-word matching on the shipped table: the bare `doc` shape
    /// is named explicitly in a `librarian` waiver (so it is not "covered" by incidental
    /// prose), and a shape no waiver carries is not waived. `tracker-conventions` declares no
    /// section, so no waiver of its own exists.
    #[test]
    fn shape_is_waived_resolves_the_bare_doc_shape_on_an_explicit_mention() {
        use crate::prompts::shape_is_waived;
        assert!(
            shape_is_waived("librarian", "doc"),
            "the bare `doc` shape must be named as a whole word in a `librarian` waiver"
        );
        assert!(!shape_is_waived("librarian", "doc.no_such_action"));
        assert!(!shape_is_waived("tracker-conventions", "doc"));
    }

    #[test]
    fn onboarding_prompts_have_the_system_prompt_carry_the_scribe_pointer() {
        // A pointer must sit in text the agent has before its first step: the system prompt
        // (src/prompts/README.md rule 11). The workspace synthesis prompt writes that file,
        // so it must tell the writer to include the line verbatim. The single-project prompt
        // writes none.
        let prompt =
            builders::build_synthesis_prompt(&[("proj-a".to_string(), vec!["rust".to_string()])]);
        assert!(
            prompt.contains(
                "A tracker job of about ten entries or twenty box writes, with work left \
                 for you, goes to a background fork. See get_guide(\"scribe\")."
            ),
            "workspace synthesis prompt must have the system prompt carry the scribe pointer verbatim"
        );
        assert!(
            prompt.contains(
                "Tracking work goes to a box: run `codescout box`, and get_guide(\"box\") shows the card and the citation grammar."
            ),
            "workspace synthesis prompt must have the system prompt carry the box pointer verbatim"
        );
    }

    #[test]
    fn synthesis_prompt_writes_system_prompt_to_root_not_memory() {
        // Workspace synthesis writes the system prompt to the root `.codescout/system-prompt.md`
        // directly via `create_file`, not via the memory store (which lands in `.codescout/memories/`
        // and never reaches `server_instructions`).
        let prompt =
            builders::build_synthesis_prompt(&[("proj-a".to_string(), vec!["rust".to_string()])]);
        assert!(
            prompt.contains(".codescout/system-prompt.md") && prompt.contains("create_file"),
            "synthesis prompt must instruct a direct create_file write to the root system-prompt.md"
        );
        assert!(
            !prompt.contains("topic=\"system-prompt\", content"),
            "synthesis prompt must NOT instruct memory(write, topic=\"system-prompt\", content=...)"
        );
    }

    #[test]
    fn rendered_server_instructions_contains_no_deprecated_tool_names() {
        let status = ProjectStatus {
            name: "x".into(),
            path: "/tmp/x".into(),
            languages: vec![
                "rust".into(),
                "python".into(),
                "typescript".into(),
                "kotlin".into(),
                "go".into(),
            ],
            memories: vec![],
            has_index: false,
            map: None,
            system_prompt: None,
            workspace: None,
            worktree: None,
        };
        let rendered = build_server_instructions(Some(&status), &[]);
        for dead in deprecated_tool_names() {
            assert!(
                !rendered.contains(dead),
                "rendered server instructions contains deprecated tool name: {dead}"
            );
        }
    }

    /// The denylist gate above is only worth its green if the Iron Laws are inside the
    /// surface it scans.
    ///
    /// `rendered_server_instructions_contains_no_deprecated_tool_names` is an ABSENCE
    /// assertion over `build_server_instructions`, so it is monotone under that surface
    /// shrinking: narrow the builder to emit only the quickref and the denylist passes over
    /// a text that no longer contains the block it was protecting. Nothing in it would say
    /// so.
    ///
    /// That coverage is load-bearing. Reinstating a stale, unbackticked Iron Law such as
    /// `NEVER read_file markdown → read_markdown` reds the denylist gate and leaves
    /// `prompt_surfaces_reference_only_real_tools` green, because the latter is
    /// backtick-scoped and the former is not. This test keeps the denylist gate scanning
    /// the laws.
    #[test]
    fn rendered_server_instructions_includes_the_iron_laws() {
        let rendered = build_server_instructions(None, &[]);
        assert!(
            rendered.contains("## Iron Laws"),
            "the Iron Laws are absent from the rendered server instructions, so the \
             deprecated-name denylist above now scans a surface that does not contain them \
             — it would pass without checking the most load-bearing prose in the system"
        );
        // Not just the heading: the numbered body has to be there too, or a surviving
        // header would satisfy the assertion above while the laws themselves were gone.
        assert!(
            rendered.contains("1. NEVER") && rendered.contains("6."),
            "the Iron Laws heading is present but its numbered body is not; the denylist \
             gate is scanning a stub"
        );
    }

    /// The names that must never appear in a prompt surface the model reads:
    /// [`retired_names::RETIRED_CALLS`], shared by the gates here.
    fn deprecated_tool_names() -> impl Iterator<Item = &'static str> {
        super::retired_names::RETIRED_CALLS
            .iter()
            .map(|(name, _)| *name)
    }

    /// `CLAUDE.md` is injected into every session as a `<system-reminder>` but is
    /// NOT one of the surfaces scanned by the rendered-instructions gate above
    /// or by `prompt_surfaces_reference_only_real_tools`. It is prose, so an
    /// allowlist guard is unusable here — denylist the known-dead names instead.
    /// (See refactor-log F-9 / F-10.)
    #[test]
    fn claude_md_contains_no_deprecated_tool_names() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/CLAUDE.md");
        let claude_md =
            std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"));
        for dead in deprecated_tool_names() {
            assert!(
                !claude_md.contains(dead),
                "CLAUDE.md references deprecated tool name: {dead}"
            );
        }
    }
    /// `CLAUDE.md` rides into every session, so its size is a cost every session pays on every
    /// turn, and nothing else prices an addition (`knowledge-prompt-surface-compaction-session-log:F-14`).
    ///
    /// **The budget is a decision, not a measurement of today.** A budget re-set to each new
    /// total is a ratchet that never brakes (`F-12` of the same log). So this number is lowered
    /// in the commit that moves text out, and is never raised to make a red go away. It rises
    /// only for a harness reason or an operator instruction recorded in the raising commit
    /// (`src/prompts/README.md` § *Caps follow the harness*); a trim should lower it.
    ///
    /// **Lowered 6_750 to 5_900 on 2026-12-28.** `wc -c CLAUDE.md` is 5811: the pointer sections
    /// are one "Read before" list, and the box search before a change and the friction rule are in
    /// the session-start text of `codescout-companion`, which every project with boxes gets.
    ///
    /// **Raised 5_900 to 6_150 on 2026-12-30, by operator instruction.** `wc -c CLAUDE.md` is 6100: the
    /// one rule for a full gate on a loaded machine stands in that file and nowhere else.
    ///
    /// The decision lives in [`claude_md_budget_verdict`] so the boundary and the refusal text are
    /// tested against sizes chosen to discriminate, not only against a file that is within budget
    /// today.
    // cap-class: NOT_A_CAP — test-only ratchet asserting a document's size; it bounds no runtime path
    const CLAUDE_MD_BYTE_BUDGET: usize = 6_150;

    /// Whether the `CLAUDE.md` at `path` is within `budget` bytes, and what to do when it is not.
    /// It measures the file itself, so the live test and the synthetic ones share one measurement
    /// and the live test cannot be hollowed out by passing a convenient length.
    ///
    /// The refusal names the next action a session adding text can actually perform — move the
    /// text out, or pay for it with equal bytes in the same commit — because the party who meets
    /// this red is exactly the one holding the new text. Raising the budget to make the red pass is
    /// named as the move NOT to make; a raise needs a harness reason (README § *Caps follow the
    /// harness*).
    fn claude_md_budget_verdict(path: &std::path::Path, budget: usize) -> Result<(), String> {
        let len = std::fs::metadata(path)
            .map_err(|e| format!("cannot stat {}: {e}", path.display()))?
            .len() as usize;
        if len == 0 {
            return Err(format!(
                "{} is empty, so a budget over it would hold of nothing",
                path.display()
            ));
        }
        if len <= budget {
            return Ok(());
        }
        Err(format!(
            "CLAUDE.md is {len} bytes, {over} over its {budget}-byte budget.\n\n\
         It is injected into every session, so every byte is paid on every turn. Move the new \
         text's measurements, incident history and derivations to docs/conventions/<topic>.md \
         and leave a one-line pointer under the same heading (CLAUDE.md § What belongs in this \
         file). If the rule truly must be resident, remove at least as many bytes from this \
         file in the same commit. Do not raise CLAUDE_MD_BYTE_BUDGET to make this pass: it \
         rises only for a harness change, recorded in the raising commit \
         (src/prompts/README.md § Caps follow the harness).",
            over = len - budget
        ))
    }

    #[test]
    fn claude_md_stays_within_its_byte_budget() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("CLAUDE.md");
        if let Err(msg) = claude_md_budget_verdict(&path, CLAUDE_MD_BYTE_BUDGET) {
            panic!("{msg}");
        }
    }

    /// The boundary is `<=`, and a refusal carries the numbers and the destination. Pinned on
    /// synthetic sizes: against the real file, an off-by-one in the comparison is invisible
    /// unless the file happens to sit exactly on the line.
    #[test]
    fn claude_md_budget_verdict_is_exact_at_the_boundary_and_names_the_remedy() {
        let dir = tempfile::tempdir().unwrap();
        let file_of = |name: &str, bytes: usize| {
            let p = dir.path().join(name);
            std::fs::write(&p, vec![b'x'; bytes]).unwrap();
            p
        };

        assert!(
            claude_md_budget_verdict(&file_of("at", 1_000), 1_000).is_ok(),
            "a file exactly at its budget is within it"
        );

        let msg = claude_md_budget_verdict(&file_of("over", 1_001), 1_000)
            .expect_err("one byte over its budget must be refused");
        for needle in ["1001", "1000", "docs/conventions/"] {
            assert!(
                msg.contains(needle),
                "the refusal must carry {needle:?}, got: {msg}"
            );
        }

        // An empty or absent file is a refusal, not a pass: both are what a broken read looks like,
        // and "within budget" must never be the answer to "I measured nothing".
        assert!(claude_md_budget_verdict(&file_of("empty", 0), 1_000).is_err());
        assert!(claude_md_budget_verdict(&dir.path().join("absent"), 1_000).is_err());
    }

    /// The most bytes a ratcheted budget may sit above its file. A budget far above the file is
    /// room for regrowth that no commit decided: the commit that moves text out must lower it
    /// (`CLAUDE_MD_BYTE_BUDGET`'s doc comment), and this bound is what makes that rule checkable.
    // cap-class: NOT_A_CAP — test-only bound on a test-only ratchet; it bounds no runtime path
    const MAX_RATCHET_SLACK: usize = 200;

    /// `.codescout/system-prompt.md` holds only the rules no other surface holds, and it does not
    /// fit the persistent instructions channel, so it arrives once, in a tool response. The
    /// ratchet keeps it from growing back into a copy of the other surfaces.
    // cap-class: NOT_A_CAP — test-only ratchet asserting a document's size; it bounds no runtime path
    const SYSTEM_PROMPT_BYTE_BUDGET: usize = 800;

    /// Whether a ratcheted `budget` sits within [`MAX_RATCHET_SLACK`] of the `len` it bounds.
    fn ratchet_slack_verdict(label: &str, len: usize, budget: usize) -> Result<(), String> {
        let slack = budget.saturating_sub(len);
        if slack <= MAX_RATCHET_SLACK {
            return Ok(());
        }
        Err(format!(
            "{label} is {len} bytes and its budget is {budget}: {slack} bytes of slack, over the \
             {MAX_RATCHET_SLACK} allowed. Text moved out and the budget stayed. Lower the budget \
             to {len} (or a little above) in the commit that moved the text out."
        ))
    }

    #[test]
    fn claude_md_and_system_prompt_budgets_have_no_slack() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let system_prompt = root.join(".codescout/system-prompt.md");
        let len = std::fs::metadata(&system_prompt).expect("stat").len() as usize;
        assert!(
            len <= SYSTEM_PROMPT_BYTE_BUDGET,
            ".codescout/system-prompt.md is {len} bytes, over its {SYSTEM_PROMPT_BYTE_BUDGET}-byte \
             budget. It holds only rules no other surface holds: put a new rule's home elsewhere \
             and point to it, or remove as many bytes in the same commit."
        );
        for (label, path, budget) in [
            ("CLAUDE.md", root.join("CLAUDE.md"), CLAUDE_MD_BYTE_BUDGET),
            (
                ".codescout/system-prompt.md",
                system_prompt,
                SYSTEM_PROMPT_BYTE_BUDGET,
            ),
        ] {
            let len = std::fs::metadata(&path).expect("stat").len() as usize;
            if let Err(msg) = ratchet_slack_verdict(label, len, budget) {
                panic!("{msg}");
            }
        }
    }

    #[test]
    fn ratchet_slack_verdict_is_exact_at_the_boundary_and_names_the_new_budget() {
        assert!(ratchet_slack_verdict("f", 1_000, 1_000 + MAX_RATCHET_SLACK).is_ok());
        assert!(
            ratchet_slack_verdict("f", 1_000, 900).is_ok(),
            "over budget is the other test's"
        );
        let msg = ratchet_slack_verdict("f", 1_000, 1_001 + MAX_RATCHET_SLACK)
            .expect_err("one byte past the slack must be refused");
        assert!(msg.contains("Lower the budget to 1000"), "{msg}");
    }

    /// Words of a surface as the shared-passage test compares them: comments dropped, lower
    /// case, backticks gone, split on anything outside `[a-z0-9_./-]`.
    fn surface_words(text: &str) -> Vec<String> {
        let comment = regex::Regex::new(r"(?s)<!--.*?-->").unwrap();
        let text = comment
            .replace_all(text, " ")
            .to_lowercase()
            .replace('`', "");
        let word = regex::Regex::new(r"[a-z0-9_./-]+").unwrap();
        word.find_iter(&text)
            .map(|m| m.as_str().to_string())
            .collect()
    }

    /// Length, in words, of a passage that counts as shared.
    const SHARED_PASSAGE_WORDS: usize = 8;

    fn passages(text: &str) -> std::collections::BTreeSet<String> {
        surface_words(text)
            .windows(SHARED_PASSAGE_WORDS)
            .map(|w| w.join(" "))
            .collect()
    }

    /// Passages that may appear on two instruction surfaces, each with the reason. A passage is
    /// written as it reads; the test normalises it as it does the surfaces.
    const SHARED: &[(&str, &str)] = &[(
        "A pipe that ends in a terminal filter",
        "the name of the pipe rule: iron-laws-detail defines it, progressive-disclosure \
             applies it",
    )];

    /// Every instruction surface an agent receives here, as it receives it: the repository's
    /// instruction files, the rendered server instructions and box card, every guide, and the
    /// top-level memories. Box readmes are left out: a template copies its readme on purpose.
    fn instruction_surfaces() -> Vec<(String, String)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let read = |rel: &str| {
            std::fs::read_to_string(root.join(rel))
                .unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
        };
        let mut surfaces: Vec<(String, String)> = [
            "CLAUDE.md",
            "AGENTS.md",
            ".codescout/system-prompt.md",
            ".codescout/harness.md",
        ]
        .iter()
        .map(|rel| (rel.to_string(), read(rel)))
        .collect();
        surfaces.push((
            "server_instructions".into(),
            build_server_instructions(None, &[]),
        ));
        surfaces.push((
            "codescout box help".into(),
            crate::cli::boxes::core::help_text(root, None, None).expect("box help renders"),
        ));
        for dir in ["src/prompts/guides", ".codescout/memories"] {
            let mut files: Vec<_> = std::fs::read_dir(root.join(dir))
                .unwrap_or_else(|e| panic!("cannot list {dir}: {e}"))
                .map(|e| e.expect("dir entry").path())
                .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "md"))
                .collect();
            files.sort();
            for path in files {
                let rel = path.strip_prefix(root).unwrap().display().to_string();
                // A guide is read as the model reads it: as `build.rs` assembled it. A segment
                // whose text moved into the box is then still seen here.
                let text = if dir == "src/prompts/guides" {
                    let name = path.file_name().expect("a guide has a file name");
                    let assembled = std::path::Path::new(env!("OUT_DIR"))
                        .join("prompts/guides")
                        .join(name);
                    std::fs::read_to_string(&assembled)
                        .unwrap_or_else(|e| panic!("cannot read {}: {e}", assembled.display()))
                } else {
                    read(&rel)
                };
                surfaces.push((rel, text));
            }
        }
        surfaces
    }

    /// What [`instruction_surfaces_share_no_unlisted_passage`] reports for `surfaces`: one line per
    /// surface pair that shares an unlisted passage, and one per `shared` entry that matched
    /// nothing. Empty means clean.
    fn shared_passage_problems(
        surfaces: &[(String, String)],
        shared: &[(&str, &str)],
    ) -> Vec<String> {
        let mut owners: std::collections::BTreeMap<String, std::collections::BTreeSet<&str>> =
            Default::default();
        for (name, text) in surfaces {
            for passage in passages(text) {
                owners.entry(passage).or_default().insert(name.as_str());
            }
        }
        let allowed: Vec<std::collections::BTreeSet<String>> =
            shared.iter().map(|(text, _)| passages(text)).collect();
        let mut used = vec![false; shared.len()];
        let mut by_pair: std::collections::BTreeMap<String, Vec<&str>> = Default::default();
        for (passage, names) in &owners {
            if names.len() < 2 {
                continue;
            }
            if let Some(i) = allowed.iter().position(|a| a.contains(passage)) {
                used[i] = true;
                continue;
            }
            let pair = names.iter().copied().collect::<Vec<_>>().join(" | ");
            by_pair.entry(pair).or_default().push(passage.as_str());
        }
        let mut problems: Vec<String> = by_pair
            .iter()
            .map(|(pair, found)| {
                format!(
                    "{pair}: {} shared passage(s), e.g. \"{}\"",
                    found.len(),
                    found[0]
                )
            })
            .collect();
        for (i, (text, _)) in shared.iter().enumerate() {
            if allowed[i].is_empty() {
                problems.push(format!(
                    "SHARED entry is under {SHARED_PASSAGE_WORDS} words, so it matches nothing: {text:?}"
                ));
            } else if !used[i] {
                problems.push(format!(
                    "SHARED entry no longer appears on two surfaces; remove it: {text:?}"
                ));
            }
        }
        problems
    }

    /// A rule stated on two instruction surfaces drifts: one copy is edited and the other keeps
    /// the old rule, and nothing reports it. This finds a passage of eight words or more that two
    /// surfaces share. The remedy is one home and a pointer, or an entry in [`SHARED`] that says
    /// why both copies must exist. An entry that no longer matches anything is reported too, so
    /// the list cannot hold stale permissions.
    ///
    /// It sees copies, not paraphrases: a rule restated in other words passes. The
    /// `tracker-hygiene` sweep is the place for that class.
    #[test]
    fn instruction_surfaces_share_no_unlisted_passage() {
        let problems = shared_passage_problems(&instruction_surfaces(), SHARED);
        assert!(
            problems.is_empty(),
            "instruction surfaces repeat each other:\n  {}\n\nKeep the rule on the one surface \
             that reaches its reader first and point to it from the other, or add \
             (passage, reason) to SHARED in src/prompts/mod.rs when both copies must exist.",
            problems.join("\n  ")
        );
    }

    /// The three verdicts on synthetic surfaces: a copy is reported with both names, a listed copy
    /// passes, and a listed passage that no surface shares is reported as stale. Case, backticks
    /// and comments do not hide a copy.
    #[test]
    fn shared_passage_problems_reports_a_copy_a_listed_copy_and_a_stale_entry() {
        let rule = "Run the gate before every commit because the order of its lanes matters";
        let surfaces = vec![
            ("a.md".to_string(), format!("# A\n\n{rule}.\n")),
            (
                "b.md".to_string(),
                format!("Intro.\n`{}` <!-- note -->\n", rule.to_uppercase()),
            ),
            (
                "c.md".to_string(),
                "Nothing in common with the others here at all.".to_string(),
            ),
        ];
        let copy = shared_passage_problems(&surfaces, &[]);
        assert_eq!(copy.len(), 1, "{copy:?}");
        assert!(copy[0].starts_with("a.md | b.md:"), "{copy:?}");

        assert!(shared_passage_problems(&surfaces, &[(rule, "why")]).is_empty());

        let stale = "this passage is on no surface at all anywhere";
        let report = shared_passage_problems(&surfaces, &[(rule, "why"), (stale, "why")]);
        assert_eq!(report.len(), 1, "{report:?}");
        assert!(report[0].contains("remove it"), "{report:?}");

        let short = shared_passage_problems(&surfaces, &[(rule, "why"), ("too short", "why")]);
        assert!(short[0].contains("under 8 words"), "{short:?}");
    }

    /// The bug template must state every token `doctor`'s fix-anchor check
    /// enforces, because a session writing a bug record reads the template and never the check.
    /// The grammar lives in the repo's template, not in the `tracker-conventions` guide, because
    /// the bug-file procedure is the repo's (see
    /// `tracker_conventions_names_no_repo_specific_artifact_kind`).
    ///
    /// `doctor`'s `terminal_status_without_fix_anchor` refuses records lacking a
    /// `## Fix provenance` pointer. A template that says to record a SHA and a patch-id without
    /// saying where or in what shape produces records written to its spec that the check flags.
    ///
    /// **This is the cheap half of a cross-surface contract, and it is only available because
    /// both halves are in one repo.** The same shape across a repo boundary —
    /// `principal-stamp.mjs`'s key against `session_key::PRINCIPAL_ARG_KEY` — can be checked
    /// only on a machine holding both checkouts, and is enforced by no gate anywhere. Here the
    /// enforcer and the documentation compile together, so the coupling costs one test.
    ///
    /// **Tokens, not prose.** Asserting the guide still NAMES each token reds on the block
    /// going missing, or the format changing in
    /// `doctor.rs` without the guide following, while leaving every rewording free. Pinning
    /// sentences here would red on legitimate edits, which is the failure mode
    /// § *Testing Discipline* names for remedy text.
    ///
    /// **What it deliberately does NOT check:** that the guide's description is CORRECT. A
    /// token present beside a wrong explanation passes. That half is unreachable from a string
    /// search and is left to review rather than faked with a stricter-looking assertion.
    #[test]
    fn bug_template_states_the_fix_anchor_grammar_doctor_enforces() {
        let guide = include_str!("../../docs/issues/_TEMPLATE.md");
        // Every token is a literal the checker or its parser depends on:
        // `structured_fix_pointers` strips exactly the two bullet prefixes, the heading is
        // what the refusal text names, and `no_fix_commit` is the frontmatter escape that
        // discharges the check for a record that closed without a commit.
        for &token in &[
            "## Fix provenance",
            "- **SHA:**",
            "- **patch-id:**",
            "no_fix_commit",
        ] {
            assert!(
                guide.contains(token),
                "docs/issues/_TEMPLATE.md no longer states `{token}`, which doctor's \
                 terminal_status_without_fix_anchor enforces. A session writing a bug record \
                 reads the template and never the check, so without the token the check \
                 enforces a format the template does not teach"
            );
        }
    }
    #[test]
    fn box_template_issues_states_the_fix_anchor_grammar_doctor_enforces() {
        let template = include_str!("../cli/boxes/templates/issues/readme.md");
        // The same four literals as `bug_template_states_the_fix_anchor_grammar_doctor_enforces`,
        // for a box entry: a session closing one reads the readme of its box and never the check.
        for &token in &[
            "## Fix provenance",
            "- **SHA:**",
            "- **patch-id:**",
            "no_fix_commit",
        ] {
            assert!(
                template.contains(token),
                "src/cli/boxes/templates/issues/readme.md no longer states `{token}`, which the closing \
             check of doctor enforces for a box entry whose entry_kind is bug"
            );
        }
    }

    /// The `tracker-conventions` guide holds the mechanics every repo shares and names no
    /// artifact kind that one repo's pattern defines. Its bug-file procedure (where the file
    /// lives, its frontmatter and status vocabulary, the claim call, the triggers, the fix
    /// provenance shape, when it archives) belongs to `docs/issues/_TEMPLATE.md`, which the
    /// repo owns: another repo keeps bugs elsewhere, in another shape, or not at all.
    ///
    /// The guide is also fetched whole by a session that has no bug in front of it, so every
    /// byte of issue procedure there is read by a session that does not need it.
    ///
    /// The needles are tokens a bug-file section cannot avoid, not a word list. A rule that is
    /// not repo-specific (move an artifact through the catalog, stage both halves, re-point the
    /// citations) names none of them. To add repo-specific procedure, put it in the repo's own
    /// template and leave a pointer in `CLAUDE.md`, not here.
    #[test]
    fn tracker_conventions_names_no_repo_specific_artifact_kind() {
        let guide = assembled!("guides/tracker-conventions.md");
        for needle in [
            "docs/issues",
            "_TEMPLATE",
            "kind: bug",
            "bug file",
            "Bug files",
        ] {
            assert!(
                !guide.contains(needle),
                "tracker-conventions names `{needle}`: a repo-specific artifact kind. Its \
                 procedure belongs in that repo's own template (codescout: \
                 docs/issues/_TEMPLATE.md), not in a guide every repo and every session reads"
            );
        }
    }
    /// Every guide is served to every repo that runs codescout, so none may name a path,
    /// file or Rust field that exists only in codescout's own checkout. Such a name dangles
    /// in another repo, and the session that reads it cannot tell it from a real instruction.
    ///
    /// What belongs to this repo goes to `docs/conventions/<topic>-derivations.md`, with the
    /// removed wording kept verbatim. A path the server itself defines is not repo-specific
    /// (`docs/trackers/` and `docs/augmentations`, both constants in `src/librarian`), and
    /// neither is the product manual, so none of those is a needle.
    ///
    /// The list names the places this repo's own text leaked from, not every possible leak.
    /// When a new leak is found, add its token here and move the text out.
    #[test]
    fn no_guide_names_a_path_or_field_only_this_repo_has() {
        const NEEDLES: &[&str] = &[
            "docs/conventions/",
            "docs/templates/",
            "docs/issues",
            "docs/adrs/",
            "docs/superpowers/",
            "docs/research/",
            "src/tools/",
            "src/librarian/",
            "src/util/",
            "src/main.rs",
            "src/server.rs",
            "src/prompts/",
            "sidecar_write_through",
            "docs/manual/",
            "docs/RELEASE.md",
            "resume-*",
            "path_note_emitted_since_activation",
            "code-explorer",
        ];
        for &topic in crate::prompts::GUIDE_TOPICS {
            let body = crate::prompts::topic_body(topic).expect("guide registered");
            for needle in NEEDLES {
                assert!(
                    !body.contains(needle),
                    "guide `{topic}` names `{needle}`, which exists only in codescout's own \
                     checkout. Move the text to docs/conventions/{topic}-derivations.md and \
                     keep the generic rule in the guide"
                );
            }
        }
    }

    /// Agent text names the box layout, `docs/boxes/<box>/<collection>/`, and nothing of the
    /// lifecycle folders a repository on the old layout keeps until `codescout box migrate`
    /// moves it: a path into them dangles after the move, and the agent that follows it reads
    /// an empty folder as "no box".
    ///
    /// The scope is the files an agent reads without being asked to: every file under
    /// `src/prompts/` (the guides, `source.md`, the builders), the harness index and system
    /// prompt of `.codescout/`, and `CLAUDE.md`. This file is skipped, because it names the
    /// needles.
    #[test]
    fn no_agent_text_names_the_lifecycle_folders() {
        const NEEDLES: &[&str] = &[
            "docs/trackers/ledgers",
            "docs/trackers/streams",
            "docs/trackers/temp",
            "ledgers, streams or temp",
        ];
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("read a folder of src/prompts") {
                let path = entry.expect("a folder entry").path();
                if path.is_dir() {
                    walk(&path, out);
                } else {
                    out.push(path);
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let this_file = root.join(file!());
        let mut files = vec![
            root.join(".codescout/harness.md"),
            root.join(".codescout/system-prompt.md"),
            root.join("CLAUDE.md"),
        ];
        walk(&root.join("src/prompts"), &mut files);
        assert!(
            files.contains(&root.join("src/prompts/guides/tracker-conventions.md")),
            "the walk of src/prompts missed the guides: {files:?}"
        );
        let mut hits = Vec::new();
        for file in files.iter().filter(|f| **f != this_file) {
            let bytes = std::fs::read(file)
                .unwrap_or_else(|e| panic!("{} cannot be read: {e}", file.display()));
            let text = String::from_utf8_lossy(&bytes);
            for (n, line) in text.lines().enumerate() {
                for needle in NEEDLES {
                    if line.contains(needle) {
                        let rel = file.strip_prefix(root).unwrap_or(file);
                        hits.push(format!("{}:{}: {needle}", rel.display(), n + 1));
                    }
                }
            }
        }
        assert!(
            hits.is_empty(),
            "agent text names the old lifecycle folders; name docs/boxes/<box>/<collection>/ \
             or the address <box>/<collection> instead:\n{}",
            hits.join("\n")
        );
    }

    /// Retired tool names must not survive as CALL FORMS in the reader-facing docs.
    ///
    /// A hand-enumerated sweep reports the surfaces it changed, never the ones it missed
    /// (`IC-18`), and `tests/doc_tool_refs.rs` is blind here two independent ways: its
    /// `a_documented_call_names_a_live_tool` skips every token without an underscore
    /// (`artifact` has none, so `artifact(` is never checked), and `present_tense_surfaces()`
    /// walks neither `docs/architecture/`, `docs/conventions/` nor `docs/adrs/`.
    ///
    /// **Call forms only, and that restriction is the whole design.** A denylist over bare
    /// names is unusable on this corpus, because a doc legitimately NAMES a retired tool in
    /// four different ways that all have to keep working:
    ///
    /// - historical migration records — `docs/manual/src/concepts/librarian-tools-collapse.md`
    ///   documents a collapse in `artifact_event {action: "create"}` brace form;
    /// - dated measurements — "Probed 2026-08-28: … returns *not found*";
    /// - Rust paths that resolve — a module file can keep a retired tool's name;
    /// - raw usage data — `src/prompts/shape_census.txt` counts calls under their old names.
    ///
    /// A call form (`name(`) is none of those. It is a claim that this is how you invoke the
    /// tool today, which is false for a retired tool.
    ///
    /// **A root is chosen by how often an agent reads it without being asked to**, not by
    /// which directories a sweep touched. By that measure `.codescout/memories/` beats every
    /// other root: named in every session-start banner, with the model instructed to read
    /// the memories before exploring. A tool inventory there is the worst file to be wrong,
    /// because its entire purpose is to be believed about which tools exist.
    ///
    /// `CHANGELOG.md` is excluded: its released sections are a historical record by
    /// construction, and its Unreleased section may name both sides of a rename.
    #[test]
    fn reader_docs_contain_no_retired_call_forms() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        // Every retired name, as the caller would write it. `artifact(` carries the paren for
        // the same reason RETIRED_CALLS does: "artifact" is still the correct noun.
        const RETIRED_CALLS: &[&str] = &[
            "artifact(",
            "artifact_event(",
            "artifact_augment(",
            "artifact_refresh(",
            "read_markdown(",
            "edit_markdown(",
            "index(action",
            "onboarding(",
        ];
        const ROOTS: &[&str] = &[
            "docs/manual/src",
            "docs/architecture",
            "docs/conventions",
            "docs/boxes/knowledge/adr",
            "src/prompts/guides",
            // The prompt texts that moved into the box: `build.rs` puts them in the guides and
            // in `source.md`, so a retired call form there reaches a model.
            "docs/boxes/context-engineering/composition/files",
            // The memory store — see the read-frequency note above.
            // One root covers all three tiers: `.codescout/memories/`,
            // `.codescout/projects/*/memories/` (per-sub-project), and, on a developer's
            // machine only, the gitignored `.codescout/private-memories/`. That last tier
            // is why this is one root rather than three: it has ZERO tracked files, so a
            // per-root non-vacuity assertion naming it would fail on every clone and in CI.
            // Folded in here, it is scanned when present and costs nothing when absent.
            // The one exception is `resident-private/`, local experiment evidence that is
            // skipped by `collect_reader_docs`: see `the_reader_docs_gate_skips_local_evidence_and_nothing_else`.
            ".codescout",
        ];
        const FILES: &[&str] = &[
            "CLAUDE.md",
            "README.md",
            "CONTRIBUTING.md",
            "docs/TAXONOMY.md",
            "docs/PROGRESSIVE_DISCOVERABILITY.md",
            "docs/PROBES.md",
            "docs/RELEASE.md",
            "docs/ROADMAP.md",
            "docs/TEAM-ONBOARDING.md",
            "src/prompts/source.md",
            "src/prompts/README.md",
            // The bug-file template, and ONLY the template — never `docs/issues/` as a root.
            // A bug file quotes retired call forms as evidence, so the directory is a
            // historical record and rooting it here would red permanently. The template is
            // the opposite: it is prescriptive, copied verbatim into every new bug file, so
            // a stale call form in it propagates itself once per bug.
            "docs/issues/_TEMPLATE.md",
            // The session-log template — same "prescriptive, copied verbatim" reasoning as
            // the bug template above.
            "docs/templates/session-log.md",
        ];

        let mut paths: Vec<std::path::PathBuf> = Vec::new();
        for r in ROOTS {
            let before = paths.len();
            collect_reader_docs(&root.join(r), &mut paths);
            // PER-ROOT non-vacuity, and it is deliberately not a total.
            //
            // A single `paths.len() > N` floor decays: as the corpus grows it stops catching a
            // root renamed away. This asserts the property that actually matters and does not
            // drift: every root contributes.
            assert!(
                paths.len() > before,
                "ROOTS entry '{r}' matched no .md files — the scan is not reading what it claims. \
                 A renamed or moved directory silently empties this gate, and both assertions \
                 below are `is_empty()`, which is monotone under removal: an empty corpus \
                 produces exactly the silence they assert."
            );
        }
        for f in FILES {
            let p = root.join(f);
            if p.exists() {
                paths.push(p);
            }
        }

        let mut bad: Vec<String> = Vec::new();
        for p in &paths {
            let Ok(text) = std::fs::read_to_string(p) else {
                continue;
            };
            let rel = p.strip_prefix(root).unwrap_or(p).display().to_string();
            for (n, line) in text.lines().enumerate() {
                for &call in RETIRED_CALLS {
                    if line.contains(call) {
                        bad.push(format!("  {rel}:{}  `{call}`  {}", n + 1, line.trim()));
                    }
                }
            }
        }

        assert!(
            bad.is_empty(),
            "{} retired call form(s) in reader-facing docs:\n{}\n\n\
             These say \"this is how you invoke the tool\", and the tool does not exist. \
             `artifact(` → `doc(`; `artifact_event(action=\"list\")` → \
             `doc(action=\"event_list\")`; `artifact_augment(id, prompt=…)` → \
             no replacement (an augmentation is a sidecar file, and `doc(action=\"augment\")` is refused); \
             `artifact_refresh(` has no replacement; \
             `read_markdown(` → `read_file(`; `edit_markdown(` → `edit_file(`.\n\n\
             To MENTION a retired form (a translation note, a migration record), write it \
             without the paren — `read_markdown`, not `read_markdown(`. That is the escape \
             hatch, and it is deliberate: this gate is about invocation claims, not vocabulary.",
            bad.len(),
            bad.join("\n")
        );
    }
    /// Every `.md` file under `dir`, for the reader-docs gate. Skips any directory named
    /// `resident-private`: see the test below.
    fn collect_reader_docs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n == "resident-private") {
                    continue;
                }
                collect_reader_docs(&p, out);
            } else if p.extension().is_some_and(|x| x == "md") {
                out.push(p);
            }
        }
    }

    /// `.codescout/resident-private/` holds local, gitignored evidence from experiment runs, and
    /// it includes whole copies of repo doc trees. The reader-docs gate must not read it: those
    /// copies carry retired call forms by design, and no reader of this repo ever sees
    /// them. Only the directory NAME is skipped, at any depth,
    /// so a doc directory that merely starts with the same letters is still scanned.
    #[test]
    fn the_reader_docs_gate_skips_local_evidence_and_nothing_else() {
        let tmp = tempfile::tempdir().unwrap();
        let write = |rel: &str| {
            let p = tmp.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        };
        write("memories/kept.md");
        write("memories/sub/kept-too.md");
        write("memories/notes.txt");
        write("resident-private/run/copied.md");
        write("memories/resident-private/nested.md");
        write("resident-private-notes/kept-by-name.md");

        let mut found = Vec::new();
        collect_reader_docs(tmp.path(), &mut found);
        let mut rel: Vec<String> = found
            .iter()
            .map(|p| {
                p.strip_prefix(tmp.path())
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        rel.sort();
        assert_eq!(
            rel,
            [
                "memories/kept.md",
                "memories/sub/kept-too.md",
                "resident-private-notes/kept-by-name.md",
            ],
            "the gate must skip `resident-private` at any depth, ignore non-markdown files, and \
             keep every other directory"
        );
    }

    /// Every byte-budget gate must be NAMED in `src/prompts/README.md` — the reader doc an
    /// author of a guide or a prompt surface actually opens before editing one. The three byte
    /// budgets that govern these surfaces are `MAX_DECLARED_SECTION_BYTES`
    /// (`src/prompts/guide_index.rs`), the `CEILING` enforced by
    /// `a_p50_session_stays_under_the_committed_emission_byte_ceiling` (`src/server.rs`) and
    /// `TOOL_SURFACE_CHAR_BUDGET`. A budget named only in the panic message of the test that
    /// enforces it is learned by an author only after spending it.
    ///
    /// **This gate is a name-to-documentation check, not a prose pin, and that distinction
    /// is load-bearing.** Asserting that the README "mentions the p50 ceiling" in some
    /// specific wording reds on every rewording of that prose — monotone under a rewrite
    /// that changes nothing about whether the bound is documented. Asserting that each
    /// known budget's constant or enforcing-test name appears *somewhere* in the file
    /// survives a rewording and reds on a budget gate whose name is not written down
    /// anywhere in the reader doc.
    ///
    /// **Its ceiling, named rather than hidden:** the list below is hand-maintained. A
    /// fourth budget gate added to `src/server.rs` or `src/prompts/guide_index.rs`
    /// without a matching entry here does not fail this test — there is no attribute or
    /// naming convention this test can scan for to recognize "a byte-budget gate" in
    /// general, so completeness rests on whoever adds the next one also adding it to
    /// `BUDGET_GATES`. What this test DOES catch: a name added here whose documentation
    /// is missing.
    #[test]
    fn byte_budget_gates_are_named_in_the_prompts_readme() {
        // (constant or enforcing-test name, where it lives) — one entry per known
        // byte-budget gate. Add a line here when you add a budget gate elsewhere.
        // cap-class: NOT_A_CAP — fixture data for a documentation-completeness
        // check; it names other budgets' constants and locations, it does not
        // itself bound anything a caller receives.
        const BUDGET_GATES: &[(&str, &str)] = &[
            (
                "MAX_DECLARED_SECTION_BYTES",
                "src/prompts/guide_index.rs — declared_sections_are_within_the_size_cap",
            ),
            (
                "a_p50_session_stays_under_the_committed_emission_byte_ceiling",
                "src/server.rs — guide_hint_tests::a_p50_session_stays_under_the_committed_emission_byte_ceiling",
            ),
            (
                "TOOL_SURFACE_CHAR_BUDGET",
                "src/server.rs — tests::tool_surface_under_budget",
            ),
        ];

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let readme = std::fs::read_to_string(root.join("src/prompts/README.md"))
            .expect("src/prompts/README.md must exist");

        let missing: Vec<String> = BUDGET_GATES
            .iter()
            .filter(|(needle, _)| !readme.contains(needle))
            .map(|(needle, location)| format!("  `{needle}` ({location})"))
            .collect();

        assert!(
            missing.is_empty(),
            "{} byte-budget gate name(s) not found anywhere in src/prompts/README.md:\n{}\n\n\
             A budget whose name is not written down in the reader doc is published only to \
             whoever trips its failure string. \
             Add a subsection (or a row) naming the constant and the enforcing test.",
            missing.len(),
            missing.join("\n")
        );
    }

    /// The prescriptive ledger recipes must teach `append_entry`'s ONE-CALL form —
    /// `index_row` + `index_after_line` — and never the two-call form.
    ///
    /// **This is a retired PROTOCOL, not a retired tool name, which is why
    /// `reader_docs_contain_no_retired_call_forms` above walks both these files and cannot
    /// see it.** That gate scans for names of tools that no longer exist; every call form
    /// here names `doc(action="append_entry")`, which exists and is correct. What goes stale
    /// is the number of calls the recipe tells you to make — invisible to a name-based scan.
    ///
    /// A recipe that prescribes append-then-add-the-row produces index-less entries. The
    /// parameters are in the served tool schema, but the defect is **rank, not coverage**: a
    /// worked example is read at call-composition time and a schema is not.
    ///
    /// **Population: prescriptive surfaces only**, for the same reason the gate above
    /// excludes `docs/issues/` — a bug file quotes the retired protocol as evidence, so
    /// rooting the directory here would red permanently.
    ///
    /// **What this CANNOT tell you, stated because both halves look stronger than they
    /// are.** The absence half is monotone under removal — deleting the recipe outright
    /// satisfies it — and the presence half is monotone under widening, so a sentence
    /// reading "never pass `index_row`" satisfies that one. Paired, they catch reverting to
    /// the two-call form and dropping the recipe, and they do **not** check the recipe is
    /// correct. Nothing here reaches `index_after_line`'s two silent failure modes — a
    /// non-unique anchor writes the row into the wrong table, a non-existent one writes
    /// nothing and allocates no id — which live in prose
    /// (`knowledge-context-injection-session-log:F-9`).
    ///
    /// **The needles are plain phrases; the retired protocol is not**, carrying `**` emphasis
    /// and a line wrap mid-phrase. Hence the normalization below: without it the absence half
    /// misses the stale rows, and `mutation-probe.sh` (revert the template to the two-call
    /// form) leaves the test green. A phrase-shaped needle over prose is a line-oriented
    /// instrument aimed at something that is not lines (`knowledge-context-injection-session-log:F-8`).
    #[test]
    fn prescriptive_recipes_teach_append_entrys_one_call_form() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));

        // Matched against a lowercased copy, so these are lowercase.
        const RETIRED_PROTOCOL: &[&str] = &["add the index row after", "then add the index"];
        // `snapshot_anchor` is required because `append_entry.rs`'s `(Some(row), None)` arm
        // defers to the artifact's own declared anchor (`knowledge-context-injection-session-log:F-10`).
        // A recipe naming only the per-call anchor tells a reader the parameter is unusable
        // alone, which is false and is the more ergonomic route — a declared anchor lands
        // every row at the block's tail with nobody choosing an anchor per call.
        const REQUIRED: &[&str] = &["index_row", "index_after_line", "snapshot_anchor"];

        // Both in-repo surfaces are re-served rather than merely read: the template is
        // copied verbatim into every new ledger (including its anchor HTML comment, which
        // reaches a reader who opens nothing else), and TAXONOMY is the one-page index
        // CLAUDE.md tells every session to start at.
        let files: Vec<std::path::PathBuf> = vec![
            root.join("docs/templates/session-log.md"),
            root.join("docs/TAXONOMY.md"),
        ];

        let mut bad: Vec<String> = Vec::new();
        for p in &files {
            let text = std::fs::read_to_string(p)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", p.display()));
            let rel = p.strip_prefix(root).unwrap_or(p).display().to_string();

            // NON-VACUITY, per file, and keyed on the subject rather than on a byte floor:
            // a file that no longer mentions `append_entry` is no longer the recipe surface
            // this gate claims to police, and it would satisfy every `contains` below by
            // holding nothing at all.
            assert!(
                text.contains("append_entry"),
                "{rel} never mentions `append_entry` — it is not the recipe surface this \
                 gate names, and an emptied or moved file passes the assertions below in \
                 silence."
            );

            // NORMALIZE BEFORE MATCHING. The retired protocol is written as `**Then**\n> add the
            // Index …` — bold markers and a line wrap sit inside the phrase — and TAXONOMY's
            // F-N row writes `*after*`, so a raw `contains` over these files misses it.
            // Collapsing emphasis, backticks, blockquote markers and all whitespace runs is
            // what makes the phrase expressible at all — the same line-oriented blind spot
            // `mutation-probe.sh` documents at :95-103 for `grep -c`.
            let norm = text
                .chars()
                .map(|c| match c {
                    '*' | '`' | '_' | '>' | '#' => ' ',
                    c => c,
                })
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            for &needle in RETIRED_PROTOCOL {
                if norm.contains(needle) {
                    bad.push(format!("  {rel}  teaches the two-call form: \"{needle}\""));
                }
            }
            for &param in REQUIRED {
                if !text.contains(param) {
                    bad.push(format!("  {rel}  never names `{param}`"));
                }
            }
        }

        assert!(
            bad.is_empty(),
            "{} append_entry recipe defect(s):\n{}\n\n\
             Passed `index_row` + `index_after_line`, `doc(action=\"append_entry\")` writes the \
             section, the ledger's high-water mark AND the index row in one `fs::write`, with \
             `{{id}}` substituted server-side. A row needs an anchor from somewhere — \
             `index_after_line` per call, or a `snapshot_anchor` declared on the artifact, \
             after which `index_row` goes alone. A recipe omitting them \
             leaves a complete, index-less entry on disk between two calls — and `git add \
             <path>` stages whole files, so a peer committing that ledger captures it.\n\n\
             To MENTION the retired protocol (a migration note, a bug file quoting it), keep it \
             out of these files: they are prescriptive and copied verbatim.",
            bad.len(),
            bad.join("\n")
        );
    }

    /// Retired tool names must not survive as CALL FORMS in RUNTIME strings — the text
    /// codescout hands an agent while it runs.
    ///
    /// **This is the surface the other gates cannot reach, and it is the one an agent reads
    /// most often.** `reader_docs_contain_no_retired_call_forms`,
    /// `claude_md_contains_no_deprecated_tool_names`,
    /// `guide_bodies_contain_no_deprecated_tool_names` and
    /// `prompt_surfaces_reference_only_real_tools` all walk PROSE. Not one walks a `hint`,
    /// an error message, or a `next_step` literal, and a stale call form there has the binary
    /// tell agents to call a tool it does not register.
    ///
    /// **Two cuts define the population.**
    ///
    /// - **From the first `#[cfg(test)]` onward is dropped.** A test literal is not a string
    ///   any agent receives: an inert fixture pins nothing about the runtime, and this gate must
    ///   not demand a change to one.
    ///   `tests.rs` files are skipped wholesale for the same reason — being included through
    ///   a `#[cfg(test)] mod`, they carry no marker of their own for the cut to find.
    /// - **Comment lines are skipped, and the cost is named here rather than hidden.** A
    ///   comment is not a string an agent receives at runtime. The price is that a stale
    ///   `///` naming `artifact(find, …)` will NOT red this gate.
    ///
    /// **The three exclusions below are `artifact(`'s alone.** The other five retired names
    /// collide with nothing in this tree. `artifact` collides with three live things at once,
    /// and each exclusion comes from RUNNING the scan and reading what it flags:
    ///
    /// - **word boundary** — `embed_artifact(`, `list_for_artifact(`,
    ///   `timeline_for_artifact(`, `is_main_checkout_artifact(` are live functions.
    /// - **`artifact(s)`** — English pluralisation, which runtime messages in this crate
    ///   use (`"{n} artifact(s) without a vector"`).
    /// - **`ON artifact(` / `REFERENCES artifact(`** — SQL DDL naming the `artifact` TABLE,
    ///   which keeps its name.
    ///
    /// The `find.rs` line floor below is a PER-MEMBER assertion on purpose. A total-lines
    /// floor is monotone under a `#[cfg(test)]` moving up in any one file: coverage of that
    /// file would vanish while the total stayed comfortable. `find.rs` carries many runtime
    /// strings, so it is the one whose coverage is asserted by name.
    #[test]
    fn runtime_strings_contain_no_retired_call_forms() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        const RETIRED_CALLS: &[&str] = &[
            "artifact(",
            "artifact_event(",
            "artifact_augment(",
            "artifact_refresh(",
            "read_markdown(",
            "edit_markdown(",
            "index(action",
            "onboarding(",
        ];
        // The witness file. Its `#[cfg(test)]` sits at ~1107, so a
        // healthy scan reads ~1100 lines of it; 900 leaves room for ordinary edits while
        // still failing loudly if the cut migrates to the top of the file.
        const WITNESS: &str = "src/librarian/tools/find.rs";
        const WITNESS_MIN_LINES: usize = 900;

        fn is_word(c: char) -> bool {
            c.is_alphanumeric() || c == '_'
        }

        fn walk_rs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk_rs(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs")
                    && p.file_name().is_some_and(|n| n != "tests.rs")
                {
                    out.push(p);
                }
            }
        }

        let mut paths: Vec<std::path::PathBuf> = Vec::new();
        walk_rs(&root.join("src"), &mut paths);
        assert!(
            paths.len() > 100,
            "the scan found only {} .rs file(s) under src/ — it is not reading what it \
             claims. The violation assertion below is `is_empty()`, which is monotone under \
             removal: an empty corpus produces exactly the silence it asserts.",
            paths.len()
        );

        let mut bad: Vec<String> = Vec::new();
        let mut witness_lines = 0usize;

        for p in &paths {
            let Ok(text) = std::fs::read_to_string(p) else {
                continue;
            };
            let rel = p
                .strip_prefix(root)
                .unwrap_or(p)
                .display()
                .to_string()
                .replace('\\', "/");
            // The table of retired names holds the forms as data, and tells no agent to call one.
            if rel == "src/prompts/retired_names.rs" {
                continue;
            }
            let mut scanned = 0usize;
            for (n, line) in text.lines().enumerate() {
                if line.contains("#[cfg(test)]") {
                    break;
                }
                scanned += 1;
                let t = line.trim_start();
                if t.starts_with("//") || t.starts_with('*') {
                    continue;
                }
                for &call in RETIRED_CALLS {
                    let mut from = 0usize;
                    while let Some(hit) = line[from..].find(call) {
                        let idx = from + hit;
                        let boundary =
                            idx == 0 || !line[..idx].chars().next_back().is_some_and(is_word);
                        let pre = line[..idx].trim_end();
                        let post = &line[idx + call.len()..];
                        let plural = post.starts_with("s)");
                        let sql = pre.ends_with("ON") || pre.ends_with("REFERENCES");
                        if boundary && !plural && !sql {
                            bad.push(format!("  {rel}:{}  `{call}`  {}", n + 1, line.trim()));
                            break;
                        }
                        from = idx + 1;
                    }
                }
            }
            if rel == WITNESS {
                witness_lines = scanned;
            }
        }

        assert!(
            witness_lines >= WITNESS_MIN_LINES,
            "the witness file `{WITNESS}` contributed only {witness_lines} non-test line(s) \
             (expected >= {WITNESS_MIN_LINES}). Either it moved, or a `#[cfg(test)]` migrated \
             above its runtime strings — in which case this gate silently stopped covering \
             it."
        );

        assert!(
            bad.is_empty(),
            "{} retired call form(s) in RUNTIME strings — text codescout hands an agent:\n{}\n\n\
             An agent that follows one of these emits a call to a tool absent from its own \
             tools/list, and gets a hard unknown-tool error. `artifact(` → `doc(`; \
             `artifact_event(` → `doc(action=\"event_create\"|\"event_list\")`; \
             `artifact_augment(` → `doc(action=\"augment\")`; `artifact_refresh(` has \
             no replacement; `read_markdown(` → `read_file(`; \
             `edit_markdown(` → `edit_file(`.\n\n\
             Three escapes, all deliberate: SQL naming the `artifact` TABLE is exempt when \
             written `ON artifact(` or `REFERENCES artifact(`; English pluralisation \
             `artifact(s)` is exempt; and a historical note belongs in a comment, which this \
             gate does not read.",
            bad.len(),
            bad.join("\n")
        );
    }

    /// The gate's four commands must stay in their documented order, because the
    /// order is load-bearing: the lean lane leaves a binary built without the default
    /// features in the shared `target/`, so ending on it arms a trap for the next session. See
    /// CLAUDE.md § Development Commands.
    ///
    /// Step 1 is `./bundled/fmt-mine.sh`, never bare `cargo fmt`: the gate runs on a shared
    /// checkout, and `cargo fmt` rewrites other sessions' uncommitted Rust. If
    /// the first command reverts to bare `cargo fmt`, this test must red.
    ///
    /// Two traps this test is shaped around:
    ///
    /// 1. **Prefix collision.** `cargo nextest run --workspace` is a prefix of
    ///    `cargo nextest run --workspace --no-default-features`, so a bare-substring
    ///    `find()` for the default lane returns the LEAN lane's offset. An ordering
    ///    assertion built that way compares the lean lane against itself — `n < n`,
    ///    which fails on a correct file, or passes unconditionally if written the
    ///    other way round. Either way it never tests the order. The needles below
    ///    are backtick-DELIMITED; the closing backtick is what discriminates them.
    /// 2. **Repeated mentions.** Both lane forms can appear more than once in CLAUDE.md,
    ///    in prose around the directive, so any whole-file index read is arbitrary. So
    ///    this scopes to the directive sentence FIRST, then asserts order within that
    ///    slice.
    ///
    /// Mutations it must die on:
    /// swapping the last two commands (ordering assertion), deleting the
    /// directive line outright (the `expect` on START), reverting step 1 to
    /// `cargo fmt` (the GATE[0] needle), and dropping
    /// `./scripts/gate.sh` from the head of the directive so it leads with the four
    /// bare commands (also START). That last one is the subtle member: the
    /// four commands would still be present, still in the right order, and every
    /// other assertion here would pass — while the headline
    /// prescribed the form that shares `target/` and so arms the `cli_doc` window for every
    /// other session mid-sequence. Four distinct failures, because "the gate line
    /// is missing" must never read as "the order is fine", and "the order is fine"
    /// must never read as "the prescribed form is safe to follow".
    #[test]
    fn claude_md_gate_lists_its_four_commands_in_the_load_bearing_order() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/CLAUDE.md");
        let claude_md =
            std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"));

        // Scope first — see trap 2 above.
        const START: &str = "**Run `./scripts/gate.sh`";
        const END: &str = "once per release.**";

        let start = claude_md.find(START).unwrap_or_else(|| {
            panic!(
                "CLAUDE.md has no gate directive: expected a run beginning {START:?}. \
                 The gate is the contract every release pays, so if it \
                 moved, move this test with it — do not delete it. Two regressions this \
                 needle catches, and they are different: the directive leads with the four \
                 bare commands instead of the script (the script is the only form that keeps \
                 them out of the shared `target/`, so a headline without it prescribes the \
                 form that arms the window — CLAUDE.md § Observer Blindness position 3), \
                 or the gate line is gone entirely. If step 1 is bare \
                 `cargo fmt`, that is GATE[0] below, not this: it rewrites every peer's \
                 uncommitted Rust."
            )
        });
        let rest = &claude_md[start..];
        let end = rest.find(END).unwrap_or_else(|| {
            panic!("CLAUDE.md's gate directive begins with {START:?} but never reaches {END:?}")
        });
        let directive = &rest[..end];

        // Then order. Sequential cursor: each command must appear AFTER the
        // previous one, which is what makes this an ordering assertion rather than
        // a presence one. A presence check would survive the exact swap this exists
        // to catch.
        const GATE: [&str; 4] = [
            "`./bundled/fmt-mine.sh`",
            "`cargo clippy --workspace --all-targets --features local-embed -- -D warnings`",
            "`--no-default-features`",
            "`cargo nextest run --workspace`",
        ];

        let mut cursor = 0usize;
        for needle in GATE {
            let offset = directive[cursor..].find(needle).unwrap_or_else(|| {
                panic!(
                    "gate directive does not list {needle} after byte {cursor}. \
                     The four commands must appear in GATE order: the formatter, clippy, \
                     lean clippy, the test lane. Directive as found: {directive:?}",
                )
            });
            cursor += offset + needle.len();
        }

        // The gate has one test lane, on default features: the lean set is linted, not run.
        assert!(
            !directive.contains("cargo nextest run --workspace --no-default-features"),
            "gate directive names a lean test lane, which gate.sh does not run. \
             Directive as found: {directive:?}"
        );

        // nextest runs no doctests, so the test lane has a second command, `cargo test --doc`.
        // The sentence a session executes by hand must say so, or it skips them. This is a
        // presence check, not an order check:
        // the doctest step belongs to its lane and is described, not listed as a fifth command.
        assert!(
            directive.contains("`cargo test --doc`"),
            "gate directive does not mention the doctest step `cargo test --doc`; nextest runs \
             no doctests, so a session typing the lanes by hand would skip them. \
             Directive as found: {directive:?}"
        );
    }
    /// The gate's test-lane commands are restated in one more place, the box entry that calls itself
    /// "the executable summary" of `scripts/gate.sh` (the memory `development-commands` points to it).
    /// The order test above reads only `CLAUDE.md`, so that copy can drift unseen. A surface that
    /// names the lean lane must name the current one; the retired lean form is the discriminating
    /// needle, because `cargo test --workspace` occurs legitimately in
    /// `cargo test --workspace --doc`.
    #[test]
    fn live_gate_surfaces_name_the_same_test_lanes_as_claude_md() {
        const SURFACES: [&str; 1] = [
            "docs/boxes/knowledge/reference/the-pre-commit-gate-how-gate-sh-runs-and-why-the-order-of.md",
        ];
        const LANES: [&str; 1] = ["cargo nextest run --workspace"];
        const RETIRED_LEAN: [&str; 2] = [
            "cargo nextest run --workspace --no-default-features",
            "cargo test --workspace --no-default-features",
        ];

        for rel in SURFACES {
            let path = format!("{}/{rel}", env!("CARGO_MANIFEST_DIR"));
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("cannot read {path}: {e}"));
            for lane in LANES {
                assert!(
                    text.contains(lane),
                    "{rel} does not name `{lane}`. The gate's test lanes run under nextest \
                     (CLAUDE.md § Development Commands); update this surface with them."
                );
            }
            for retired in RETIRED_LEAN {
                assert!(
                    !text.contains(retired),
                    "{rel} names a lean test lane `{retired}`; the gate runs one test lane, on \
                     default features, and lints the lean set with clippy."
                );
            }
        }
    }

    /// `scripts/gate.sh` must keep PRINTING what a green run does not cover. Its output is
    /// what a session reads when it decides "green", so the bound lives there.
    ///
    /// Scoped to `echo` lines: the script's comments also name ONNX and `local-embed`, so a
    /// file-wide `contains` would pass with every printed line deleted. Each
    /// needle belongs to one printed line, so deleting any one of those lines reds here.
    ///
    /// The other direction: the guard the script names
    /// must still exist under that name, or the printed line points at nothing.
    #[test]
    fn gate_script_prints_what_green_does_not_cover() {
        let root = env!("CARGO_MANIFEST_DIR");
        let gate = std::fs::read_to_string(format!("{root}/scripts/gate.sh"))
            .unwrap_or_else(|e| panic!("cannot read scripts/gate.sh: {e}"));
        let printed: Vec<&str> = gate
            .lines()
            .filter(|l| l.trim_start().starts_with("echo "))
            .collect();

        const GUARD_FN: &str = "every_declared_feature_has_a_lane_or_a_reason";
        for needle in [
            "server-stack",
            "test-server-stack",
            GUARD_FN,
            "local-embed",
            "--lib --no-default-features",
        ] {
            assert!(
                printed.iter().any(|l| l.contains(needle)),
                "scripts/gate.sh no longer PRINTS {needle:?}.\n\n\
             Green from the gate says nothing about lean tests (clippy compiles them, no lane \
             runs them), about server-stack (cargo rb ships it, \
             no lane compiles it), or about the local ONNX \
             path (clippy compiles it, no test lane runs it). The gate's own output is \
             where a session reads \"green\", so that is where the bound must stay. If you \
             move it, move it somewhere a session running the gate sees, and update this \
             test."
            );
        }

        let lanes = std::fs::read_to_string(format!("{root}/tests/feature_lanes.rs"))
            .unwrap_or_else(|e| panic!("cannot read tests/feature_lanes.rs: {e}"));
        assert!(
            lanes.contains(&format!("fn {GUARD_FN}(")),
            "scripts/gate.sh tells sessions that {GUARD_FN} keeps the server-stack CI lane \
         alive, but tests/feature_lanes.rs no longer defines it. Either it was renamed \
         (update gate.sh) or removed (then the lane is unprotected; fix that first)."
        );
    }

    /// The `get_guide` bodies are the fourth prose surface the model reads:
    /// `prompt_surfaces_reference_only_real_tools` builds its `surfaces` list from
    /// exactly three entries — `server_instructions.md`, `onboarding_prompt.md`,
    /// and `build_system_prompt_draft` — and no guide body appears in it. A guide
    /// is auto-injected into the session on the first call that triggers its
    /// topic, so a stale tool name there reaches the model exactly like one in
    /// `server_instructions` would.
    ///
    /// Denylist, for the same reason as the `CLAUDE.md` gate above: these are
    /// prose. The bodies carry several times more backticked snake_case tokens
    /// than there are real tools, so an allowlist would be mostly non-tool
    /// entries, and the two-way tripwire on that list would make every guide edit
    /// a maintenance event.
    ///
    /// Iterates `GUIDE_TOPICS` rather than a hand-written list, so a new
    /// guide is covered the moment it is registered.
    ///
    /// (I-7 in `docs/trackers/archive/test-escape-hardening.md`.)
    #[test]
    fn guide_bodies_contain_no_deprecated_tool_names() {
        for &topic in crate::prompts::GUIDE_TOPICS {
            let body = crate::prompts::topic_body(topic).unwrap_or_else(|| {
                panic!("GUIDE_TOPICS lists '{topic}' but topic_body returned None")
            });
            for dead in deprecated_tool_names() {
                assert!(
                    !body.contains(dead),
                    "get_guide body '{topic}' references deprecated tool name: {dead}"
                );
            }
        }
    }

    /// Memories that may name a retired tool, each with the reason. An entry that matches nothing
    /// fails [`memories_name_no_retired_tool`], so the list cannot hold stale permissions.
    const MEMORY_RETIRED_TOOL_MENTIONS: &[(&str, &str)] = &[
        (
            "repo-architecture.md",
            "it lists the call forms the tool-surface collapse retired, so no surface reintroduces them",
        ),
    ];

    /// A memory is read as current knowledge, so a retired tool name in one sends the agent to a
    /// call that fails. `semantic_search` sat in two memories for a month after its rename, and
    /// a copy of the tool list in `project-overview` had drifted the same way.
    ///
    /// Memories are prose that names real files (`semantic_search.rs`) and quotes history, so the
    /// plain `contains` of the gates above would refuse correct text. This one matches the forms
    /// that name a tool: the name in backticks, or the name followed by `(`. A memory that must
    /// name a retired tool is listed in [`MEMORY_RETIRED_TOOL_MENTIONS`] with the reason.
    #[test]
    fn memories_name_no_retired_tool() {
        fn collect_md(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("list memory dir") {
                let path = entry.expect("dir entry").path();
                if path.is_dir() {
                    collect_md(&path, out);
                } else if path.is_file()
                    && path.extension().is_some_and(|x| x == "md")
                    && !path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.eq_ignore_ascii_case("readme.md"))
                {
                    out.push(path);
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let legacy_dir = root.join(".codescout/memories");
        let box_dir = root.join("docs/boxes/memories");
        assert!(
            legacy_dir.is_dir() || box_dir.is_dir(),
            "neither .codescout/memories nor docs/boxes/memories exists"
        );
        let mut used = vec![false; MEMORY_RETIRED_TOOL_MENTIONS.len()];
        let mut found = Vec::new();
        let mut files = Vec::new();
        if legacy_dir.is_dir() {
            collect_md(&legacy_dir, &mut files);
        }
        if box_dir.is_dir() {
            collect_md(&box_dir, &mut files);
        }
        files.sort();
        assert!(
            !files.is_empty(),
            "no memory read: the scan would pass over nothing"
        );
        for path in files {
            let file = path.file_name().unwrap().to_string_lossy().to_string();
            let text = std::fs::read_to_string(&path).expect("read memory");
            for dead in deprecated_tool_names() {
                // `artifact(` is listed with its paren because `artifact` is a live noun: only
                // the call form names the tool.
                let named = match dead.strip_suffix('(') {
                    Some(_) => text.contains(dead),
                    None => {
                        text.contains(&format!("`{dead}`")) || text.contains(&format!("{dead}("))
                    }
                };
                if !named {
                    continue;
                }
                match MEMORY_RETIRED_TOOL_MENTIONS
                    .iter()
                    .position(|(f, _)| *f == file)
                {
                    Some(i) => used[i] = true,
                    None => found.push(format!("{file} names `{dead}`")),
                }
            }
        }
        for (i, (file, _)) in MEMORY_RETIRED_TOOL_MENTIONS.iter().enumerate() {
            if !used[i] {
                found.push(format!(
                    "MEMORY_RETIRED_TOOL_MENTIONS lists {file}, which names no retired tool now; remove the entry"
                ));
            }
        }
        assert!(
            found.is_empty(),
            "memories name retired tools:\n  {}\n\nName the live tool, or write the old name without \
             backticks when it is history, or list (memory, reason) in \
             MEMORY_RETIRED_TOOL_MENTIONS.",
            found.join("\n  ")
        );
    }

    // ---------- Y-C: surface roundtrip snapshots (gates I-01) ----------
    //
    // These tests pin the rendered output of the three prompt surfaces built from
    // `source.md`, so any content drift shows as a snapshot diff. Regenerate
    // intentionally with:
    //   UPDATE_PROMPT_SNAPSHOTS=1 cargo test --lib prompt_surfaces

    fn fixture_path(name: &str) -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/prompt_surfaces")
            .join(name)
    }

    fn check_or_update_snapshot(name: &str, current: &str) {
        let path = fixture_path(name);
        if std::env::var("UPDATE_PROMPT_SNAPSHOTS").is_ok() {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).expect("create fixture dir");
            }
            std::fs::write(&path, current).expect("write fixture");
            eprintln!("updated snapshot: {}", path.display());
            return;
        }
        let expected = std::fs::read_to_string(&path).unwrap_or_else(|e| {
            panic!(
                "missing snapshot `{}`: {e}\n\
                 Regenerate with: UPDATE_PROMPT_SNAPSHOTS=1 cargo test --lib prompt_surfaces",
                path.display()
            )
        });
        if expected != current {
            panic!(
                "prompt surface drift in `{name}`\n  \
                 expected: {} bytes\n  \
                 actual:   {} bytes\n\n\
                 If intentional, regenerate with:\n\
                 \x20 UPDATE_PROMPT_SNAPSHOTS=1 cargo test --lib prompt_surfaces\n\n\
                 Otherwise this is a regression — I-01 (and any later prompt-template\n\
                 refactor) must preserve rendered content byte-for-byte.",
                expected.len(),
                current.len()
            );
        }
    }

    #[test]
    fn prompt_surfaces_server_instructions_snapshot() {
        check_or_update_snapshot("server_instructions.md", SERVER_INSTRUCTIONS);
    }

    #[test]
    fn prompt_surfaces_onboarding_snapshot() {
        check_or_update_snapshot("onboarding_prompt.md", RAW_ONBOARDING_PROMPT);
    }

    #[test]
    fn prompt_surfaces_system_prompt_draft_empty_snapshot() {
        let draft = crate::prompts::builders::build_system_prompt_draft(&[], &[], None, None, &[]);
        check_or_update_snapshot("build_system_prompt_draft_empty.md", &draft);
    }
}
/// The `.git` pointer file and the `<gitdir>/HEAD` it names are read by `detect_worktree_info` on
/// every status build; whoever wrote the pointer chose where `HEAD` is.
/// docs/issues/2026-10-20-reads-of-repository-files-that-remain-unbounded-after-the-config-loader-fix.md
#[cfg(all(test, unix))]
mod git_pointer_read_tests {
    use super::*;
    use crate::util::fs::special_file_fixtures::{make_fifo, within_deadline};

    /// `<tmp>/wt/.git` -> `gitdir: <tmp>/main/.git/worktrees/wt`; returns (tmp, wt, admin dir).
    fn linked_worktree() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let wt = tmp.path().join("wt");
        let admin = tmp.path().join("main/.git/worktrees/wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::create_dir_all(&admin).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
        (tmp, wt, admin)
    }

    /// A FIFO (or a link to one) as `HEAD` must not hold the status build. The worktree is still
    /// recognised, with no branch, as for an unreadable `HEAD`.
    #[test]
    fn a_fifo_head_is_no_branch_and_never_a_hang() {
        for linked in [false, true] {
            let (tmp, wt, admin) = linked_worktree();
            if linked {
                let fifo = tmp.path().join("elsewhere-pipe");
                make_fifo(&fifo);
                std::os::unix::fs::symlink(&fifo, admin.join("HEAD")).unwrap();
            } else {
                make_fifo(&admin.join("HEAD"));
            }
            let info = within_deadline("detect_worktree_info, HEAD a FIFO", move || {
                let _keep = tmp;
                detect_worktree_info(&wt)
            })
            .unwrap_or_else(|| panic!("linked={linked}: worktree not detected"));
            assert_eq!(info.branch, None, "linked={linked}");
            assert_eq!(info.name.as_deref(), Some("wt"));
            assert!(info.main_repo.is_some());
        }
    }

    /// Control: a regular `HEAD` names its branch; a detached or missing one names none.
    #[test]
    fn a_regular_head_still_names_the_branch() {
        let (_tmp, wt, admin) = linked_worktree();
        std::fs::write(admin.join("HEAD"), "ref: refs/heads/feat/x\n").unwrap();
        let info = detect_worktree_info(&wt).unwrap();
        assert_eq!(info.branch.as_deref(), Some("feat/x"));
        std::fs::write(admin.join("HEAD"), "0123456789abcdef\n").unwrap();
        assert_eq!(detect_worktree_info(&wt).unwrap().branch, None);
        std::fs::remove_file(admin.join("HEAD")).unwrap();
        assert_eq!(detect_worktree_info(&wt).unwrap().branch, None, "no HEAD");
    }

    /// An oversized `HEAD` under a pointer-named gitdir gives no branch (the worktree is still
    /// recognised). It starts with a valid `ref:` line and is then extended sparse, so only the
    /// length check can refuse it: a plain read finds the branch.
    #[test]
    fn an_oversized_head_is_no_branch() {
        let (_tmp, wt, admin) = linked_worktree();
        std::fs::write(admin.join("HEAD"), "ref: refs/heads/feat/x\n").unwrap();
        assert_eq!(
            detect_worktree_info(&wt).unwrap().branch.as_deref(),
            Some("feat/x"),
            "control"
        );
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(admin.join("HEAD"))
            .unwrap();
        file.set_len(crate::util::fs::MAX_GIT_POINTER_BYTES + 1)
            .unwrap();
        drop(file);
        let info = detect_worktree_info(&wt).unwrap();
        assert_eq!(info.branch, None);
        assert_eq!(info.name.as_deref(), Some("wt"));
    }

    /// The pointer is a regular file (that is checked first), and its size is bounded too. Here it
    /// starts with a valid pointer and is then extended sparse: only the length check refuses it.
    #[test]
    fn an_oversized_dot_git_pointer_is_not_a_worktree() {
        let (_tmp, wt, _admin) = linked_worktree();
        assert!(detect_worktree_info(&wt).is_some(), "control");
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(wt.join(".git"))
            .unwrap();
        file.set_len(crate::util::fs::MAX_GIT_POINTER_BYTES + 1)
            .unwrap();
        drop(file);
        assert!(detect_worktree_info(&wt).is_none());
    }

    /// A `.git` that is a FIFO or a link to one is no worktree (the path check already said so).
    #[test]
    fn a_fifo_dot_git_is_not_a_worktree() {
        let tmp = tempfile::tempdir().unwrap();
        make_fifo(&tmp.path().join(".git"));
        let root = tmp.path().to_path_buf();
        let got = within_deadline("detect_worktree_info, .git a FIFO", move || {
            let _keep = tmp;
            detect_worktree_info(&root)
        });
        assert!(got.is_none());
    }
}

#[cfg(test)]
mod redesign_invariants {
    use super::*;

    /// Maximum **character** length of the static `server_instructions` slice
    /// (`build_server_instructions(None, &[])`).
    ///
    /// Sits below `CLIENT_INSTRUCTIONS_CHAR_LIMIT - CHANNEL_SAFETY_MARGIN` (2000) so the
    /// dynamic `## Project Status` block still has room to arrive. `fit_dynamic_block`
    /// guarantees the *total* never exceeds the channel; this budget is what keeps the
    /// dynamic half from being trimmed to nothing on every session.
    ///
    /// The unit is characters, not bytes: the surface is dense with em-dashes and arrows, so
    /// `String::len()` over-counts it, and the client cuts at a character count.
    ///
    /// If you need to add content, author a `get_guide(topic)` entry and reference it
    /// from the slice — do not raise this number to fit it. It rises only for a harness
    /// change (README § *Caps follow the harness*), and never past the client's cut.
    ///
    /// **THIS IS NOT THE TIGHTEST BOUND, AND PASSING IT PROVES LITTLE.** The binding
    /// constraint is `the_tier_split_leaves_real_headroom_in_the_persistent_channel`,
    /// which renders the *whole* surface — static slice plus the worst ordinary dynamic
    /// block (worktree banner + 18 memories) — and requires ≥120 chars still free inside
    /// `CLIENT_INSTRUCTIONS_CHAR_LIMIT - CHANNEL_SAFETY_MARGIN`. That dynamic block costs
    /// ~170 chars, so the static slice's real ceiling is ≈**1710**: this constant is ~190
    /// looser than the bound that actually fails.
    ///
    /// Check BOTH before sizing anything: headroom against this constant answers a question
    /// nobody asked, while the tier-split assertion is the one that reds, and its own message
    /// names the remedy (*move the addition to a guide*). Or simply add the content and let
    /// the gate price it.
    // cap-class: NOT_A_CAP — test-only ratchet asserting the static slice size; it bounds no runtime path
    const STATIC_SLICE_CHAR_BUDGET: usize = 1900;

    #[test]
    fn source_md_under_cap() {
        let rendered = build_server_instructions(None, &[]);
        let chars = rendered.chars().count();
        assert!(
            chars <= STATIC_SLICE_CHAR_BUDGET,
            "static server instructions are {chars} chars ({} bytes); budget is {}. \
             Cut content or move it to get_guide — do not raise the budget to pass this; \
             it rises only for a harness change (src/prompts/README.md § Caps follow the harness). \
             NOTE the unit: the client cuts at {} CHARACTERS, not bytes.",
            rendered.len(),
            STATIC_SLICE_CHAR_BUDGET,
            crate::prompts::CLIENT_INSTRUCTIONS_CHAR_LIMIT,
        );
    }

    /// The agent writes two memories, `development-commands` and `gotchas`, and each starts
    /// with a prose line that says what the topic answers: the map's rows point at them.
    #[test]
    fn the_onboarding_prompt_names_only_two_memories() {
        let prompt = load_prompt("onboarding_prompt.md");
        for (topic, first_line) in [
            (
                "development-commands",
                "How to build, test, lint and run this project.",
            ),
            ("gotchas", "Traps to know before an edit."),
        ] {
            assert!(prompt.contains(&format!("`{topic}`")), "{topic}: {prompt}");
            assert!(prompt.contains(first_line), "{topic}: {prompt}");
        }
        for other in [
            "project-overview",
            "architecture",
            "conventions",
            "domain-glossary",
            "language-patterns",
        ] {
            assert!(
                !prompt.contains(other),
                "`{other}` is not written by onboarding: {prompt}"
            );
        }
        // The memories go into the box; the topic store is named once, for a project with no box.
        let finish = prompt.split("## Finish").nth(1).expect("a Finish section");
        let steps: Vec<usize> = [
            "`gitignore_commit`",
            "codescout box new memory memories/core",
            "codescout box memories/core add",
        ]
        .iter()
        .map(|step| {
            finish
                .find(step)
                .unwrap_or_else(|| panic!("`{step}`: {finish}"))
        })
        .collect();
        assert!(
            steps.is_sorted(),
            "the `.gitignore` commit comes before the box: {finish}"
        );
        assert_eq!(
            prompt.matches("memory(action=\"write\"").count(),
            1,
            "the topic store is the one fallback: {prompt}"
        );
    }

    /// The agent that reads the prompt is the agent that talks to the user, so the prompt has no
    /// subagent, no system-prompt draft, no CLAUDE.md step and no pointer to `scribe`, `librarian`
    /// or `doc`. It says what it asks of the user and how it finishes.
    #[test]
    fn the_onboarding_prompt_has_no_subagent_step() {
        let prompt = load_prompt("onboarding_prompt.md");
        for gone in [
            "ubagent",
            "Draft",
            "CLAUDE.md",
            "scribe",
            "librarian",
            "doc(",
            "create_file",
            "ONBOARDING_VERSION",
            "refresh_prompt",
            "force",
        ] {
            assert!(!prompt.contains(gone), "`{gone}` is in: {prompt}");
        }
        for present in [
            "`embedding_choice`",
            "`gitignore_commit`",
            "`codescout box`",
            "rules of the user",
        ] {
            assert!(prompt.contains(present), "`{present}` is missing: {prompt}");
        }
        assert!(
            prompt.lines().count() <= 60,
            "a prompt the agent reads in one response stays short"
        );
    }

    /// The gate on the render that ships.
    ///
    /// `source_md_under_cap` measures `build_server_instructions(None, &[])` — but **every**
    /// production call passes `Some(&status)`, which appends the whole Project Status
    /// block. A gate on the bare render alone measures a string nobody receives.
    ///
    /// This is R-86's shape — *name every deployment mode the component has and ask
    /// which one the test constructed and which one production runs*.
    #[test]
    fn production_render_fits_the_client_channel() {
        let status = ProjectStatus {
            name: "codescout".into(),
            path: "/home/marius/work/claude/codescout".into(),
            // Deliberately hostile: a real repo carries ~18 memory topics, and the list
            // is the one part of this block that grows without bound.
            languages: vec!["rust".into(), "kotlin".into(), "python".into()],
            memories: (0..30)
                .map(|i| format!("memory-topic-number-{i}"))
                .collect(),
            has_index: true,
            map: None,
            system_prompt: Some("A long custom instruction block. ".repeat(40)),
            workspace: None,
            worktree: None,
        };

        let rendered = build_server_instructions(Some(&status), &[]);
        let chars = rendered.chars().count();
        let ceiling =
            crate::prompts::CLIENT_INSTRUCTIONS_CHAR_LIMIT - crate::prompts::CHANNEL_SAFETY_MARGIN;
        assert!(
            chars <= ceiling,
            "production render is {chars} chars; the client cuts at {}. \
             The dynamic block must be trimmed to fit, never allowed to push the \
             static slice over the cliff.",
            crate::prompts::CLIENT_INSTRUCTIONS_CHAR_LIMIT,
        );

        // The static slice must survive INTACT — its last line is the first thing a
        // client cut takes, and losing it costs the model every `get_guide` pointer.
        assert!(
            rendered.contains("get_guide(\"scribe\")"),
            "the final static line must arrive whole; a client cut takes it first"
        );
        assert!(
            rendered.contains("status trimmed"),
            "a trim must announce itself — a silent loss is the defect"
        );
    }

    /// A status block that fits must not be touched: the trim exists for the overflow
    /// case, and a note on every session would be noise that teaches nothing.
    ///
    /// The memories line rides the response channel, so both halves are asserted: the
    /// test distinguishes "nothing was trimmed" from "nothing was rendered".
    #[test]
    fn a_status_block_that_fits_is_left_alone() {
        let status = ProjectStatus {
            name: "x".into(),
            path: "/tmp/x".into(),
            languages: vec!["rust".into()],
            memories: vec!["architecture".into(), "conventions".into()],
            has_index: true,
            map: None,
            system_prompt: None,
            workspace: None,
            worktree: None,
        };
        let rendered = build_server_instructions(Some(&status), &[]);
        assert!(
            rendered.contains("- **Active project:** x at `/tmp/x`\n"),
            "{rendered}"
        );
        assert!(
            !rendered.contains("status trimmed"),
            "no trim note when nothing was trimmed"
        );
        let block = build_status_response_block(&status, &[], &[]).expect("substitutable block");
        assert!(
            block.contains("- **Memories:** architecture, conventions\n"),
            "{block}"
        );
    }

    /// The response block repeats nothing its response already holds, and names namespaced
    /// memories by count. The custom instructions still arrive: no other channel carries them.
    #[test]
    fn the_response_block_skips_carried_segments_and_counts_namespaces() {
        let status = ProjectStatus {
            name: "x".into(),
            path: "/tmp/x".into(),
            languages: vec!["rust".into()],
            memories: vec![
                "architecture".into(),
                "research/a".into(),
                "research/b".into(),
            ],
            has_index: true,
            map: None,
            system_prompt: Some("# Rules\n\n- be brief".repeat(200)),
            workspace: None,
            worktree: None,
        };
        let whole = build_status_response_block(&status, &[], &[]).expect("a block");
        assert!(
            whole.contains(
                "- **Memories:** architecture (+ research/ 2; memory(action=\"list\") names them)\n"
            ),
            "{whole}"
        );
        let beside =
            build_status_response_block(&status, &["languages", "memories", "index status"], &[])
                .expect("the custom instructions still need a channel");
        assert!(!beside.contains("**Memories:**"), "{beside}");
        assert!(!beside.contains("**Languages:**"), "{beside}");
        assert!(!beside.contains("**Semantic index:**"), "{beside}");
        assert!(beside.contains("## Custom Instructions"), "{beside}");
    }

    /// The headroom the tier split leaves, pinned as a number rather than described.
    ///
    /// The `Substitutable` segments ride the tool response, so only the anchors ride the
    /// persistent channel, and what is left over is the room any future addition to
    /// `server_instructions` has to work with.
    ///
    /// The floor is deliberately loose — it exists to catch a REGRESSION (someone growing
    /// the static slice into this space), not to pin an exact figure that would churn
    /// on every wording change.
    #[test]
    fn the_tier_split_leaves_real_headroom_in_the_persistent_channel() {
        let base = ProjectStatus {
            name: "codescout".into(),
            path: "/home/marius/work/claude/codescout".into(),
            languages: vec!["rust".into(), "markdown".into()],
            memories: (0..18).map(|i| format!("memory-topic-{i}")).collect(),
            has_index: true,
            map: None,
            system_prompt: None,
            workspace: None,
            worktree: None,
        };
        let usable =
            crate::prompts::CLIENT_INSTRUCTIONS_CHAR_LIMIT - crate::prompts::CHANNEL_SAFETY_MARGIN;

        let plain = build_server_instructions(Some(&base), &[]);
        assert!(
            !plain.contains("trimmed"),
            "a perfectly ordinary project must not trim anything:\n{plain}"
        );
        let plain_free = usable - plain.chars().count();

        let wt = ProjectStatus {
            worktree: Some(WorktreeInfo {
                branch: Some("experiments".into()),
                main_repo: Some(std::path::PathBuf::from(
                    "/home/marius/work/claude/codescout",
                )),
                name: Some("bench".into()),
            }),
            ..base
        };
        let with_wt = build_server_instructions(Some(&wt), &[]);
        let wt_free = usable - with_wt.chars().count();

        assert!(
            wt_free >= 120,
            "the worst ordinary case (worktree banner present) must keep >=120 chars free; \
             got {wt_free} (plain: {plain_free}). If this fails because the static slice \
             grew, that is the regression — move the addition to a guide."
        );
    }

    /// B-9: the guide must not claim `cat src/foo.rs` is "allowed on bounded files" — the
    /// shell gate has no such carve-out.
    ///
    /// Nor may it describe the gate as "by path, not by command":
    /// `check_source_file_access` is a TWO-part predicate, a content-reader command name
    /// AND a source extension, and a path-only framing tells the agent that `wc` and `ls`
    /// are blocked when neither is. Guarding against both false sentences is this test's
    /// job; keeping the command list itself honest is
    /// `iron_laws_detail_gate_names_every_blocked_command`'s.
    #[test]
    fn iron_laws_detail_never_regrows_the_bounded_file_carve_out() {
        let body = assembled!("guides/iron-laws-detail.md");
        assert!(
            !body.contains("allowed on bounded files"),
            "B-9 false claim resurfaced: the shell gate has no bounded-file carve-out"
        );
        assert!(
            !body.contains("by path, not by command"),
            "the gate is a content-reader command name AND a source extension; \
             describing it as path-only documents `wc` and `ls` as blocked, which they \
             are not"
        );
        assert!(body.contains("acknowledge_risk: true"));
    }

    /// The guide prints the blocked-command list to the agent, so that list and
    /// `SOURCE_ACCESS_COMMANDS` are one contract with two copies. Deriving the
    /// assertion from the constant makes the next edit to the gate fail
    /// the build until the guide follows; without a test that reads both, a
    /// command removed from the gate stays named in the guide.
    #[test]
    fn iron_laws_detail_gate_names_every_blocked_command() {
        let body = assembled!("guides/iron-laws-detail.md");
        for cmd in crate::util::path_security::SOURCE_ACCESS_COMMANDS {
            assert!(
                body.contains(&format!("`{cmd}`")),
                "iron-laws-detail never names `{cmd}`, which the gate blocks"
            );
        }
        // The complement carries the same weight. These return a measurement OF
        // the content rather than the content, so they are deliberately absent —
        // and the guide documents them as usable. Re-adding one silently
        // falsifies that half.
        for cmd in ["wc", "ls", "stat", "du", "file"] {
            assert!(
                !crate::util::path_security::SOURCE_ACCESS_COMMANDS.contains(&cmd),
                "`{cmd}` is blocked — the guide lists it as an allowed \
             metadata command, so update that paragraph in the same commit"
            );
        }
        // `grep` is exempt for a different reason (a first-class MCP equivalent
        // exists, unlike the metadata commands above) but the drift risk to the
        // guide prose — the "Two gates, same words" and "Read-mode for source
        // code is blocked under strict" paragraphs — is the same: catch it
        // here rather than relying on someone to notice the prose went stale.
        assert!(
            !crate::util::path_security::SOURCE_ACCESS_COMMANDS.contains(&"grep"),
            "`grep` is blocked — update iron-laws-detail.md's grep-exemption \
         paragraphs in the same commit"
        );
    }
    /// The source-file shell block is off in the default mode (`CODESCOUT_GUARDS` unset or
    /// `permissive`) and on under `strict`. A surface that says "blocked" must name the mode,
    /// or a model reads it as a fact about every session.
    #[test]
    fn the_source_file_shell_block_is_described_as_a_strict_mode_gate() {
        let slice = build_server_instructions(None, &[]);
        // No served line may say a shell read of source is blocked without naming the mode.
        for line in slice.lines().filter(|l| l.contains("blocked")) {
            assert!(
                line.contains("CODESCOUT_GUARDS=strict"),
                "the server-instructions line says the source block holds without naming the \
                 mode that enables it: {line}"
            );
        }

        let guide = assembled!("guides/iron-laws-detail.md");
        let paragraph = guide
            .split("\n\n")
            .find(|p| p.starts_with("**Read-mode for source code"))
            .expect("the guide keeps its read-mode paragraph");
        assert!(
            paragraph.contains("CODESCOUT_GUARDS=strict"),
            "the read-mode paragraph must say the refusal belongs to strict mode"
        );
    }

    /// `merge_worktree` is not an action and `reseat_worktree` is not a fix: a guide that names
    /// either teaches a call that gets the unknown-action or unknown-fix refusal. The text that
    /// names them on purpose (the `SECTION_WAIVERS` row of the census shape, the refusal tests)
    /// is not a guide and is not scanned; nor is `shape_census.txt`, which is raw usage data.
    ///
    /// Scans every registered guide and every tool's description and input schema, the text
    /// `codescout call <tool> help` renders from.
    #[test]
    fn no_guide_names_the_removed_overlay_verbs() {
        let verbs = ["merge_worktree", "reseat_worktree"];
        for &topic in crate::prompts::GUIDE_TOPICS {
            let body = crate::prompts::topic_body(topic).expect("guide registered");
            for verb in verbs {
                assert!(
                    !body.contains(verb),
                    "guide '{topic}' names `{verb}`, which no call accepts"
                );
            }
        }
        for tool in crate::librarian::tools::all_tools() {
            let text = format!("{}\n{}", tool.description(), tool.input_schema());
            for verb in verbs {
                assert!(
                    !text.contains(verb),
                    "the help of `{}` names `{verb}`, which no call accepts",
                    tool.name()
                );
            }
        }
    }

    /// A read comes from the derived index, or is refused (E7e-1): no guide, tool description or
    /// input schema names the old catalog as a source a call reports (`old_catalog`), says a
    /// derived read keeps old rows (`rows kept`), names a `mixed umbrella`, or says a call answers
    /// from the catalog when a member has not opted in. Whitespace is collapsed, so a line break
    /// does not hide a phrase.
    // mutation: put `answers from the catalog` or `old_catalog` back into librarian-runtime.md.
    #[test]
    fn no_guide_says_a_read_falls_back_to_the_old_catalog() {
        let phrases = [
            "old_catalog",
            "rows kept",
            "mixed umbrella",
            "answers from the catalog",
            "from the old catalog",
        ];
        let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        for &topic in crate::prompts::GUIDE_TOPICS {
            let body = squash(crate::prompts::topic_body(topic).expect("guide registered"));
            for phrase in phrases {
                assert!(
                    !body.contains(phrase),
                    "guide '{topic}' says `{phrase}`: a read comes from the derived index or is \
                     refused; it never falls back to the old catalog"
                );
            }
        }
        for tool in crate::librarian::tools::all_tools() {
            let text = squash(&format!("{}\n{}", tool.description(), tool.input_schema()));
            for phrase in phrases {
                assert!(
                    !text.contains(phrase),
                    "the help of `{}` says `{phrase}`: a read never falls back to the old catalog",
                    tool.name()
                );
            }
        }
    }

    /// `doc(action="move")` is a rename plus the citation rewrite: it mints no id, grafts no
    /// history, refiles no vectors, and its answer carries none of the fields of those steps. No
    /// guide may say otherwise, or name a field the answer does not have.
    ///
    /// Scanning **every** registered guide, rather than the one that drifts, is what
    /// catches every copy of the claim — the same reasoning as guarding every
    /// `edit_file` write path instead of the one that was reported.
    #[test]
    fn no_guide_describes_a_move_as_minting_or_grafting_an_id() {
        for &topic in crate::prompts::GUIDE_TOPICS {
            let body = crate::prompts::topic_body(topic).expect("guide registered");
            for phrase in [
                "a move mints",
                "move` grafts",
                "which grafts it",
                "previous_id",
                "id_changed",
                "id_repair_error",
                "history_grafted",
                "vectors_refiled",
                "inbound_id_citations",
                "action=\"graft\"",
                "\"action\": \"graft\"",
            ] {
                assert!(
                    !body.contains(phrase),
                    "guide '{topic}' says `{phrase}` of a move: it renames the file and rewrites \
                     citations, and its answer has no such field."
                );
            }
        }
        // A move is refused where the checkout has not opted in, and rewrites the moved file's own
        // `[[old-key]]` and `[[old-key:TOKEN]]` citations.
        let runtime = assembled!("guides/librarian-runtime.md");
        assert!(
            !runtime.contains("`move` asks no"),
            "librarian-runtime says a move asks no opt-in; the checkout must have opted in"
        );
        let writers = runtime
            .split("## Writes round-trip")
            .nth(1)
            .and_then(|s| s.split("\n## ").next())
            .expect("the runtime guide keeps its writes section")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            writers.contains(
                "`create`, `update`, `move`, `delete`, `append_entry`, `event_create`, `link` and \
                 `rekey_prefix` edit files in the session's own checkout"
            ),
            "the writers that edit files in the session's own checkout include `move` and \
             `rekey_prefix`: {writers}"
        );
        let librarian = crate::prompts::topic_body("librarian").expect("guide registered");
        let librarian = librarian.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            librarian.contains(
                "changes no byte of it except its own `[[old-key]]` and `[[old-key:TOKEN]]` \
                 citations"
            ),
            "the librarian guide says a move changes no byte of the file, which is false when the key \
             changes"
        );
        assert!(
            librarian.contains(
                "`create`, `update`, `move`, `delete`, `augment`, `append_entry`, `event_create`, \
                 `link` and `rekey_prefix` in a checkout that has not opted in are refused"
            ),
            "the librarian guide lists every writer the opt-in refuses"
        );
    }

    /// No guide may deny the augmentation sidecar. Scanning every registered guide
    /// generalises past the copy a hand sweep would fix — the same mechanism
    /// `no_guide_describes_a_move_as_minting_or_grafting_an_id` above guards.
    ///
    /// **The absence half alone would be monotone under removal:** deleting the
    /// section satisfies it exactly as a correct section does. The positive half is
    /// what lets this test tell the two apart — it fires if the mechanism stops
    /// being documented at all, which no `!contains` can detect.
    #[test]
    fn no_guide_denies_the_augmentation_sidecar() {
        for &topic in crate::prompts::GUIDE_TOPICS {
            let body = crate::prompts::topic_body(topic).expect("guide registered");
            for phrase in ["there is no on-disk representation", "local-only by design"] {
                assert!(
                    !body.contains(phrase),
                    "guide '{topic}' denies the augmentation sidecar ('{phrase}'). Shape \
                     travels via docs/augmentations/ plus an \
                     `expects_augmentation:` declaration; only `params` stay catalog-only. \
                     A sentence saying a capability does not exist ends the search that \
                     would have found it."
                );
            }
        }

        let runtime = assembled!("guides/librarian-runtime.md");
        for token in ["expects_augmentation", "sidecar"] {
            assert!(
                runtime.contains(token),
                "librarian-runtime no longer mentions `{token}`, so the sidecar mechanism has \
                 gone undocumented — the state the absence assertions above are blind to."
            );
        }
    }

    /// The runtime guide must say where the vector cache is, how it fills, how to remove it and
    /// what the reindex response reports. A guide that omits the removal steps invites the
    /// unsafe form ("delete it at any time"): deleting a SQLite file another process holds open
    /// can corrupt it, so the safe form names every file and says to stop the processes first.
    #[test]
    fn the_runtime_guide_documents_the_vector_cache() {
        let runtime = assembled!("guides/librarian-runtime.md");
        // The guide wraps lines, so a phrase is compared with its whitespace collapsed.
        let flat = runtime.split_whitespace().collect::<Vec<_>>().join(" ");
        for token in ["from_cache", "reembed=true"] {
            assert!(
                flat.contains(token),
                "librarian-runtime does not mention `{token}`, so the vector cache is undocumented"
            );
        }
        // One ordered phrase carries the safe removal: stop every process first, then delete
        // all three files. Reversing it, or naming fewer files, fails here.
        let removal = "stop every codescout process, then delete `vector-cache.db`, \
                       `vector-cache.db-wal` and `vector-cache.db-shm`";
        assert!(
            flat.contains(removal),
            "librarian-runtime does not give the removal steps in order: `{removal}`"
        );
        assert!(
            !flat.contains("at any time"),
            "librarian-runtime tells the reader to delete the cache `at any time`; removing a \
             SQLite file that a running process holds open can corrupt it"
        );
        // A model switch is applied only by `reembed=true`, which never reads the cache, so the
        // guide must not claim that switching back to an earlier model reuses vectors.
        for claim in ["switch back", "switching back", "earlier model"] {
            assert!(
                !flat.contains(claim),
                "librarian-runtime claims a model switch reuses cached vectors (`{claim}`)"
            );
        }
    }

    #[test]
    fn every_iron_law_has_do_instead() {
        let rendered = build_server_instructions(None, &[]);
        // Iron Laws section uses "NEVER X → Y" format. Each NEVER line must
        // have an arrow on the same line or within the next 2 lines.
        for (i, line) in rendered.lines().enumerate() {
            if line.contains("NEVER ")
                || line.starts_with(|c: char| c.is_ascii_digit()) && line.contains("NEVER")
            {
                let next_two: String = rendered
                    .lines()
                    .skip(i)
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" ");
                assert!(
                    next_two.contains("→")
                        || next_two.contains(" use ")
                        || next_two.contains(" do "),
                    "Iron Law without do-instead clause: '{}'",
                    line
                );
            }
        }
    }

    #[test]
    fn server_instructions_mentions_get_guide() {
        let rendered = build_server_instructions(None, &[]);
        assert!(
            rendered.contains("get_guide"),
            "system prompt must mention get_guide for discoverability"
        );
    }

    /// IL1's always-loaded text must NOT carry the overlap-condition clause ("refused only
    /// when the range overlaps a symbol; force=true reads it anyway"): an eval refuted it.
    /// Ledger: prompt-hamsa-audit-log A-25.
    ///
    /// **Why it fails:** the clause is *informational*, not *directive*. It states the
    /// gate's condition but supplies no procedure, and an agent asked for lines 40-55
    /// cannot know whether they overlap a symbol without checking — so it adds a fact that
    /// cannot be acted on.
    ///
    /// A *directive* wording ("on a mid-file range, pass force=true or fetch the symbol by
    /// name") is a DIFFERENT intervention. It needs its own base arm and its own A-N row;
    /// it must not be smuggled in as a revision of A-25. The deficit is addressed by CODE
    /// instead: `read_file` serves a source range whatever symbol it overlaps.
    #[test]
    fn il1_does_not_carry_the_refuted_overlap_clause() {
        let rendered = build_server_instructions(None, &[]);
        // Everything before Iron Law 2's marker is the header plus IL1.
        let il1 = rendered
            .split("2. NEVER")
            .next()
            .expect("server instructions must contain Iron Law 2");
        assert!(
            !il1.contains("overlaps a symbol"),
            "Iron Law 1 carries the overlap-condition clause that hamsa A-25 REFUTED. \
             Re-adding it needs a new pre-registered A-N row, not a re-reading of \
             A-25 — and a DIRECTIVE wording rather than an informational one, which is \
             what A-25 found lacking. IL1 read:\n{il1}"
        );
        // The escape hatch left with the refusal: a source range is served, so Iron Law 1 no
        // longer names `force=true`.
        assert!(
            !il1.contains("force=true"),
            "Iron Law 1 names an escape hatch for a refusal that no longer exists. IL1 read:\n{il1}"
        );
    }

    /// The quickref must NOT route `call_graph` or `tree`: an eval refuted the routing
    /// lines. Ledger: prompt-hamsa-audit-log A-26.
    ///
    /// **Why it fails:** the line is a routing entry competing with an adjacent,
    /// emphasised, semantically overlapping neighbour — `Who calls X →
    /// references(symbol, path) — NOT grep` sits directly above it and already claims the
    /// question. *Naming* a tool does not displace a strong competing prior; *contrasting*
    /// the two and forbidding the wrong one does. The model reaches for `references`,
    /// whose one hop is the wrong tool here but the habitual one.
    ///
    /// A CONTRASTIVE wording (`Who calls X → references | transitively → call_graph`) is a
    /// DIFFERENT intervention. It needs its own base arm and its own A-N row; it must not
    /// be smuggled in as a revision of A-26. Scenario: `prompt-engineering`
    /// `scenarios/call-graph-routing/`.
    #[test]
    fn quickref_does_not_carry_the_refuted_call_graph_routing() {
        let rendered = build_server_instructions(None, &[]);
        let quickref = rendered
            .split("## Search/Edit decision quickref")
            .nth(1)
            .and_then(|s| s.split("\n## ").next())
            .expect("server instructions must contain the Search/Edit quickref");
        for refuted in ["call_graph", "tree("] {
            assert!(
                !quickref.contains(refuted),
                "the quickref routes `{refuted}`, which hamsa A-26 REFUTED. Re-adding needs \
                 a new pre-registered A-N row, not a re-reading of A-26 — and a \
                 CONTRASTIVE wording against `references` rather than a bare mention, which \
                 is what A-26 found lacking. Quickref read:\n{quickref}"
            );
        }
        // `references` itself is NOT refuted — it is the line the model follows. Only the
        // call_graph routing entries are.
        assert!(
            quickref.contains("references(symbol, path)"),
            "the quickref must still route `references`; A-26 refuted the call_graph \
             routing lines, not this one. Quickref read:\n{quickref}"
        );
    }

    #[test]
    fn server_instructions_does_not_concat_librarian() {
        // The librarian block must not be appended to the server instructions.
        //
        // The needle is `<!-- serves: doc.event_create`, the guide's own machine-readable
        // declaration (`src/prompts/guides/librarian.md`, just above the
        // `## doc — Event Log` heading), stable under prose edits to the section around
        // it. A prose needle such as `doc(action="event_create")` occurs nowhere — the
        // guide writes `doc(action="event_create", id="...", event={...})` — so it could
        // never fire.
        let rendered = build_server_instructions(None, &[]);
        assert!(
            !rendered.contains("<!-- serves: doc.event_create"),
            "librarian guide content should not be in instructions; \
                 move it to get_guide(\"librarian\")"
        );
    }

    #[test]
    fn librarian_instructions_const_removed() {
        // Sentinel: `crate::librarian::INSTRUCTIONS` does not exist. Reintroducing it
        // must remove this test; the no-op test records that intent.
    }

    /// The guides say where a batched box records and flushes in a linked worktree: in that
    /// worktree's own state folder, on its own branch, for every box whatever its `commit` mode.
    // mutation: restore "for an unbatched box only" in either guide.
    #[test]
    fn the_guides_say_a_batched_box_writes_and_flushes_in_a_linked_worktree() {
        let flat = |topic: &str| {
            topic_body(topic)
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        let librarian = flat("librarian");
        assert!(
            librarian
                .contains("A `commit: batched` box records in that worktree's own state folder"),
            "the librarian guide says where a batched box records in a worktree"
        );
        assert!(
            !librarian.contains("for an unbatched box only"),
            "the librarian guide no longer restricts worktree box writes to unbatched boxes"
        );
        assert!(
            librarian.contains("run `codescout box flush` before you merge that branch"),
            "the librarian guide says a pending entry of a worktree is not in its branch until the flush"
            );
        assert!(
            librarian.contains("Only `codescout box` records: the MCP `memory` tool writes the entry file and commits nothing"),
            "the librarian guide says the MCP route records nothing"
            );
        let runtime = assembled!("guides/librarian-runtime.md")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            runtime.contains("box writes go there too")
                && runtime.contains(
                    "The worktree rules and the `augment` refusal: see [Opted-in checkout](librarian.md#opted-in-checkout)"
                ),
            "the runtime guide says box writes go to the session's checkout and points to the \
             librarian guide's § Opted-in checkout, which states the batched-worktree rule \
             (asserted above); it does not restate it"
        );
        assert!(
            !runtime.contains("only for an unbatched box"),
            "the runtime guide no longer restricts worktree box writes to unbatched boxes"
        );
    }
}
