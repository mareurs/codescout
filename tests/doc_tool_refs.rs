//! Standing guard: a present-tense document naming a tool parameter that does not exist.
//!
//! This is `issue-clusters:IC-11` (`cluster/doc-contradicted-by-code`) — documentation that
//! denies or misstates what the code does, because the prose was **true when written**. That
//! entry's spread adjudication (2026-09-01) split its four members three ways by what the prose
//! is a claim *about*, and found exactly one sub-shape mechanizable:
//!
//! - **behavioural** — "the code does X". Every path and symbol it cites is correct. No
//!   reference check can reach it, by construction.
//! - **decision** — "use remedy B", after another *document* recorded B as non-viable. The
//!   falsifying artifact is not code at all.
//! - **named-entity** — the doc names four things that do not exist. **This file.**
//!
//! `audit_doc_refs` cannot cover the third, and the reason is not the one that entry originally
//! gave. Two hypotheses were refuted before the right one: fenced blocks are *not* skipped
//! (`parser.rs` walks them and severity-caps to `code_block`), and the refs are not found-and-
//! downgraded either. **This paragraph used to rest on a third claim that has since decayed, and
//! it is corrected rather than deleted because the conclusion survives on different grounds.** It
//! read: *"`RefKind` has five variants — `FilePath`, `FileLine`, `FileSymbol`, `ModulePath`,
//! `Link` — and all five are locations. A tool parameter is not a location, so the instrument
//! never sees it."* `RefKind` now has **six**, and the sixth refutes the premise: `ArtifactId`
//! resolves against the **catalog**, not the filesystem, and its own doc comment opens *"Unlike
//! every sibling, this one does not resolve against the filesystem."* So a non-location kind is
//! demonstrably expressible there, and "cannot" was only ever "does not".
//!
//! What still holds is the second reason, which is the load-bearing one: **a test needs no wiring
//! to be reachable, and the tool registry has no enumerable form outside `server.rs`'s own private
//! test module.** A `RefKind::ToolName` would need the registry lifted into a public surface for
//! the resolver to consult, which is a larger change than the guard is worth. That is why this
//! guard stays a test — a decision, not an impossibility.
//!
//! *(Corrected 2026-09-20. The stale claim was quoted back verbatim by an agent extending this
//! file, which is how it surfaced: a header stating a count of a neighbour's variants is a claim
//! about code, and decays exactly like the prose this very file exists to gate —
//! `issue-clusters:IC-11` holding about its own guard.)*
//!
//! **Why this stops at the anchored call form, measured 2026-09-01.** A prose *mention* of
//! a dead tool is not checkable here, and two guards for it were tried and rejected rather
//! than skipped. (a) Extending `DEPRECATED_TOOL_NAMES`' `!contains` denylist to
//! `docs/manual/`: of ~25 retired-name occurrences there, roughly **20 are legitimately
//! historical** — migration tables, a changelog, a `> Removed 2026-09-01.` banner, and a
//! rename note — so the check would force deleting correct history, which is `IC-6`, a
//! parser over a namespace with no escape hatch. (b) A heading-level guard, "no page is
//! *titled* after a dead tool": **1 real defect in 4 hits**, because `## render_template`
//! and `## params_schema` are augmentation *fields* and `# tracker_design` is a `librarian`
//! action — indistinguishable from a tool name by shape. The anchored call form works
//! precisely because it separates *calls it* from *mentions it* by construction, and prose
//! offers no equivalent discriminator. Filed instead:
//! `docs/issues/2026-09-01-librarian-mcp-page-describes-a-separate-server-that-was-collapsed.md`.
//!
//! **Scope is principled, not an allowlist.** Only surfaces where naming a parameter is a claim
//! about *current* code are scanned: the manual, the served guides, and the root documents.
//! `docs/issues/`, `docs/plans/`, `docs/superpowers/` and archives are excluded because a bug
//! file describing a past state, or a spec proposing a future parameter, is not asserting the
//! parameter exists today — which is precisely `IC-11`'s own inclusion test.
//!
//! Measured 2026-09-01 when this landed: 131 present-tense files carrying **313** anchored
//! citations, out of 3207 across the whole corpus. **6** parameter violations here and **4**
//! retired tool names, against 32 hits on historical surfaces that are correctly out of scope.
//! All ten were genuine: `symbols(pattern=)` twice in `docs/PROGRESSIVE_DISCOVERABILITY.md` —
//! the page `CLAUDE.md` tells you to read before touching any tool — plus the manual's
//! `read_file`/`edit_file` heading parameters, `edit_section` (renamed to `edit_markdown` in
//! v0.11, by the same page's own changelog), and `artifact_refresh_stale`.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

/// An anchored call in prose: `tool_name(… param= …)`.
///
/// The anchor is what makes this checkable at all. A bare backticked identifier could be a
/// parameter, a field, a local or an English word; `symbols` and `grep` *are* English words. The
/// tool name plus the open paren is what pins the token to a specific schema, and it is the form
/// this project's docs actually use — 3207 occurrences corpus-wide, against 5 anchored calls to
/// a name that is not a tool.
///
/// **Every named argument on the line is read, not just the first.** An earlier draft anchored
/// on `name\(\s*param\s*=`, which sees only the leading argument — and so reported green over
/// `read_file(path, headings=[...])`, a live violation sitting in the manual's own *Recommended
/// Workflow* table. A guard that checks the first argument and passes is worse than no guard,
/// because the green tick is read as coverage of the whole call.
const CALL_OPEN: &str = r"\b([a-z][a-z0-9]*(?:_[a-z0-9]+)*)\(";
const NAMED_ARG: &str = r"\b([a-z_][a-z0-9_]*)\s*=";

/// Names that are live tool aliases but are not the primary `fn name()` of any tool.
///
/// Empty on purpose. `activate_project` is *not* here: it is declared as
/// `pub const NAME: &'static str = "activate_project"` (`src/tools/config/mod.rs:117`), and
/// [`tool_names`] reads that form too. It was in an earlier draft of this list, put there
/// because a `fn name()`-only scan reported it missing — the instrument's blind spot arriving
/// as a plausible finding rather than an error. Widening the extractor was the fix; an
/// allowlist entry would have hidden the defect and then silently accepted a genuinely dead
/// name later.
const ALIAS_ALLOWLIST: &[&str] = &[];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every `.rs` file under `src/`, with inline `#[cfg(test)]` modules removed.
///
/// The strip is load-bearing and is the same one `tests/tool_reachability.rs` carries, for the
/// same reason: a test fixture declaring `fn name() { "fake_tool" }` with its own schema would
/// enter the accepted set and make `fake_tool(anything=)` pass in a document. Membership must
/// come from production code only. Duplicated rather than shared because integration tests are
/// separate crates; see that file's `strip_cfg_test_modules` for the original.
fn production_sources() -> Vec<String> {
    fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                if let Ok(t) = std::fs::read_to_string(&p) {
                    out.push(strip_cfg_test_modules(&t));
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(&repo_root().join("src"), &mut out);
    out
}

/// Remove every `#[cfg(test)] mod … { … }` block by brace matching.
fn strip_cfg_test_modules(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("#[cfg(test)]") {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let Some(open) = tail.find('{') else {
            break;
        };
        let mut depth = 0usize;
        let mut end = None;
        for (i, c) in tail[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(open + i + 1);
                        break;
                    }
                }
                _ => {}
            }
        }
        match end {
            Some(e) => rest = &tail[e..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// Every name an agent can dispatch, from **both** declaration forms.
///
/// `fn name(&self) -> &str { "grep" }` is the common one; `pub const NAME: &'static str = "…"`
/// is the other, and missing it is what made `activate_project` look retired.
fn tool_names() -> HashSet<String> {
    let by_fn = regex::Regex::new(
        r#"fn name\(&self\)\s*->\s*&(?:'static\s+)?str\s*\{\s*"([a-z_][a-z0-9_]*)""#,
    )
    .unwrap();
    let by_const =
        regex::Regex::new(r#"const NAME:\s*&'static str\s*=\s*"([a-z_][a-z0-9_]*)""#).unwrap();
    let mut names = HashSet::new();
    for text in production_sources() {
        for c in by_fn.captures_iter(&text) {
            names.insert(c[1].to_string());
        }
        for c in by_const.captures_iter(&text) {
            names.insert(c[1].to_string());
        }
    }
    names
}

/// Tool name → the parameter names its JSON schema declares at the top level.
///
/// Only depth-1 keys of the `"properties"` object count. Descending would fold a nested item
/// schema's keys (`edits[].old_string`) into the tool's own parameter set, which loosens the
/// guard in the direction that produces false *negatives* — the direction no assertion here
/// could report.
fn tool_params() -> HashMap<String, HashSet<String>> {
    let name_re = regex::Regex::new(
        r#"fn name\(&self\)\s*->\s*&(?:'static\s+)?str\s*\{\s*"([a-z_][a-z0-9_]*)""#,
    )
    .unwrap();
    let key_re = regex::Regex::new(r#""([a-zA-Z_][a-zA-Z0-9_]*)"\s*:"#).unwrap();
    let mut map: HashMap<String, HashSet<String>> = HashMap::new();

    for text in production_sources() {
        for m in name_re.captures_iter(&text) {
            let name = m[1].to_string();
            let after = m.get(0).unwrap().end();
            let Some(schema_at) = text[after..].find("fn input_schema").map(|i| after + i) else {
                continue;
            };
            let Some(props_at) = text[schema_at..]
                .find("\"properties\"")
                .map(|i| schema_at + i)
            else {
                continue;
            };
            let Some(open) = text[props_at..].find('{').map(|i| props_at + i) else {
                continue;
            };

            // Walk the properties object, collecting only keys sitting at brace depth 1.
            let bytes = &text.as_bytes()[open..];
            let mut depth = 0usize;
            let mut spans: Vec<(usize, usize)> = Vec::new();
            let mut seg_start = 0usize;
            for (i, &b) in bytes.iter().enumerate() {
                match b {
                    b'{' => {
                        depth += 1;
                        if depth == 1 {
                            seg_start = i + 1;
                        } else if depth == 2 {
                            spans.push((seg_start, i));
                        }
                    }
                    b'}' => {
                        depth -= 1;
                        if depth == 1 {
                            seg_start = i + 1;
                        } else if depth == 0 {
                            spans.push((seg_start, i));
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let entry = map.entry(name).or_default();
            for (a, b) in spans {
                for k in key_re.captures_iter(&text[open + a..open + b]) {
                    entry.insert(k[1].to_string());
                }
            }
        }
    }

    // The advertised surface is the source schema PLUS what `list_tools` injects, and reading
    // only the source made this guard narrower than the tool it checks. `server.rs`'s
    // `inject_workspace_param` adds an optional `workspace` pin to every `pinnable()` tool
    // between `input_schema()` and the wire, so `{"tool": "symbols", "arguments":
    // {"workspace": …}}` is a CORRECT document that a source-only extractor reports as naming a
    // parameter that does not exist. Found 2026-09-13 when the JSON-payload scan reached the one
    // page using it; the prose scan never had. `server.rs`'s own `tool_surface_chars` already
    // reproduces this injection for the byte budget, with a comment saying a bare
    // `input_schema()` measurement "would miss ~6.2 KB of injected `workspace` prose" — the
    // knowledge existed in the codebase and this file did not share it.
    let unpinnable = unpinnable_tools();
    assert!(
        !unpinnable.is_empty(),
        "control: `Tool::pinnable`'s exclusion list parsed EMPTY, which would silently grant \
         every tool a `workspace` parameter and loosen this guard in the false-negative \
         direction — the one direction no assertion in this file can report"
    );
    for (name, params) in map.iter_mut() {
        if !unpinnable.contains(name) {
            params.insert("workspace".to_string());
        }
    }
    map
}

/// Tools that do NOT receive the injected `workspace` pin.
///
/// Read from `Tool::pinnable`'s own `matches!` arm rather than restated, so adding a tool to that
/// list cannot leave this guard checking against a surface the server no longer advertises.
fn unpinnable_tools() -> HashSet<String> {
    // Compiled once. The same shape cost this suite 0.32s -> 133s in `calls_on_line` and was
    // invisible to every assertion; clippy's `regex_creation_in_loops` catches it here, which is
    // the mechanism that lesson was missing.
    static LIT: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let lit = LIT.get_or_init(|| regex::Regex::new(r#""([a-z_][a-z0-9_]*)""#).unwrap());
    let mut out = HashSet::new();
    for text in production_sources() {
        let Some(at) = text.find("fn pinnable(&self) -> bool {") else {
            continue;
        };
        let Some(m) = text[at..].find("matches!").map(|i| at + i) else {
            continue;
        };
        // Balanced scan to `matches!`'s own closing paren. A bare `find(')')` lands on
        // `self.name()`'s paren — which sits BEFORE every string literal in the arm, so the
        // extraction silently returned nothing. The control assertion in `tool_params` caught
        // that; it is the reason this comment exists rather than a quiet `.find(')')`.
        let bytes = text.as_bytes();
        let Some(open) = text[m..].find('(').map(|i| m + i) else {
            continue;
        };
        let mut depth = 0usize;
        let mut close = open;
        for (i, &b) in bytes[open..].iter().enumerate() {
            match b {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        close = open + i;
                        break;
                    }
                }
                _ => {}
            }
        }
        if close <= open {
            continue;
        }
        let lit_matches = lit.captures_iter(&text[m..close]);
        for c in lit_matches {
            out.insert(c[1].to_string());
        }
    }
    out
}

/// Tool name → the values its `action` parameter declares in `"enum"`.
///
/// **This exists to keep the bare-identifier scan from firing on the corpus's dominant idiom.**
/// `doc(get)`, `librarian(reindex)`, `workspace(activate)` and `memory(reviewed)` are
/// action-dispatch shorthand for `doc(action="get")` and friends — house style throughout the
/// manual, the guides and `CLAUDE.md` itself. Measured 2026-09-12 over the 132 present-tense
/// surfaces at `408709ea`: **45 of the 48** bare identifiers that are not parameters are this
/// shape. Billing them as parameter claims would have produced 45 false REDs.
///
/// Derived from the schema rather than allow-listed, which is the whole difference. An allowlist
/// of `get`/`update`/`reindex`/… would also silence a genuinely dead action name, and it would
/// need hand-editing every time a tool gains one. Reading `enum` means a retired action stops
/// being excused the moment it leaves the schema.
fn tool_actions() -> HashMap<String, HashSet<String>> {
    let name_re = regex::Regex::new(
        r#"fn name\(&self\)\s*->\s*&(?:'static\s+)?str\s*\{\s*"([a-z_][a-z0-9_]*)""#,
    )
    .unwrap();
    let val_re = regex::Regex::new(r#""([a-z_][a-z0-9_]*)""#).unwrap();
    let mut map: HashMap<String, HashSet<String>> = HashMap::new();

    for text in production_sources() {
        for m in name_re.captures_iter(&text) {
            let name = m[1].to_string();
            let after = m.get(0).unwrap().end();
            let Some(schema_at) = text[after..].find("fn input_schema").map(|i| after + i) else {
                continue;
            };
            // Bounded to this tool's schema: stop at the next `fn name(` so a tool with no
            // `action` cannot inherit the next tool's enum.
            let end = text[schema_at..]
                .find("fn name(&self)")
                .map(|i| schema_at + i)
                .unwrap_or(text.len());
            let region = &text[schema_at..end];
            let Some(act) = region.find("\"action\"") else {
                continue;
            };
            let Some(enum_at) = region[act..].find("\"enum\"").map(|i| act + i) else {
                continue;
            };
            let Some(open) = region[enum_at..].find('[').map(|i| enum_at + i) else {
                continue;
            };
            let Some(close) = region[open..].find(']').map(|i| open + i) else {
                continue;
            };
            let entry = map.entry(name).or_default();
            for v in val_re.captures_iter(&region[open..close]) {
                entry.insert(v[1].to_string());
            }
        }
    }
    map
}

/// The bare identifiers of `call` that are parameter CLAIMS, with action-dispatch values removed.
///
/// Extracted so the exclusion rule is exercised by tests directly. Asserting it through a
/// re-implementation in the test body would be a second level testing its own copy — green
/// whatever the shipped rule does.
fn billable_bare(call: &LineCall, actions: &HashMap<String, HashSet<String>>) -> Vec<String> {
    let acts = actions.get(&call.tool);
    call.bare
        .iter()
        .filter(|b| !acts.is_some_and(|a| a.contains(*b)))
        .cloned()
        .collect()
}

/// Documents that assert what the tools accept **right now**.
///
/// Deliberately excludes `docs/issues/`, `docs/plans/`, `docs/superpowers/` and every archive:
/// a bug file recording that `call_graph(depth=2)` timed out is describing the world as it was,
/// and a spec proposing `references(kind="call")` is describing a world that does not exist yet.
/// Neither asserts the parameter exists, so neither is this class. Measured 2026-09-01: 32 hits
/// sit on those surfaces and every one sampled was a past or proposed state.
///
/// `docs/architecture/` was added 2026-09-06. It had been in neither the walk nor the exclusion
/// list above, so a reader auditing coverage met a thoughtful, complete-looking rationale that
/// simply did not mention it — which is the shape that stops anyone asking.
///
/// **It red on its first run, and not on what the bug predicted.** The bug cited 10 dead-tool call
/// sites in `augmented-artifacts.md` as the acceptance RED; by the time it was actioned all 10 had
/// been repaired by the collapse programme's own sweep, and a pre-check for retired tool names over
/// the directory found none. What it actually caught was `augmented-artifacts.md:75` — a malformed
/// `doc(action="augment", …, augment={prompt: ..., params=...)`, whose unclosed brace makes the
/// regex read `params=` as a top-level argument of `doc`, which has no such parameter. Line 210 of
/// the same file already carried the correct form, so the document disagreed with itself.
///
/// Worth the paragraph because the pre-check was *sound and still misleading*: it asked "are there
/// dead tool NAMES here?" and answered no, and that was generalised to "this addition will find
/// nothing". These two tests ask two questions — is the name live, and does the parameter exist —
/// and a survey of one says nothing about the other. Wiring was proved separately by planting a
/// dead call under the directory and watching this gate red, then reverting; the suite passing is
/// not what established it.
///
/// What adding a directory does NOT reach: bare prose that names a dead tool without writing a
/// call. That is [`CALL_OPEN`]'s anchor working as designed, and it is a different defect class
/// with its own bug file. A directory added to the walk is not the same as a file made correct.
fn present_tense_surfaces() -> Vec<PathBuf> {
    let root = repo_root();
    let mut out = Vec::new();

    fn walk_md(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk_md(&p, out);
            } else if p.extension().is_some_and(|x| x == "md") {
                out.push(p);
            }
        }
    }
    walk_md(&root.join("docs/manual"), &mut out);
    walk_md(&root.join("src/prompts/guides"), &mut out);
    // The prompt texts that moved into the box are read where they were read before the move:
    // `build.rs` puts them in the guides and in `source.md`, so a dead call or a bad parameter in
    // one reaches a model.
    walk_md(
        &root.join("docs/boxes/context-engineering/composition/files"),
        &mut out,
    );
    walk_md(&root.join("docs/architecture"), &mut out);

    for f in [
        "docs/PROGRESSIVE_DISCOVERABILITY.md",
        "docs/PROBES.md",
        "docs/RELEASE.md",
        "docs/TAXONOMY.md",
        "CLAUDE.md",
        "README.md",
        "CONTRIBUTING.md",
    ] {
        let p = root.join(f);
        if p.is_file() {
            out.push(p);
        }
    }
    out
}

/// One parameter claim, anchored to the tool whose parens it sits in.
struct Cite {
    file: String,
    line: usize,
    tool: String,
    param: String,
    /// Written as a bare identifier (`references(symbol, path)`) rather than `key=`. Carried
    /// so the failure message can quote the form the author actually used — telling someone
    /// their `references(name_path=` is wrong when the page says `references(name_path,` sends
    /// them looking for a string that is not there.
    bare: bool,
    /// The first 110 characters of the citing line, for a failure message to quote.
    text: String,
    /// The WHOLE citing line, trimmed. Separate from `text` because an exemption's snippet
    /// can sit anywhere in it: one `docs/PROBES.md` row runs to hundreds of characters, and
    /// matching a snippet against the truncated `text` would never find a mention past
    /// character 110.
    source: String,
}

/// One call found on one line: what it names, what it claims, and whether the scanner could
/// read it at all.
#[derive(Debug)]
struct LineCall {
    tool: String,
    params: Vec<String>,
    /// Arguments written as a BARE identifier — no `=`, no value. The manual's signature form
    /// (`references(name_path, path)`) names parameters this way, and [`params`] cannot see it
    /// because [`NAMED_ARG`] requires the `=`.
    ///
    /// Deliberately NOT merged into `params`: a bare identifier is ambiguous in a way a
    /// `key=` is not. It is a parameter NAME in `references(name_path, path)` and an argument
    /// VALUE in `symbols(main)` / `get_guide(librarian)`, and the two are byte-identical.
    /// Kept as a separate field so the caller decides, and so the ambiguity is visible in the
    /// type rather than resolved silently inside the walker.
    bare: Vec<String>,
    /// The argument span closed its `(` with a `{` or `[` still open. The call is malformed
    /// — or the scanner has met a shape it reads wrongly — and either way its `params` are a
    /// guess. See [`a_documented_call_closes_its_own_literals`].
    ///
    /// **Both halves of the condition are load-bearing, and the corpus is what taught it.**
    /// Flagging `nest > 0` alone fired on 8 correct documents, every one a call whose
    /// arguments WRAP across lines: the scan is per-line, so such a line ends with its `(`
    /// still open and its literal still open, which is indistinguishable from malformed by
    /// depth alone. Requiring the parenthesis to have CLOSED separates them — a wrapped call
    /// never reaches `)`, a malformed one does. Wrapped calls are a silent-miss shape, not a
    /// false-RED one, and belong to the scanner's own bug file rather than to this gate.
    unclosed: bool,
}

/// The per-line core of [`anchored_cites`], extracted so that the inputs this scanner reads
/// WRONG can be written as tests at all.
///
/// The extraction is part of the fix, not tidying around it. This defect is `IC-6` — a legal
/// syntax the scanner cannot represent — and that class's signature is *"no test can be
/// written, because the case cannot be expressed"*. Here that was true in a second, concrete
/// way: the only entry point walked the filesystem, so a fixture had nowhere to live except
/// the corpus this gate scans, and planting one there makes the gate's own input a fixture.
/// A pure function over one line gives the case somewhere to exist.
fn calls_on_line(line: &str) -> Vec<LineCall> {
    // Compiled once, not per line. The first cut of this extraction built all three inside
    // the function, so they were rebuilt for every LINE of every surface, taking this suite
    // from 0.32s to 133s. Invisible to every assertion here — all four tests still passed,
    // because a 400x slowdown is not a wrong answer. Recorded rather than quietly fixed: a
    // pure per-line function is the right shape for testability and the wrong shape for regex
    // construction, and the two are reconciled here rather than by giving up either.
    static OPEN: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static ARG: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static QUOTED: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let open = OPEN.get_or_init(|| regex::Regex::new(CALL_OPEN).unwrap());
    let arg = ARG.get_or_init(|| regex::Regex::new(NAMED_ARG).unwrap());
    let quoted = QUOTED.get_or_init(|| regex::Regex::new(r#""[^"]*"|'[^']*'"#).unwrap());

    let mut out = Vec::new();
    for c in open.captures_iter(line) {
        let tool = c[1].to_string();
        let after = c.get(0).unwrap().end();
        // The argument list, bounded by BALANCED delimiters and taken at this call's own
        // depth only. Every clause below is load-bearing.
        //
        // Running to the last `)` on the line billed a neighbouring call's arguments to this
        // one — `artifact_augment(merge=…)` sitting after `artifact(…)` produced a phantom
        // `artifact(merge=`, and the report was 20 violations of which 14 were that. Taking
        // nested PAREN depth would bill an inner call's arguments to the outer one.
        //
        // `{}` and `[]` count alongside `()` because a `key=value` inside an object or array
        // literal is an argument of NOTHING — it is a field of that literal. Counting parens
        // alone billed it to the enclosing call and produced a false RED naming a real tool
        // and a real-looking parameter, with nothing pointing at the nesting as the cause.
        // The corpus dodged it by writing `:` inside `{}`, which is the house style anyway —
        // so a parser limitation silently dictated a prose convention.
        //
        // Delimiters inside a double-quoted string are not counted, because `json_path=
        // "$.rows[*].id"` would otherwise open a literal that the rest of the span never
        // closes, dropping every argument after it. Single quotes are deliberately NOT
        // tracked: an apostrophe in prose ("the tool's `doc(action=…)`") is far commoner
        // here than a single-quoted argument, and treating one as a string opener would
        // swallow real calls. `quoted` below still blanks both for the `=` scan, where a
        // stray apostrophe costs nothing.
        let mut paren = 1usize;
        let mut nest = 0usize;
        let mut in_str = false;
        let mut closed = false;
        let mut span = String::new();
        for ch in line[after..].chars() {
            if ch == '"' {
                in_str = !in_str;
            } else if !in_str {
                match ch {
                    '(' => paren += 1,
                    ')' => {
                        paren -= 1;
                        if paren == 0 {
                            closed = true;
                            break;
                        }
                    }
                    '{' | '[' => nest += 1,
                    '}' | ']' => nest = nest.saturating_sub(1),
                    _ => {}
                }
            }
            if paren == 1 && nest == 0 {
                span.push(ch);
            }
        }
        // Blanked so an `=` inside a string literal (`grep(pattern="a=b")`) cannot be read as
        // a named argument.
        let span = quoted.replace_all(&span, "");
        // A chunk that is EXACTLY one lowercase identifier, with nothing else in it. The
        // strictness is the point: `include_body=true` and `path=…` both carry an `=` and are
        // excluded here because [`params`] already owns them, and a chunk holding anything
        // besides the identifier is not the manual's signature form.
        let bare: Vec<String> = span
            .split(',')
            .filter_map(|chunk| {
                let t = chunk.trim();
                let mut cs = t.chars();
                let head_ok = matches!(cs.next(), Some(c) if c.is_ascii_lowercase() || c == '_');
                let rest_ok = t
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
                (head_ok && rest_ok).then(|| t.to_string())
            })
            .collect();
        out.push(LineCall {
            tool,
            params: arg.captures_iter(&span).map(|a| a[1].to_string()).collect(),
            bare,
            unclosed: closed && nest > 0,
        });
    }
    out
}

/// Flat `(tool, param)` view of [`calls_on_line`], for tests that do not care about
/// malformedness.
fn named_args_on_line(line: &str) -> Vec<(String, String)> {
    calls_on_line(line)
        .into_iter()
        .flat_map(|c| {
            c.params
                .into_iter()
                .map(move |p| (c.tool.clone(), p))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn anchored_cites() -> Vec<Cite> {
    let root = repo_root();
    let actions = tool_actions();
    let mut out = Vec::new();
    for path in present_tense_surfaces() {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .display()
            .to_string();
        for (i, line) in text.lines().enumerate() {
            for call in calls_on_line(line) {
                let named = call.params.iter().cloned().map(|p| (p, false));
                // A bare identifier that is one of this tool's declared ACTION values is the
                // `doc(get)` dispatch shorthand, not a parameter claim. Excluded here rather
                // than in the assertion so both tests see the same population.
                let bare = billable_bare(&call, &actions)
                    .into_iter()
                    .map(|b| (b, true));
                for (param, is_bare) in named.chain(bare) {
                    out.push(Cite {
                        file: rel.clone(),
                        line: i + 1,
                        tool: call.tool.clone(),
                        param,
                        bare: is_bare,
                        text: line.trim().chars().take(110).collect(),
                        source: line.trim().to_string(),
                    });
                }
            }
        }
    }
    out
}

/// What one surface's fenced ` ```json ` blocks yielded.
///
/// The two counters are not bookkeeping. A parser that silently declines everything satisfies
/// every assertion about what it finds, so the population it *refuses* has to be as visible as
/// the population it reads — which is the same defect, one level up, that this whole file exists
/// to catch.
#[derive(Default)]
struct PayloadScan {
    /// Objects carrying both `"tool"` and `"arguments"` — the shape that is a real call.
    cites: Vec<Cite>,
    /// Fenced json blocks that parsed as JSON, payload or not.
    parsed: usize,
    /// Fenced json blocks `serde_json` refused — elisions (`…`), fragments, deliberate
    /// non-examples. Skipping them is correct; skipping them SILENTLY is not.
    unparseable: usize,
}

/// Argument keys named in the manual's JSON payload form.
///
/// **A second parser, deliberately, and the parent bug (`da911452d5a00116`) said so.**
/// [`CALL_OPEN`] anchors on `name(`, and the payload form has no paren — it uses `:` and `{`.
/// Widening `\b…\(` to reach it would mean matching bare prose, which is how the guard would
/// start reporting on English.
///
/// **This input is real JSON, which is the whole reason this is cheap.** The parent bug had to
/// invent a `<placeholder>` escape because its input was prose and a parser over prose owes one
/// (`IC-6`). A fenced ` ```json ` block either parses or it does not — no grammar to design, no
/// escape to invent, no house convention silently dictated by a scanner.
fn json_payload_cites() -> PayloadScan {
    let root = repo_root();
    let mut out = PayloadScan::default();

    for path in present_tense_surfaces() {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .display()
            .to_string();

        let lines: Vec<&str> = text.lines().collect();
        let mut i = 0usize;
        while i < lines.len() {
            if lines[i].trim_start().starts_with("```json") {
                let open = i;
                let mut j = i + 1;
                while j < lines.len() && !lines[j].trim_start().starts_with("```") {
                    j += 1;
                }
                let block = lines[open + 1..j.min(lines.len())].join("\n");
                match serde_json::from_str::<serde_json::Value>(&block) {
                    Ok(v) => {
                        out.parsed += 1;
                        // One block may hold a single call or an array of them.
                        let items: Vec<&serde_json::Value> = match v.as_array() {
                            Some(a) => a.iter().collect(),
                            None => vec![&v],
                        };
                        for item in items {
                            let (Some(tool), Some(args)) = (
                                item.get("tool").and_then(serde_json::Value::as_str),
                                item.get("arguments").and_then(serde_json::Value::as_object),
                            ) else {
                                continue; // a config example, not a call — parsed, not a payload
                            };
                            for key in args.keys() {
                                out.cites.push(Cite {
                                    file: rel.clone(),
                                    line: open + 1,
                                    tool: tool.to_string(),
                                    param: key.clone(),
                                    bare: false,
                                    text: format!("{{\"tool\": \"{tool}\", \"arguments\": {{…}}}}"),
                                    source: format!(
                                        "{{\"tool\": \"{tool}\", \"arguments\": {{…}}}}"
                                    ),
                                });
                            }
                        }
                    }
                    Err(_) => out.unparseable += 1,
                }
                i = j + 1;
            } else {
                i += 1;
            }
        }
    }
    out
}

/// A present-tense document naming a parameter its tool does not declare.
///
/// The failure this catches is not "a reader is misinformed". A document naming a parameter that
/// does not exist sends an agent to call it, and codescout's tools ignore unknown keys rather
/// than rejecting them (`IC-15`), so the call *succeeds* and silently does something else.
#[test]
fn a_documented_tool_parameter_exists_on_that_tool() {
    let schemas = tool_params();
    let mut bad: Vec<String> = Vec::new();

    for c in anchored_cites() {
        let Some(params) = schemas.get(&c.tool) else {
            continue; // not a tool, or no schema — the sibling test owns that case
        };
        if !params.contains(&c.param) {
            let mut known: Vec<&str> = params.iter().map(String::as_str).collect();
            known.sort_unstable();
            let form = if c.bare {
                format!("`{}({}` — bare, no `=`", c.tool, c.param)
            } else {
                format!("`{}({}=`", c.tool, c.param)
            };
            bad.push(format!(
                "  {}:{}\n      {} — {} has no such parameter.\n      line: {}\n      declared: {}",
                c.file,
                c.line,
                form,
                c.tool,
                c.text,
                known.join(", ")
            ));
        }
    }

    assert!(
        bad.is_empty(),
        "{} present-tense document(s) name a tool parameter that does not exist.\n\n{}\n\n\
             Fix the document, or — if the parameter is proposed rather than shipped — move the \
             claim to a spec or plan, which this scan deliberately does not read.\n\n\
             IF THE CITATION IS `tool(ident)` WITH NO `=`, READ THIS FIRST. The scan bills bare \
             identifiers because the manual names parameters that way 97 times, and \
             `references(name_path, path)` rotted inside that blind spot for the whole life of \
             its bug file. Two forms are excused and a third is your escape:\n  \
             - an ACTION value (`doc(get)`, `librarian(reindex)`) is dispatch shorthand and is \
             skipped, read from the schema's own `enum` — so a RETIRED action stops being excused \
             the moment it leaves the schema, which is why they are not allow-listed.\n  \
             - a real parameter is simply correct and never reaches here.\n  \
             - IF YOU MEANT A VALUE, NOT A PARAMETER NAME, WRITE `tool(<placeholder>)`. \
             `symbols(<found_file>)` reads as a value to a human and is invisible to this scan, \
             because `<` is not an identifier character. That is the escape this parser owes you, \
             and it is why there is no allowlist to add yourself to. Better still, name the \
             parameter too — `symbols(path=<found_file>)` tells the reader which slot the value \
             goes in, which the bare form never did.\n\n\
             IF THE PARAMETER LOOKS CORRECT, suspect the scanner before the document — and it \
             will not volunteer this, so it is written here. It reads one LINE at a time and \
             counts `()`, `{{}}` and `[]` outside double-quoted strings to find a call's own \
             arguments. Two shapes it gets wrong:\n  \
             - a `key=value` inside an object or array literal belongs to that literal, not to \
             the call. That is fixed and pinned, but a THIRD nesting form would land here \
             looking exactly like a real violation.\n  \
             - single quotes are not tracked as strings (an apostrophe in prose is commoner \
             here than a single-quoted argument), so `'a=b'` inside a call still reads as a \
             named argument.\n  \
             There is no escape at the citation site: a fenced block is not exempt and the \
             scanner cannot be told to skip a line. Rewrite the example, and add the shape to \
             the scanner's bug file rather than working around it silently — the last time a \
             limitation here was worked around, it silently dictated a prose convention and \
             nothing recorded that it had.",
        bad.len(),
        bad.join("\n\n")
    );
}

/// One exempted prose mention: the file it sits in, the word [`CALL_OPEN`] mistook for a tool, and
/// a `snippet` that identifies the citing LINE by what it says.
///
/// A struct rather than a `(&str, &str, &str)` tuple because all three fields are strings, so a
/// transposed tuple compiles and then exempts nothing — or the wrong thing.
struct AnchorFalsePositive {
    file: &'static str,
    tool: &'static str,
    /// A substring of the WHOLE citing line ([`Cite::source`]) — content, not coordinate. A
    /// line number is falsified by any insertion above it, and a falsified coordinate fails in
    /// two directions: loud when the shifted mention is reported, SILENT when a different
    /// line lands on the exempted coordinate and is quietly waved through. A snippet that
    /// stops matching reds instead, at the exemption, naming a real edit to the text.
    snippet: &'static str,
}

impl AnchorFalsePositive {
    fn covers(&self, c: &Cite) -> bool {
        self.file == c.file && self.tool == c.tool && c.source.contains(self.snippet)
    }
}

/// One finding per exemption that does not name exactly ONE citation site in `cites`.
///
/// The other half of keying on content. A snippet that matches nothing means the mention was
/// edited or deleted, so the exemption is dead weight that still reads as protection. A snippet
/// that matches two lines means the second is waved through unseen — the disambiguator half of
/// `issue-clusters:IC-6`, which a first-match exemption would reproduce inside the repair for
/// its escape half. An empty snippet is refused outright: it covers every call to that tool in
/// that file, which is the bare-word key this list deliberately does not have.
///
/// Counts distinct LINES, not cites: one line carrying two named arguments is one site.
fn exemption_defects(list: &[AnchorFalsePositive], cites: &[Cite]) -> Vec<String> {
    list.iter()
        .filter_map(|e| {
            if e.snippet.is_empty() {
                return Some(format!(
                    "  ({}, `{}`): the snippet is EMPTY, so it covers every `{}(…)` in that file",
                    e.file, e.tool, e.tool
                ));
            }
            let sites: BTreeSet<usize> = cites
                .iter()
                .filter(|c| e.covers(c))
                .map(|c| c.line)
                .collect();
            match sites.len() {
                1 => None,
                0 => Some(format!(
                    "  ({}, `{}`, {:?}): no longer finds its text on any line — the mention was \
                     edited or removed, so this entry exempts nothing",
                    e.file, e.tool, e.snippet
                )),
                n => Some(format!(
                    "  ({}, `{}`, {:?}): matches {n} different lines ({sites:?}) — the extras are \
                     exempted unseen; lengthen the snippet until it names one",
                    e.file, e.tool, e.snippet
                )),
            }
        })
        .collect()
}

/// Anchored-call false positives: [`CALL_OPEN`] matched `word(` in prose that is not a tool
/// call at all — code quoted as a worked example, or an action name used as shorthand for
/// `doc(action="…")`. **Not** `ALIAS_ALLOWLIST`: that constant is for a live tool cited under
/// another name, and every entry here names no tool, live or dead. Keyed on `(file, tool, snippet)`
/// — the file, the word, and a piece of the citing line's own text — never on the bare word,
/// so a real dead-tool call that happens to share one of these words elsewhere is still caught;
/// widening this to a bare-word denylist would silently blind the guard to that case. Never on a
/// line number either, which any row inserted above the mention falsifies (see
/// [`AnchorFalsePositive::snippet`]). [`exemption_defects`] keeps each entry honest.
///
/// Surfaced 2026-09-19 when `stale_tool_call_findings` stopped skipping every single-word
/// (no-underscore) citation — see `docs/issues/2026-09-02-both-doc-citation-guards-skip-
/// half-the-corpus-without-saying-so.md` § Fix: *"decide what to do with the unrecognised
/// bucket… its size is unknown until measured."* Measured here: 4, all verified by hand; 3
/// remain, since the tracker-conventions `find(…)` mention was rewritten into a real
/// `doc(action="find", …)` call on 2026-09-24.
const ANCHOR_FALSE_POSITIVES: &[AnchorFalsePositive] = &[
    // `for(i=3;i<=n;i++) if(a[i]~/^[A-Z]+$/) print a[i]` — an awk one-liner quoted verbatim
    // as a worked example. `for` is awk syntax, not a codescout tool.
    AnchorFalsePositive {
        file: "docs/TAXONOMY.md",
        tool: "for",
        snippet: "for(i=3;i<=n;i++)",
    },
    // "a test that reaches a `#[cfg(feature = \"http\")]` item" — a Rust attribute
    // quoted in prose, not a call.
    AnchorFalsePositive {
        file: "CONTRIBUTING.md",
        tool: "cfg",
        snippet: "#[cfg(feature = \"http\")]",
    },
    // `doc.find_iter(kind="bug", ...)` in the scripting guide's worked example: a method of the
    // Python helper behind `codescout py`, not a tool. The `doc` tool's one `find` action is
    // `doc.find`; `find_iter` pages that action client-side.
    AnchorFalsePositive {
        file: "src/prompts/guides/scripting.md",
        tool: "find_iter",
        snippet: "doc.find_iter(kind=\"bug\", status=\"open\")",
    },
];

/// Findings for [`a_documented_call_names_a_live_tool`], deduplicated by `(file, line, tool)` —
/// one call site is one finding, however many named arguments it carries. Filed as
/// `docs/issues/archive/2026-09-02-doc-tool-refs-counts-call-param-pairs-as-documents.md`:
/// [`anchored_cites`] emits one [`Cite`] per named argument, which is the right grain for
/// [`a_documented_tool_parameter_exists_on_that_tool`] but not for this per-tool question — do
/// NOT reuse this dedup there, its grain is already correct.
fn stale_tool_call_findings(
    cites: &[Cite],
    names: &HashSet<String>,
    allowed: &HashSet<&str>,
) -> Vec<String> {
    let mut seen: HashSet<(String, usize, String)> = HashSet::new();
    let mut bad = Vec::new();

    for c in cites {
        if c.bare {
            continue;
        }
        if names.contains(&c.tool) || allowed.contains(c.tool.as_str()) {
            continue;
        }
        if ANCHOR_FALSE_POSITIVES.iter().any(|e| e.covers(c)) {
            continue;
        }
        if !seen.insert((c.file.clone(), c.line, c.tool.clone())) {
            continue;
        }
        bad.push(format!(
            "  {}:{}\n      `{}(…)` names no registered tool.\n      line: {}",
            c.file, c.line, c.tool, c.text
        ));
    }
    bad
}

/// An anchored call to a name no tool answers to.
///
/// Separate from the parameter test because the remedies differ: a wrong parameter is a one-token
/// edit, a retired tool name means the page describes an interface that no longer exists and
/// usually needs rewriting rather than patching.
#[test]
fn a_documented_call_names_a_live_tool() {
    let cites = anchored_cites();
    let names = tool_names();
    let allowed: HashSet<&str> = ALIAS_ALLOWLIST.iter().copied().collect();
    let checked = cites.iter().filter(|c| !c.bare).count();
    let bad = stale_tool_call_findings(&cites, &names, &allowed);

    assert!(
        bad.is_empty(),
        "{} stale call(s) name a tool that does not exist (checked {checked} of {} anchored \
         citations; a bare dispatch-shorthand citation is excluded from this check by \
         `stale_tool_call_findings` itself, which is a different exclusion from the one this \
         count would otherwise hide).\n\n{}\n\n\
         If the name is a live alias, add it to ALIAS_ALLOWLIST with the declaration site — \
         but read that constant's comment first: the last candidate for it was a gap in this \
         file's own extractor, not a real alias.",
        bad.len(),
        cites.len(),
        bad.join("\n\n")
    );
}

/// A stale call carrying multiple named arguments must be reported once, not once per argument —
/// the defect fixed alongside this test in
/// `docs/issues/archive/2026-09-02-doc-tool-refs-counts-call-param-pairs-as-documents.md`. Keyed on the
/// emitted text rather than the count alone, so a dedup that over-collapses (e.g. keying on
/// `file` alone) cannot pass this by producing a smaller but still-wrong number.
#[test]
fn a_stale_call_is_reported_once_regardless_of_argument_count() {
    let cite = |param: &str| Cite {
        file: "docs/example.md".to_string(),
        line: 335,
        tool: "artifact_event".to_string(),
        param: param.to_string(),
        bare: false,
        text: "`artifact_event(action=\"list\", artifact_id=X)`".to_string(),
        source: "`artifact_event(action=\"list\", artifact_id=X)`".to_string(),
    };
    let cites = vec![cite("action"), cite("artifact_id")];
    let names = tool_names();
    let allowed: HashSet<&str> = ALIAS_ALLOWLIST.iter().copied().collect();

    let bad = stale_tool_call_findings(&cites, &names, &allowed);

    assert_eq!(
        bad.len(),
        1,
        "one call carrying two named arguments must produce one finding, not one per argument: {bad:?}"
    );
    assert!(
        bad[0].contains("artifact_event"),
        "the one finding must still name the offending tool: {bad:?}"
    );
}

/// A retired tool name with no underscore (`artifact`, since renamed to `doc`) must be
/// reported as stale, not silently skipped by a name-shape heuristic.
///
/// Filed as `docs/issues/2026-09-02-both-doc-citation-guards-skip-half-the-corpus-without-
/// saying-so.md`: the old guard's `!c.tool.contains('_')` bailed out before checking the
/// registry at all, so every single-word tool citation — live or dead — went unexamined.
/// `artifact` is a real fixture, not a synthetic one: it is the tool this file's own `doc`
/// replaced, so it is guaranteed retired rather than merely assumed to be.
#[test]
fn a_retired_single_word_tool_name_is_reported_not_skipped() {
    let names = tool_names();
    assert!(
        !names.contains("artifact"),
        "fixture assumption broken: \"artifact\" is registered as a live tool again — \
         pick a different retired single-word name for this fixture"
    );

    let cite = Cite {
        file: "docs/example.md".to_string(),
        line: 42,
        tool: "artifact".to_string(),
        param: "action".to_string(),
        bare: false,
        text: "`artifact(action=\"get\")`".to_string(),
        source: "`artifact(action=\"get\")`".to_string(),
    };
    let allowed: HashSet<&str> = ALIAS_ALLOWLIST.iter().copied().collect();

    let bad = stale_tool_call_findings(&[cite], &names, &allowed);

    assert_eq!(
        bad.len(),
        1,
        "a single-word tool name with no underscore must still be checked against the \
         registry, not skipped outright: {bad:?}"
    );
    assert!(
        bad[0].contains("artifact"),
        "the finding must name the offending tool: {bad:?}"
    );
}

/// `ANCHOR_FALSE_POSITIVES` is keyed on `(file, line, tool)`, not on the bare word — the same
/// word at a different citation site must still be caught. Guards against the exclusion
/// silently widening from "this exact prose example" to "any mention of `for`".
#[test]
fn the_anchor_false_positive_list_is_keyed_on_the_citation_site_not_the_word() {
    let names = tool_names();
    let allowed: HashSet<&str> = ALIAS_ALLOWLIST.iter().copied().collect();

    let cite = Cite {
        file: "docs/some-other-file.md".to_string(),
        line: 999,
        tool: "for".to_string(),
        param: String::new(),
        bare: false,
        text: "`for(…)` pretending to be a tool at a different site".to_string(),
        source: "`for(…)` pretending to be a tool at a different site".to_string(),
    };
    let bad = stale_tool_call_findings(&[cite], &names, &allowed);

    assert_eq!(
        bad.len(),
        1,
        "the same word at a citation site NOT in ANCHOR_FALSE_POSITIVES must still be \
         reported: {bad:?}"
    );
}
/// A citation as the scanner would emit it: `text` is the truncated quote, `source` the whole
/// line. The truncation is real, not decorative — the exemption tests below depend on a snippet
/// that sits PAST it, which is the shape of the `docs/PROBES.md` row this mechanism exists for.
fn cite_at(file: &str, line: usize, tool: &str, source: &str) -> Cite {
    Cite {
        file: file.to_string(),
        line,
        tool: tool.to_string(),
        param: String::new(),
        bare: false,
        text: source.chars().take(110).collect(),
        source: source.to_string(),
    }
}

/// The snippet the fixture exemption looks for, and a line carrying it AFTER 110 characters.
/// The padding is what makes `Cite::text` (110 chars) unable to contain the snippet, so an
/// implementation that matched against `text` instead of `source` fails
/// `an_exemption_follows_its_text_when_the_line_moves`. The padding's content is irrelevant;
/// its LENGTH is load-bearing — shorten it under 110 and that mutation survives.
const FIXTURE_SNIPPET: &str = "`sorted(x, key=f)` counts";
fn fixture_line() -> String {
    format!("| probe | {} {FIXTURE_SNIPPET} | more |", "z".repeat(150))
}
const FIXTURE: AnchorFalsePositive = AnchorFalsePositive {
    file: "docs/P.md",
    tool: "sorted",
    snippet: FIXTURE_SNIPPET,
};

/// The defect itself (`docs/issues/archive/2026-09-21-docs-commit-stales-a-line-keyed-exemption.md`):
/// the exemption must survive the mention MOVING. Two sites at different line numbers, one
/// text. Under the old `(file, line, tool)` key only the one at the keyed coordinate was
/// covered, and every row inserted above it reddened the gate for the whole checkout.
#[test]
fn an_exemption_follows_its_text_when_the_line_moves() {
    let src = fixture_line();
    assert!(
        !src.chars()
            .take(110)
            .collect::<String>()
            .contains(FIXTURE_SNIPPET),
        "fixture precondition: the snippet must sit past the 110-char `text` cut, or this \
         test cannot tell `source` from `text`"
    );
    for line in [203, 204, 9999] {
        assert!(
            FIXTURE.covers(&cite_at("docs/P.md", line, "sorted", &src)),
            "line {line}: the same mention must stay exempt wherever it moves to"
        );
    }
}

/// The other direction, and the reason content is the right key rather than merely a stable
/// one: the SAME coordinate, different text. A coordinate key waves this through silently; a
/// content key reds it. Same file, same tool, same line number as the exempted mention.
#[test]
fn a_different_line_at_the_same_coordinate_is_not_exempt() {
    let c = cite_at(
        "docs/P.md",
        203,
        "sorted",
        "| a different row | `sorted(items)` quoted for another reason |",
    );
    assert!(
        !FIXTURE.covers(&c),
        "text that no longer carries the snippet must not inherit the exemption by position"
    );
}

/// Each of the three fields must discriminate on its own: every case below agrees with the
/// fixture on the other two, so only the field under test can refuse it.
#[test]
fn an_exemption_requires_the_file_and_the_tool_to_agree_as_well() {
    let src = fixture_line();
    assert!(
        !FIXTURE.covers(&cite_at("docs/OTHER.md", 203, "sorted", &src)),
        "the same word and text in another file is a different site"
    );
    assert!(
        !FIXTURE.covers(&cite_at("docs/P.md", 203, "reversed", &src)),
        "another tool word on the same line is a different citation"
    );
}

/// `exemption_defects` is the half of this mechanism that does the work the line number used
/// to do, so it is tested to FIRE, not only to be quiet: the real-corpus assertion below is an
/// `is_empty()`, monotone under a detector that returns nothing.
#[test]
fn a_healthy_exemption_names_exactly_one_site_and_is_not_a_defect() {
    let src = fixture_line();
    // One line, two named arguments: two cites, ONE site. Counting cites would call this two.
    let cites = vec![
        cite_at("docs/P.md", 7, "sorted", &src),
        cite_at("docs/P.md", 7, "sorted", &src),
    ];
    assert!(
        exemption_defects(&[FIXTURE], &cites).is_empty(),
        "one line is one site however many cites it carries"
    );
}

#[test]
fn an_exemption_whose_text_is_gone_is_named_not_silently_dead() {
    let cites = vec![cite_at("docs/P.md", 7, "sorted", "an unrelated row")];
    let d = exemption_defects(&[FIXTURE], &cites);
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(
        d[0].contains("no longer finds its text"),
        "the zero-site branch must say THAT, not the ambiguity message: {d:?}"
    );
    assert!(
        d[0].contains(FIXTURE_SNIPPET),
        "the finding must quote the snippet so the reader can find the entry: {d:?}"
    );
}

#[test]
fn an_exemption_matching_two_lines_is_refused_rather_than_first_matched() {
    let src = fixture_line();
    let cites = vec![
        cite_at("docs/P.md", 7, "sorted", &src),
        cite_at("docs/P.md", 90, "sorted", &src),
    ];
    let d = exemption_defects(&[FIXTURE], &cites);
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(
        d[0].contains("matches 2 different lines"),
        "the many-site branch must say THAT, not the dead-entry message: {d:?}"
    );
}

#[test]
fn an_empty_snippet_is_refused_even_when_it_would_match_one_site() {
    let empty = AnchorFalsePositive {
        snippet: "",
        ..FIXTURE
    };
    // Exactly one cite, so the site count alone would pass it — only the explicit refusal can
    // catch the bare-word key this list must not have.
    let cites = vec![cite_at("docs/P.md", 7, "sorted", "anything at all")];
    let d = exemption_defects(&[empty], &cites);
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0].contains("EMPTY"), "{d:?}");
}

/// The standing check on the real corpus: every shipped exemption still finds its text on
/// exactly one line. This is what turns a drifted or edited mention from a silent dead entry
/// (or a silently wrong exemption) into a red that names the entry.
#[test]
fn every_anchor_exemption_still_names_exactly_one_citation_site() {
    let defects = exemption_defects(ANCHOR_FALSE_POSITIVES, &anchored_cites());
    assert!(
        defects.is_empty(),
        "{} exemption(s) in ANCHOR_FALSE_POSITIVES no longer name exactly one citation site:\n\n\
         {}\n\n\
         The prose they exempted was edited, moved to a file they do not name, or now has a \
         twin. Re-point the entry at the mention's current text, or delete it if the mention \
         is gone.",
        defects.len(),
        defects.join("\n")
    );
}

/// Non-vacuity. Both assertions above are `is_empty()`, which is **monotone under removal** — a
/// scan that reads nothing, a regex that matches nothing, or a surface list that resolves to no
/// files all produce exactly the silence they assert. None of that is detectable from the
/// passing side, which is `CLAUDE.md` § *Testing Discipline*'s first law and the whole of
/// `IC-16`.
///
/// So this pins the population from below, with a known-good citation that must resolve. If the
/// extractor breaks, the corpus empties, or `doc` loses its `action` parameter, this fails
/// while its two siblings stay green.
#[test]
fn the_scan_is_not_reading_an_empty_corpus() {
    let surfaces = present_tense_surfaces();
    assert!(
        surfaces.len() > 50,
        "present-tense surface list collapsed to {} files — the two siblings would pass \
             vacuously",
        surfaces.len()
    );
    assert!(
        surfaces.iter().any(|p| p
            .to_string_lossy()
            .contains("context-engineering/composition/files/")),
        "the scan does not read the prompt texts in the box: a dead call in one of them would \
             pass unseen"
    );

    let schemas = tool_params();
    assert!(
        schemas.len() > 20,
        "only {} tool schemas extracted — the parameter test would skip nearly every citation",
        schemas.len()
    );
    assert!(
        tool_names().contains("activate_project"),
        "`activate_project` is declared as `const NAME` (src/tools/config/mod.rs); losing it \
             means the extractor is back to reading only `fn name()`, and every const-declared \
             tool would read as retired"
    );

    let cites = anchored_cites();
    assert!(
        cites.len() > 200,
        "only {} anchored citations found across {} files — measured 313 on 2026-09-01 and 713 \
             on 2026-09-12, so this population GROWS with the corpus and a reading far above \
             either is expected, not a defect. The floor is deliberately far below both: it \
             exists to catch a collapse to double digits, which means the regex or the walk is \
             broken, and it is not a ratchet.",
        cites.len(),
        surfaces.len()
    );

    // A citation that must resolve: `doc(action=…)` is the single most cited call in this
    // repo's documentation, and `action` is its required discriminator.
    let resolved = cites.iter().any(|c| c.tool == "doc" && c.param == "action");
    assert!(
        resolved,
        "no `doc(action=` citation resolved — the scan is running but reading the wrong \
             thing"
    );

    // And the schema side must actually contain it, or the parameter test accepts anything.
    let params: BTreeSet<String> = schemas
        .get("doc")
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .collect();
    assert!(
        params.contains("action"),
        "doc's extracted schema has no `action` key — got {params:?}"
    );
}

/// The reproduction from
/// `docs/issues/archive/2026-09-02-anchored-cites-tracks-parens-but-not-braces-so-nested-object-args-misattribute.md`,
/// and the first test this scanner was ever able to have. Before `calls_on_line` was
/// extracted, the only entry point walked the corpus, so expressing this case meant planting
/// it in a document the gate scans — which is why an `IC-6` member sat filed-but-untested for
/// ten days.
///
/// `prompt`, `params` and `inner` are fields of an object literal, so they are arguments of
/// NOTHING. Billed to `doc`, each is a false RED naming a real tool and a plausible parameter.
#[test]
fn a_named_argument_inside_a_nested_object_is_not_billed_to_the_outer_call() {
    let got = named_args_on_line(
        r#"doc(action="augment", id="x", augment={prompt=1, params={inner=2}})"#,
    );
    let params: Vec<&str> = got.iter().map(|(_, p)| p.as_str()).collect();
    assert_eq!(
        params,
        vec!["action", "id", "augment"],
        "expected only `doc`'s own three arguments. Extra names mean literal nesting is being \
         billed to the enclosing call (the filed defect); MISSING names mean the walker now \
         over-suppresses and real citations are being dropped, which turns this whole gate \
         green for the wrong reason. Both directions are failures and this assertion is \
         deliberately an equality, not a `contains`."
    );
}

/// Over-match guard for the fix above, and not a hypothetical one: `read_file(path,
/// headings=[...])` is the exact shape of a live violation that `CALL_OPEN`'s own doc comment
/// records this gate catching in the manual's *Recommended Workflow* table. A depth-aware
/// walker that suppressed a `key=` merely for sitting NEAR a literal would lose it and look
/// like a clean fix.
#[test]
fn a_key_whose_value_is_a_literal_is_still_billed_to_the_call() {
    let got = named_args_on_line("read_file(path, headings=[...])");
    assert!(
        got.contains(&("read_file".into(), "headings".into())),
        "`headings=` is the call's own argument — only its VALUE is nested. Suppressing it \
         would silence a violation this gate is documented as having caught: {got:?}"
    );
}

/// The second latent case named in the same bug: a delimiter inside a string literal was
/// counted as real, because quoted spans are blanked only after the walk. An unbalanced one
/// opened a literal the span never closed, dropping every argument after it — a SILENT loss,
/// the opposite failure direction from the false RED above and the more dangerous one.
///
/// Fixed by making the walk quote-aware rather than by blanking the line first: blanking
/// first would let a prose apostrophe (`the tool's ...`) swallow a real call.
#[test]
fn an_unbalanced_delimiter_inside_a_string_does_not_swallow_the_rest_of_the_span() {
    let got = named_args_on_line(r#"grep(pattern="a[b", glob="x")"#);
    let params: Vec<&str> = got.iter().map(|(_, p)| p.as_str()).collect();
    assert_eq!(
        params,
        vec!["pattern", "glob"],
        "the `[` lives inside a string literal and opens nothing. Losing `glob` means the \
         walker counted it: every argument after an unbalanced delimiter in a string goes \
         unscanned, and the gate reports green over them."
    );
}

/// Pins the two behaviours the walker already had, so the depth change above cannot quietly
/// cost either. The neighbouring-call case was measured: running to the last `)` on the line
/// produced 20 reported violations of which 14 were phantoms billed across calls.
#[test]
fn the_walker_still_separates_neighbouring_calls_and_ignores_quoted_equals() {
    let neighbours = named_args_on_line("artifact(id=1) and artifact_augment(merge=true)");
    assert_eq!(
        neighbours,
        vec![
            ("artifact".to_string(), "id".to_string()),
            ("artifact_augment".to_string(), "merge".to_string()),
        ],
        "a neighbouring call's arguments must not be billed to this one: {neighbours:?}"
    );

    let quoted = named_args_on_line(r#"grep(pattern="a=b")"#);
    assert_eq!(
        quoted,
        vec![("grep".to_string(), "pattern".to_string())],
        "`a=b` is inside a string literal and names no parameter: {quoted:?}"
    );
}

/// **The catch the depth fix would otherwise have SILENTLY removed, converted into a louder
/// one.** `present_tense_surfaces`' own doc comment records this gate catching
/// `augment={prompt: ..., params=...)` — a malformed call whose unclosed brace made the
/// paren-only walker read `params=` as a top-level argument of `doc`. Counting braces makes
/// that field fall at depth 1, so the malformed document would now pass unremarked.
///
/// Rather than accept that trade, the walker records `unclosed` and this reports it. The
/// class's standing remedy is to say so at the refusal site: a scanner that cannot read a
/// line should name it, not guess and not shrug.
#[test]
fn a_documented_call_closes_its_own_literals() {
    let root = repo_root();
    let mut bad: Vec<String> = Vec::new();
    for path in present_tense_surfaces() {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .display()
            .to_string();
        for (i, line) in text.lines().enumerate() {
            for call in calls_on_line(line) {
                if call.unclosed {
                    bad.push(format!(
                        "  {}:{}\n      `{}(` closes its parenthesis with a `{{` or `[` still \
                         open\n      line: {}",
                        rel,
                        i + 1,
                        call.tool,
                        line.trim().chars().take(110).collect::<String>()
                    ));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} documented call(s) close a parenthesis with an object or array literal still \
         open.\n\n{}\n\n\
         The document is almost certainly missing a `}}` or `]` \u{2014} that is the shape this \
         caught when it was still doing so by accident, via a paren-only walker that billed \
         the orphaned field to the enclosing call. A call whose arguments merely WRAP across \
         lines is not this and is not reported here: its paren never closes on the line, so \
         the two are distinguishable. If the call really is well-formed, the scanner has met \
         a third shape — record it on its bug file rather than working around it silently.",
        bad.len(),
        bad.join("\n\n")
    );
}

/// Non-vacuity for the gate above, in both directions. An `unclosed` flag that never fires is
/// exactly the silence a correct corpus produces, so the passing side proves nothing on its
/// own; and a flag that fires on everything would make the gate unreadable rather than wrong.
#[test]
fn the_unclosed_flag_fires_on_the_malformed_form_and_not_the_correct_one() {
    let malformed = calls_on_line(r#"doc(action="augment", augment={prompt: 1, params=2)"#);
    assert!(
        malformed.iter().any(|c| c.tool == "doc" && c.unclosed),
        "the historical malformed line must be flagged: {malformed:?}"
    );
    let correct = calls_on_line(r#"doc(action="augment", augment={prompt: 1, params: 2})"#);
    assert!(
        correct.iter().all(|c| !c.unclosed),
        "the corrected form differs only by the closing brace and must NOT be flagged, or the \
         gate reds on every well-formed nested call: {correct:?}"
    );
    // The arm the corpus added. Flagging `nest > 0` alone fired on 8 correct documents, all
    // of this shape — a call whose arguments wrap, whose first line therefore ends with both
    // its paren and its literal open. Requiring the paren to have CLOSED is what separates
    // malformed from merely wrapped, and without this arm that distinction can be deleted
    // with the two assertions above still green.
    let wrapped = calls_on_line(r#"doc(update, id=X, patch={body_edits: [{"#);
    assert!(
        wrapped.iter().all(|c| !c.unclosed),
        "a call whose arguments wrap across lines is not malformed \u{2014} its paren never closes on \
         this line. Flagging it makes this gate red on correct documentation: {wrapped:?}"
    );
}

/// The manual's signature form names parameters, and the scan bills them.
///
/// The founding case: `references(name_path, path)` sat in three files for the whole life of
/// `43888bfe2327cbda` while this suite was green, because [`NAMED_ARG`] requires an `=` and the
/// signature form has none. Measured 2026-09-12 at `408709ea`: **97** bare identifiers in the
/// present-tense corpus are real parameters written this way — every one of them unguarded
/// until this landed, and any of them free to rot exactly as `name_path` did.
#[test]
fn the_signature_form_is_billed_as_a_parameter_claim() {
    let sig = calls_on_line("**`references(name_path, path)`**");
    assert_eq!(
        sig[0].bare,
        vec!["name_path", "path"],
        "both identifiers are claims, not just the first — an earlier draft of this scan read \
         only the leading argument and reported green over a live violation in the manual's own \
         Recommended Workflow table"
    );
    assert!(
        sig[0].params.is_empty(),
        "and they stay OUT of `params`, which means `key=`: a caller told their \
         `references(name_path=` is wrong goes looking for a string the page does not contain"
    );

    // The MIXED form, which is the commoner shape and the one a params-only scan reports on
    // while being silently partial about it.
    let mixed = calls_on_line("`edit_code(symbol, path, action=\"rename\", new_name)`");
    assert_eq!(mixed[0].params, vec!["action"], "the `=` argument");
    assert_eq!(
        mixed[0].bare,
        vec!["symbol", "path", "new_name"],
        "and the three the guard used to drop while reporting on the same line"
    );
}

/// Action-dispatch shorthand is not a parameter claim, and the exclusion is schema-derived.
#[test]
fn an_action_dispatch_value_is_not_billed_as_a_parameter() {
    let actions = tool_actions();
    assert!(
        actions.get("doc").is_some_and(|a| a.contains("get")),
        "control: the enum is actually being read. If this map is empty the whole exclusion \
         below is vacuous and every assertion in it passes by finding nothing"
    );

    for line in [
        "`doc(get)`",
        "`librarian(reindex)`",
        "`workspace(activate)`",
        "`memory(reviewed)`",
    ] {
        let c = &calls_on_line(line)[0];
        assert!(!c.bare.is_empty(), "the walker still SEES it: {line}");
        assert!(
            billable_bare(c, &actions).is_empty(),
            "{line} is dispatch shorthand and must not be billed"
        );
    }

    // Over-match guard, and the reason the exclusion is read from `enum` rather than
    // allow-listed: a bare identifier on the SAME tool that is not a declared action is still a
    // claim. A rule that simply excused every bare identifier on an action-bearing tool would
    // satisfy the four assertions above and catch nothing.
    let typo = &calls_on_line("`doc(hedaing)`")[0];
    assert_eq!(
        billable_bare(typo, &actions),
        vec!["hedaing"],
        "a non-action bare identifier on an action-bearing tool is still billed"
    );
}

/// `tool(<placeholder>)` is the escape, and it is the one this parser owes.
///
/// `IC-6`: a parser over a namespace must give the author a way to write a token that is not a
/// claim. Without it the only options are an allowlist — which silences real defects at the same
/// sites — or a corpus quietly edited to dodge the scanner with nothing recording that it had to
/// be, which this file's own history already did once.
#[test]
fn an_angle_bracket_placeholder_is_the_documented_escape() {
    let escaped = calls_on_line("`symbols(<found_file>)` — a VALUE, not a parameter name");
    assert!(
        escaped[0].bare.is_empty(),
        "`<` is not an identifier character, so the placeholder is not a claim: {:?}",
        escaped[0].bare
    );

    // Paired with its opposite direction. The assertion above is monotone under the scan going
    // dead — a walker that bills nothing at all satisfies it — so it is worth nothing alone.
    let unescaped = calls_on_line("`symbols(found_file)`");
    assert_eq!(
        unescaped[0].bare,
        vec!["found_file"],
        "the SAME site without the brackets is billed; that contrast is the whole test"
    );

    // And the form the corpus was rewritten to, which is strictly better documentation: it names
    // the slot the value goes in, which the bare form never did.
    let named = calls_on_line("`symbols(path=<found_file>)`");
    assert_eq!(named[0].params, vec!["path"], "the parameter IS checked");
    assert!(named[0].bare.is_empty(), "the value is not");
}

/// A JSON payload example names arguments its tool actually declares.
///
/// The second of the two forms `docs/manual` teaches, and the one
/// `a_documented_tool_parameter_exists_on_that_tool` cannot see: [`CALL_OPEN`] anchors on
/// `name(`, and `{"tool": "symbols", "arguments": {…}}` has no paren anywhere. Measured
/// 2026-09-13 at `d779fbd3`: **89 argument claims across 191 parsed blocks**, none of them under
/// any guard until this landed.
///
/// This is the surface a reader is most likely to COPY — it is a ready-made call — and codescout
/// drops unknown keys rather than rejecting them (`IC-15`), so a wrong key here produces a
/// successful call that quietly does something else.
#[test]
fn a_documented_json_payload_names_real_parameters() {
    let scan = json_payload_cites();
    let schemas = tool_params();

    // Non-vacuity FIRST, because every assertion below is satisfied by a parser that reads
    // nothing. Floors, not equalities: a doc edit should not red this, a parser that stopped
    // working should. Derivation — measured 2026-09-13 at `d779fbd3`: 191 parsed, 17 declined,
    // 89 cites. The floors sit ~20% under each so ordinary churn has room.
    assert!(
        scan.parsed >= 150,
        "only {} fenced json blocks parsed (was 191 on 2026-09-13). Either the corpus shrank a \
         lot or the block scanner stopped finding fences — check the ```json detection before \
         lowering this.",
        scan.parsed
    );
    assert!(
        scan.cites.len() >= 70,
        "only {} argument claims found (was 89 on 2026-09-13). Blocks are parsing, so this is \
         the `tool`+`arguments` shape recognition, not the fence scan.",
        scan.cites.len()
    );
    // The population the parser DECLINES, asserted rather than absorbed. Elisions and fragments
    // are legitimately unparseable; a sudden majority means the scanner is mis-slicing blocks.
    assert!(
        scan.unparseable * 4 < scan.parsed,
        "{} of {} fenced json blocks failed to parse — more than a quarter. That is a scanner \
         fault, not a corpus of elided examples (17 of 191 on 2026-09-13).",
        scan.unparseable,
        scan.parsed
    );

    let mut bad: Vec<String> = Vec::new();
    for c in &scan.cites {
        let Some(params) = schemas.get(&c.tool) else {
            continue; // not a tool — `a_documented_call_names_a_live_tool`'s business
        };
        if !params.contains(&c.param) {
            let mut known: Vec<&str> = params.iter().map(String::as_str).collect();
            known.sort_unstable();
            bad.push(format!(
                "  {}:{}\n      \"arguments\": {{ \"{}\": … }} — {} has no such parameter.\n      \
                 declared: {}",
                c.file,
                c.line,
                c.param,
                c.tool,
                known.join(", ")
            ));
        }
    }

    assert!(
        bad.is_empty(),
        "{} JSON payload example(s) name an argument their tool does not declare.\n\n{}\n\n\
         This form is checked by a SECOND parser, not by the prose scan — `CALL_OPEN` requires a \
         `(` and a payload has none. Two consequences worth knowing before you debug a surprise \
         here:\n  \
         - the input is real JSON, so there is no grammar to fight and no escape to invent. If a \
         block should not be scanned, it is not valid JSON or it lacks a `tool`/`arguments` \
         pair — do not reach for a marker.\n  \
         - the declared set above includes `workspace` for pinnable tools, because \
         `list_tools` INJECTS it between `input_schema()` and the wire. If a parameter you know \
         is real is reported missing, suspect that list: an extractor reading only the source \
         schema is narrower than the tool it checks, which is exactly the defect that surfaced \
         when this scan first ran.",
        bad.len(),
        bad.join("\n\n")
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// The YAML surface: `docs/augmentations/*.yaml` `prompt:` fields.
//
// This half reads the sidecar through the production reader (the librarian's sidecar loader).
// The markdown guards above do not.
// See `docs/conventions/gate-ordering.md` for the lanes.
// ─────────────────────────────────────────────────────────────────────────────

/// Every committed augmentation sidecar.
///
/// **Why a YAML file is a present-tense surface.** A sidecar's `prompt:` is not documentation
/// *about* an augmentation — it IS the augmentation's standing instruction, delivered into a
/// model's context verbatim on two paths. Confirmed at runtime 2026-09-20 against artifact
/// `f2ecdd76a6189efb`: `doc(action="gather", id=…)` returns it under a top-level `prompt` key
/// (`src/librarian/tools/refresh.rs`), and `librarian(action="context")` renders it as
/// `> Standing instruction: …` (`src/librarian/tools/context.rs`). Both were observed returning
/// the sidecar's own bytes, and `librarian(action="doctor")` reported `sidecar_shape_drift: 0`
/// project-wide, so the committed YAML *is* the live prompt rather than a copy of it. That was
/// the single premise
/// `docs/issues/archive/2026-09-02-augmentation-prompts-prescribe-dead-tools-and-no-gate-reads-yaml.md`
/// flagged as read-from-the-code-but-not-observed, and the reason its § Resume says to confirm
/// it before designing anything.
///
/// The observation above was made when `gather` existed and `refresh.rs` returned the prompt; both
/// are deleted. The prompt reaches a model today through `doc(action="get")`'s `augmentation`
/// block (`src/librarian/tools/get.rs`) and `librarian(action="context")`; that path has not been
/// observed at runtime.
///
/// Kept OUT of [`present_tense_surfaces`] deliberately. That walk yields `.md` paths whose lines
/// are file lines, and every consumer of it prints `file:line`. A prompt's line numbering
/// belongs to the YAML scalar, not to the file — see [`prompt_cites_from`].
fn augmentation_sidecars() -> Vec<PathBuf> {
    let dir = repo_root().join("docs/augmentations");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "yaml"))
        .collect();
    out.sort();
    out
}

/// The marker token this scanner answers to. Deliberately NOT `audit-doc-refs:ignore`.
const PROMPT_IGNORE_TOKEN: &str = "doc-tool-refs:ignore";

/// What a `<!-- doc-tool-refs:ignore … -->` marker on a prompt line suppresses.
///
/// **This scanner owes an escape** (`CLAUDE.md` § *Parsers Over a Namespace*, `IC-6`). An
/// augmentation prompt is prose, and prose has a legitimate reason to write a dead tool name as
/// a call: a "this used to be X" note, or a worked example of the form a rename replaced. With
/// no escape the only remedies are deleting correct history — which is `IC-6` again — or an
/// allowlist entry, which silences that site for every FUTURE defect as well.
///
/// Grammar borrowed from `audit_doc_refs`' `<!-- audit-doc-refs:ignore `tok` -->`
/// (`src/librarian/tools/audit_doc_refs/parser.rs`), including both of its rules: only the
/// LEADING run of backticked tokens is the target list, so the prose justifying the marker is
/// not read as more targets; and a scoped marker naming nothing degrades to the coarse form
/// rather than sitting silently inert.
///
/// **The TOKEN differs on purpose.** Reusing `audit-doc-refs:ignore` would mean a marker placed
/// for a stale-*path* reason silently also suppresses a dead-*tool* finding — precisely the
/// "a suppression that silently widens" failure `parse_ignore_marker`'s own comment warns about.
/// Same vocabulary, own name.
///
/// **Limitation, stated here rather than discovered later.** Suppression is per LINE, and 6 of
/// the 24 sidecars write `prompt:` as a single-quoted flow scalar — one line holding the whole
/// prompt. A bare marker there suppresses that entire prompt. On a flow scalar use the scoped
/// form; the bare form is only safe inside a `|` / `|-` literal block.
enum PromptIgnore {
    None,
    All,
    Only(Vec<String>),
}

impl PromptIgnore {
    fn blocks(&self, tool: &str) -> bool {
        match self {
            PromptIgnore::None => false,
            PromptIgnore::All => true,
            PromptIgnore::Only(targets) => targets.iter().any(|t| t == tool),
        }
    }
}

/// Read one prompt line's marker, if it carries one.
fn prompt_ignore(line: &str) -> PromptIgnore {
    let Some(at) = line.find("<!--") else {
        return PromptIgnore::None;
    };
    let Some(mut rest) = line[at + 4..]
        .trim_start()
        .strip_prefix(PROMPT_IGNORE_TOKEN)
    else {
        return PromptIgnore::None;
    };
    let mut targets: Vec<String> = Vec::new();
    loop {
        rest = rest.trim_start();
        let Some(body) = rest.strip_prefix('`') else {
            break;
        };
        let Some(end) = body.find('`') else { break };
        if end == 0 {
            break;
        }
        targets.push(body[..end].to_string());
        rest = &body[end + 1..];
    }
    if targets.is_empty() {
        PromptIgnore::All
    } else {
        PromptIgnore::Only(targets)
    }
}

/// One sidecar set's worth of prompt citations, plus what the reader could NOT read.
///
/// The counters are not bookkeeping — same argument as [`PayloadScan`], and sharper here: the
/// bug that motivated this whole surface IS a scan whose scope quietly excluded a population
/// while reporting green. A reader that declines a file satisfies every `is_empty()` assertion
/// downstream of it, so the refused set has to be as visible as the read one.
#[derive(Default)]
struct PromptScan {
    cites: Vec<Cite>,
    /// Sidecars whose `prompt:` was parsed and walked. The denominator.
    scanned: usize,
    /// Sidecars the YAML reader refused, each with its error. Asserted empty below.
    refused: Vec<String>,
    /// Call sites an ignore marker suppressed. Surfaced so a marker that silently widened to
    /// cover the corpus shows up as a number rather than as a clean report.
    suppressed: usize,
}

/// Read each sidecar's `prompt:` through the PRODUCTION reader and bill its tool calls.
///
/// **The YAML is parsed, never pattern-matched.**
/// `codescout::librarian::augmentation_sidecar::read` is the same function `reindex` restores an
/// augmentation with, so this gate and the runtime agree on what `prompt:` *is* by construction
/// rather than by two readers happening to match. A hand-rolled `^prompt:` block-scalar reader
/// was written first and rejected on measurement: **6 of the 24 sidecars write `prompt:` as a
/// single-quoted flow scalar** (`artifact-augmentation-followups`, `claim-decay`,
/// `code-dupes-backlog`, `retrieval-benchmark`, `system-retrospective-improvements`,
/// `test-escape-hardening`), and all 6 contain `doc(action=…)` calls — so that reader would have
/// silently declined a quarter of the population and reported green. That is this bug's own
/// shape, one level up.
///
/// **The heredoc tell** (`CLAUDE.md` § *Parsers Over a Namespace*): this parser's heredoc is the
/// block scalar body, where a line reading as a YAML key (`params:`, `render_template:`) is
/// DATA. Only a real YAML parser is guaranteed to treat it that way — the second reason the
/// production reader is used rather than a regex over `^prompt:`.
///
/// **Line numbers are scalar-relative, and the ADDRESS says so.** A YAML scalar's line 1 is not
/// the file's line 1, and neither the parser nor the sidecar struct carries spans. So a `Cite`
/// from this surface sets `file = "<path>#prompt"`: `docs/augmentations/x.yaml#prompt:12` cannot
/// be misread as a file line the way `docs/augmentations/x.yaml:12` would be. On a flow scalar
/// every citation is line 1 by construction; the finding quotes the offending text, which is
/// what you grep for. Documented rather than faked, per `IC-6` — a plausible-looking wrong line
/// number costs a reader more than an honest scalar-relative one.
///
/// **Grain is inherited from [`anchored_cites`] on purpose:** one `Cite` per named argument or
/// billable bare identifier, so a ZERO-argument call is not billed. Load-bearing, not an
/// oversight — `docs-trackers-tool-usage-patterns.yaml`'s prompt quotes
/// `build_system_prompt_draft()`, a Rust function, and billing zero-arg calls would report it as
/// a dead tool. The cost is a real blind spot: `some_dead_tool()` written with no arguments
/// goes unseen here, exactly as it does on the markdown surfaces.
fn prompt_cites_from(paths: &[PathBuf], root: &std::path::Path) -> PromptScan {
    let actions = tool_actions();
    let mut scan = PromptScan::default();
    for path in paths {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(path.as_path())
            .display()
            .to_string();
        let sidecar = match codescout::librarian::augmentation_sidecar::read(path) {
            Ok(s) => s,
            Err(e) => {
                scan.refused.push(format!("{rel}: {e}"));
                continue;
            }
        };
        scan.scanned += 1;
        let addr = format!("{rel}#prompt");
        for (i, line) in sidecar.prompt.lines().enumerate() {
            let ignore = prompt_ignore(line);
            for call in calls_on_line(line) {
                if ignore.blocks(&call.tool) {
                    scan.suppressed += 1;
                    continue;
                }
                let named = call.params.iter().cloned().map(|p| (p, false));
                let bare = billable_bare(&call, &actions)
                    .into_iter()
                    .map(|b| (b, true));
                for (param, is_bare) in named.chain(bare) {
                    scan.cites.push(Cite {
                        file: addr.clone(),
                        line: i + 1,
                        tool: call.tool.clone(),
                        param,
                        bare: is_bare,
                        text: line.trim().chars().take(110).collect(),
                        // INERT for the exemption list, and annotated so nobody credits it
                        // with coverage: `covers` tests `file` first, and this file is
                        // `<yaml>#prompt`, which no exemption names, so `source` is never read
                        // for a sidecar cite. Emptying it survives the mutation sweep
                        // (2026-10-01). It is plumbing the struct requires, not a guard.
                        source: line.trim().to_string(),
                    });
                }
            }
        }
    }
    scan
}

/// **The gate.** An augmentation `prompt:` naming a tool that does not exist.
///
/// This is the acceptance condition of
/// `docs/issues/archive/2026-09-02-augmentation-prompts-prescribe-dead-tools-and-no-gate-reads-yaml.md`:
/// *"a `docs/augmentations/*.yaml` prompt naming a dead tool must fail a gate. Today it fails
/// nothing."* It shares [`stale_tool_call_findings`], [`tool_names`] and [`calls_on_line`] with
/// the markdown surfaces rather than re-deriving any of them, so there is one notion of "a live
/// tool" in this file and not two.
///
/// **It is green on landing, and that is a measurement rather than a design goal.** The bug
/// recorded 20 offending prompts (6 × `artifact_augment(…)`, 14 × `artifact(action=…)`) on
/// branch `tool-collapse` at `5da2537d`, and its § Environment warns the count differs per
/// checkout. Re-measured on `experiments` 2026-09-20: **zero**. Every tool call across all 24
/// sidecars names `doc` or `librarian`, both live — the collapse programme's own sweep reached
/// them. The prompts were NOT repaired by this commit (the bug forbids that until Task 13), and
/// no path was allowlisted to reach this number; it is simply what the corpus now holds. The
/// half that was never done is the one done here: nothing was watching.
///
/// Because the real corpus can no longer produce the RED, the wiring is proved by
/// [`a_dead_tool_call_in_a_sidecar_prompt_is_reported`] against a seeded fixture read through
/// this same reader — and separately by a mutation on the production path, not on a fixture.
#[test]
fn an_augmentation_prompt_names_only_live_tools() {
    let root = repo_root();
    let scan = prompt_cites_from(&augmentation_sidecars(), &root);
    let names = tool_names();
    let allowed: HashSet<&str> = ALIAS_ALLOWLIST.iter().copied().collect();
    let bad = stale_tool_call_findings(&scan.cites, &names, &allowed);

    assert!(
        scan.refused.is_empty(),
        "{} sidecar(s) could not be read, so their prompts went UNSCANNED and the assertion \
         below is silent about them:\n{}",
        scan.refused.len(),
        scan.refused.join("\n")
    );

    assert!(
        bad.is_empty(),
        "{} augmentation prompt(s) call a tool that does not exist (scanned {} sidecars, {} \
         citations, {} call site(s) suppressed by an ignore marker).\n\n{}\n\n\
         An augmentation `prompt:` is EXECUTABLE PROSE: `doc(action=\"get\")` returns it to \
         the model in its `augmentation` block and `librarian(action=\"context\")` renders it as a standing instruction, so \
         a dead call here is delivered and acted on. Repair the prompt in the sidecar file \
         the document declares and commit it: every use reads the committed sidecar.\n\n\
         If the name is dead ON PURPOSE — a historical note, or a worked example of the form a \
         rename replaced — the escape is a marker on that line, scoped to the name:\n    \
         <!-- {} `old_tool_name` -->\n  \
         The bare form (no backticked names) suppresses every call on the line; on a \
         single-quoted flow scalar that is the WHOLE prompt, so prefer the scoped form there. \
         An address reads `<file>#prompt:<line>` — the line is the line of the YAML SCALAR, not \
         of the file; grep the quoted text.",
        bad.len(),
        scan.scanned,
        scan.cites.len(),
        scan.suppressed,
        bad.join("\n\n"),
        PROMPT_IGNORE_TOKEN
    );
}

/// The wiring proof: a seeded sidecar carrying a dead tool call must be REPORTED.
///
/// Written because the real corpus is green, and a green assertion over a clean corpus is
/// indistinguishable from a scan that reads nothing — `CLAUDE.md` § *Testing Discipline*, first
/// law. It goes through [`prompt_cites_from`] and [`stale_tool_call_findings`], i.e. the code
/// that ships, not a re-implementation of them.
///
/// `artifact_augment` is a real fixture, not a synthetic one: it is the tool this bug found 6
/// prompts still calling, deleted by Task 5 of the tool-surface-collapse plan.
#[test]
fn a_dead_tool_call_in_a_sidecar_prompt_is_reported() {
    let names = tool_names();
    assert!(
        !names.contains("artifact_augment"),
        "fixture assumption broken: `artifact_augment` is a registered tool again — pick \
         another retired name"
    );

    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(
        tmp.path().join("seeded.yaml"),
        "schema_version: 1\nprompt: |-\n  Maintain the table.\n  Add a row with \
         `artifact_augment(id=\"x\", params={a: 1})`.\n",
    )
    .unwrap();

    let scan = prompt_cites_from(&[tmp.path().join("seeded.yaml")], tmp.path());
    assert!(scan.refused.is_empty(), "refused: {:?}", scan.refused);
    assert_eq!(scan.scanned, 1);

    let allowed: HashSet<&str> = ALIAS_ALLOWLIST.iter().copied().collect();
    let bad = stale_tool_call_findings(&scan.cites, &names, &allowed);

    assert_eq!(
        bad.len(),
        1,
        "a dead tool call inside a sidecar `prompt:` must produce exactly one finding: {bad:?}"
    );
    assert!(
        bad[0].contains("artifact_augment") && bad[0].contains("seeded.yaml#prompt:2"),
        "the finding must name the tool AND address it scalar-relative: {bad:?}"
    );

    // Opposite direction at the SAME site: the reader is not simply reporting everything it
    // reads. Without this, a `prompt_cites_from` that billed every identifier would pass above.
    std::fs::write(
        tmp.path().join("live.yaml"),
        "schema_version: 1\nprompt: |-\n  Add a row with `doc(action=\"append_entry\")`.\n",
    )
    .unwrap();
    let live = prompt_cites_from(&[tmp.path().join("live.yaml")], tmp.path());
    assert!(
        !live.cites.is_empty(),
        "the live-tool prompt must still be CITED — a scan that reads nothing also reports \
         nothing stale"
    );
    assert!(
        stale_tool_call_findings(&live.cites, &names, &allowed).is_empty(),
        "`doc` is live; billing it as stale would make the gate useless"
    );
}

/// A single-quoted flow scalar is read, not refused.
///
/// 6 of the 24 committed sidecars are written this way, and every one of them contains
/// `doc(action=…)` calls. The first draft of this scanner was a hand-rolled `^prompt:` block
/// reader that would have declined all 6 — silently, reporting green over 18 of 24. This pins
/// the property that rejection bought, so a future "simplification" back to a line-based reader
/// reds here instead of quietly narrowing the population.
///
/// Both YAML escapes of the flow form are in the fixture: `''` for a literal apostrophe, and
/// `\n` written as a real newline inside the quotes.
#[test]
fn a_flow_scalar_prompt_is_read_not_refused() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(
        tmp.path().join("flow.yaml"),
        "schema_version: 1\nprompt: 'Don''t hand-build it. Append with \
         `artifact_augment(id=\"x\")` instead.'\n",
    )
    .unwrap();

    let scan = prompt_cites_from(&[tmp.path().join("flow.yaml")], tmp.path());
    assert!(scan.refused.is_empty(), "refused: {:?}", scan.refused);
    assert_eq!(
        scan.scanned, 1,
        "a flow scalar must be SCANNED, not skipped"
    );

    let names = tool_names();
    let allowed: HashSet<&str> = ALIAS_ALLOWLIST.iter().copied().collect();
    let bad = stale_tool_call_findings(&scan.cites, &names, &allowed);
    assert_eq!(
        bad.len(),
        1,
        "the dead call inside a flow scalar must be found: {bad:?}"
    );

    // And the real corpus still contains the form this fixture models. If every sidecar is
    // rewritten to a literal block one day, this reads as a stale claim rather than a guard —
    // so it is asserted rather than asserted-in-a-comment.
    let root = repo_root();
    let flow_in_corpus = augmentation_sidecars().iter().any(|p| {
        std::fs::read_to_string(p)
            .map(|t| t.lines().any(|l| l.starts_with("prompt: '")))
            .unwrap_or(false)
    });
    assert!(
        flow_in_corpus,
        "no committed sidecar under {} still writes `prompt:` as a flow scalar — this test's \
         premise has expired; re-read it before deleting it",
        root.join("docs/augmentations").display()
    );
}

/// A sidecar the YAML reader cannot parse is REFUSED, not silently skipped.
///
/// The one branch of [`prompt_cites_from`] no real sidecar exercises — `doctor` reports
/// `sidecar_unparseable: 0` today — and therefore the one most likely to be decoration. It is
/// also the exact shape of the bug this whole surface answers: a scan whose population quietly
/// shrank while it went on reporting green. `scanned` must not count it, `refused` must name it,
/// and [`an_augmentation_prompt_names_only_live_tools`] asserts `refused` empty BEFORE it
/// asserts anything about findings, so an unreadable sidecar reds rather than narrowing the gate.
///
/// The fixture is malformed the way a real one would be — an unclosed flow scalar, which is what
/// a hand-edit of a quoted `prompt:` produces — not by writing bytes that are not YAML at all.
#[test]
fn an_unreadable_sidecar_is_refused_loudly_not_skipped_silently() {
    let tmp = tempfile::tempdir().unwrap();
    let bad = tmp.path().join("broken.yaml");
    std::fs::write(&bad, "schema_version: 1\nprompt: 'unterminated\n").unwrap();
    let good = tmp.path().join("fine.yaml");
    std::fs::write(
        &good,
        "schema_version: 1\nprompt: |-\n  Call `doc(action=\"get\")`.\n",
    )
    .unwrap();

    let scan = prompt_cites_from(&[bad, good], tmp.path());

    assert_eq!(
        scan.refused.len(),
        1,
        "the unparseable sidecar must be RECORDED as refused, not dropped: {:?}",
        scan.refused
    );
    assert!(
        scan.refused[0].starts_with("broken.yaml"),
        "the refusal must name the file that could not be read: {:?}",
        scan.refused
    );
    assert_eq!(
        scan.scanned, 1,
        "a refused sidecar must not be counted as scanned — `scanned` is the denominator the \
         non-vacuity floor is read against"
    );
    // Opposite direction: the readable sibling is still read. A reader that gave up on the
    // whole set after one bad file would satisfy every assertion above.
    assert!(
        !scan.cites.is_empty(),
        "one unreadable sidecar must not stop the walk; `fine.yaml` should still be cited"
    );
}

/// `<!-- doc-tool-refs:ignore … -->` is the escape, and it is the one this parser owes.
///
/// Paired with its opposite direction throughout: every suppression assertion here is monotone
/// under the scan going dead, so each is worthless without the un-suppressed contrast beside it.
#[test]
fn the_prompt_ignore_marker_is_the_documented_escape() {
    let names = tool_names();
    let allowed: HashSet<&str> = ALIAS_ALLOWLIST.iter().copied().collect();
    let tmp = tempfile::tempdir().unwrap();

    let write = |name: &str, body: &str| {
        let p = tmp.path().join(name);
        std::fs::write(&p, format!("schema_version: 1\nprompt: |-\n  {body}\n")).unwrap();
        p
    };
    let findings = |p: std::path::PathBuf| {
        let scan = prompt_cites_from(&[p], tmp.path());
        assert!(scan.refused.is_empty(), "refused: {:?}", scan.refused);
        (
            stale_tool_call_findings(&scan.cites, &names, &allowed).len(),
            scan.suppressed,
        )
    };

    // The contrast: the same sentence, with and without the marker.
    let (bare_bad, bare_sup) = findings(write(
        "unescaped.yaml",
        "Use `artifact_augment(id=\"x\")` here.",
    ));
    assert_eq!(
        (bare_bad, bare_sup),
        (1, 0),
        "without a marker the dead call is a finding — that contrast is the whole test"
    );

    let (scoped_bad, scoped_sup) = findings(write(
        "scoped.yaml",
        "Formerly `artifact_augment(id=\"x\")`. <!-- doc-tool-refs:ignore `artifact_augment` -->",
    ));
    assert_eq!(
        (scoped_bad, scoped_sup),
        (0, 1),
        "a scoped marker naming the tool suppresses it, and SAYS it suppressed one"
    );

    // Scoped means scoped: a marker naming one tool does not cover a different dead name on the
    // same line. Without this, `Only` could be implemented as `All` and every test above passes.
    let (other_bad, _) = findings(write(
        "scoped-other.yaml",
        "`artifact_augment(id=\"x\")` and `artifact_event(id=\"y\")`. \
         <!-- doc-tool-refs:ignore `artifact_augment` -->",
    ));
    assert_eq!(
        other_bad, 1,
        "a marker naming `artifact_augment` must NOT suppress `artifact_event` on the same line"
    );

    // A marker for the OTHER scanner must not suppress this one. Reusing that token would make
    // a stale-path suppression silently cover a dead-tool call.
    let (foreign_bad, _) = findings(write(
        "foreign.yaml",
        "`artifact_augment(id=\"x\")` <!-- audit-doc-refs:ignore `artifact_augment` -->",
    ));
    assert_eq!(
        foreign_bad, 1,
        "`audit-doc-refs:ignore` is a different instrument's marker and must not suppress here"
    );

    // Degrade-to-coarse, mirroring `parse_ignore_marker`: a scoped marker naming nothing is a
    // typo, not an instruction to suppress nothing.
    let (empty_bad, empty_sup) = findings(write(
        "empty-target.yaml",
        "`artifact_augment(id=\"x\")` <!-- doc-tool-refs:ignore -->",
    ));
    assert_eq!(
        (empty_bad, empty_sup),
        (0, 1),
        "a marker naming no target degrades to the coarse form rather than sitting inert"
    );
}

/// Non-vacuity for the YAML half.
///
/// [`an_augmentation_prompt_names_only_live_tools`] asserts `is_empty()` over a corpus that is
/// currently clean — the single most monotone-under-removal configuration there is. An empty
/// `docs/augmentations/`, a reader that refuses everything, or a `prompt:` field that stopped
/// parsing all produce exactly the silence it asserts. This pins the population from below.
///
/// The floors are deliberately far under today's readings (24 sidecars, 24 scanned, 146
/// citations, derived 2026-09-20 by running this test's own floor against an impossible value
/// and reading the number out of its panic) — they exist to catch a collapse, not to ratchet a
/// number that grows with the corpus.
#[test]
fn the_sidecar_prompt_scan_is_not_reading_an_empty_corpus() {
    let root = repo_root();
    let sidecars = augmentation_sidecars();
    assert!(
        sidecars.len() >= 15,
        "only {} sidecar(s) under docs/augmentations — the gate would pass vacuously",
        sidecars.len()
    );

    let scan = prompt_cites_from(&sidecars, &root);
    assert!(
        scan.refused.is_empty(),
        "{} sidecar(s) refused: {:?}",
        scan.refused.len(),
        scan.refused
    );
    assert_eq!(
        scan.scanned,
        sidecars.len(),
        "every sidecar found on disk must be scanned; {} of {} were",
        scan.scanned,
        sidecars.len()
    );
    assert!(
        scan.cites.len() > 50,
        "only {} citations across {} sidecar prompts — the extractor or the reader is broken",
        scan.cites.len(),
        scan.scanned
    );

    // A citation that must resolve: `doc(action=…)` is what these prompts overwhelmingly call,
    // and `action` is its required discriminator. If this stops resolving, the scan is running
    // and reading the wrong thing.
    assert!(
        scan.cites
            .iter()
            .any(|c| c.tool == "doc" && c.param == "action"),
        "no `doc(action=` citation resolved from any sidecar prompt"
    );

    // And the markers are not quietly eating the corpus. Zero is the expected reading today;
    // a number that grows is a suppression widening, which is the failure this counter exists
    // to make visible rather than the thing it forbids.
    assert_eq!(
        scan.suppressed, 0,
        "{} call site(s) suppressed by an ignore marker — expected 0 today. If a marker was \
         added deliberately, raise this with the reason; if not, a marker has widened.",
        scan.suppressed
    );
}

/// docs/trackers/codescout-usage-frictions.md U-58: TAXONOMY writes every ledger recipe as
/// `doc(action=…)`, the field notation. `doc` is not an MCP tool, so a reader who meets the
/// first form without the mapping looks for a tool that is not there. The mapping must come BEFORE the first form: the
/// reader acts on the first recipe it reaches.
///
/// Fails when the sentence is removed, and when it moves below the first `doc(action=`.
#[test]
fn taxonomy_says_how_to_send_a_doc_call_before_its_first_doc_call() {
    let text = std::fs::read_to_string(repo_root().join("docs/TAXONOMY.md"))
        .expect("docs/TAXONOMY.md is the surface under test");
    let first_form = text
        .find("doc(action=")
        .expect("control: TAXONOMY holds `doc(action=` forms, or this test reads the wrong file");
    let door = text.find("codescout call doc");
    assert!(
        door.is_some_and(|at| at < first_form),
        "docs/TAXONOMY.md must say, before its first `doc(action=` form (byte {first_form}), \
         that those forms are sent as `codescout call doc '<json>'`, `doc` not being an MCP \
         tool. `codescout call doc` first appears at {door:?}."
    );
}
