//! Prompt construction helpers used by onboarding, workspace, and
//! prompt-refresh flows. Pure string-building — no tool side effects.

use std::path::Path;

/// Returns curated anti-patterns and correct patterns for a language.
/// Content sourced from docs/research/claude-language-patterns.md.
pub(crate) fn language_patterns(lang: &str) -> Option<&'static str> {
    match lang {
        "rust" => Some(
            "### Rust\n\
             \n\
             **Anti-patterns (Don't → Do):**\n\
             1. Gratuitous `.clone()` to silence borrow checker → borrow: `&str` over `&String`, `&[T]` over `&Vec<T>`\n\
             2. `.unwrap()` everywhere → `?` with `.context()` from anyhow, `.expect(\"invariant: ...\")` only for proven invariants\n\
             3. `Rc<RefCell<T>>` / interior mutability overuse → restructure data flow and ownership\n\
             4. `String` params where `&str` suffices → `fn greet(name: &str)`, use `Cow<'_, str>` when ownership is conditional\n\
             5. Catch-all `_ => {}` in match → handle all variants explicitly, let compiler check exhaustiveness\n\
             \n\
             **Correct patterns:**\n\
             1. `thiserror` for library errors, `anyhow` for application errors — propagate with `?`\n\
             2. Iterator chains over explicit loops — `.iter().map(f).collect()`, avoid unnecessary `.collect()`\n\
             3. `Vec::with_capacity()` when size is known\n\
             4. Derive common traits: `#[derive(Debug, Clone, PartialEq)]`, `#[derive(Default)]` when sensible\n\
             5. `if let`/`while let` for single-pattern matching instead of full match",
        ),
        "python" => Some(
            "### Python\n\
             \n\
             **Anti-patterns (Don't → Do):**\n\
             1. Mutable default arguments `def f(items=[])` → use `None` with `if items is None: items = []`\n\
             2. `typing.List`, `typing.Dict`, `typing.Optional` → built-in generics: `list[str]`, `str | None`\n\
             3. Bare/broad exception handling `except Exception: pass` → catch specific exceptions, log with context\n\
             4. `os.path.join()` → `pathlib.Path`: `Path(base) / \"data\" / \"file.csv\"`\n\
             5. `Any` type overuse → complete type annotations on all function signatures\n\
             \n\
             **Correct patterns:**\n\
             1. Modern type hints (3.10+): `list[int]`, `dict[str, Any]`, `str | None`\n\
             2. `uv` for packages, `ruff` for linting/formatting, `pyright` for types, `pytest` for testing\n\
             3. `pyproject.toml` over `setup.py`/`requirements.txt`\n\
             4. `dataclasses` for internal data, Pydantic for validation, TypedDict for dict shapes\n\
             5. `is` comparison for singletons: `if x is None:` not `if x == None:`",
        ),
        "typescript" => Some(
            "### TypeScript\n\
             \n\
             **Anti-patterns (Don't → Do):**\n\
             1. `any` type overuse → `unknown` when type is uncertain, Zod schemas for external data\n\
             2. Type assertion `as` abuse / `as unknown as T` → type guards, proper narrowing\n\
             3. Missing discriminated unions → model domain states with `'kind'`/`'type'` discriminant, `satisfies never` for exhaustiveness\n\
             4. Non-null assertion `!` abuse → handle null/undefined with narrowing, optional chaining, type guards\n\
             5. Enums → `as const` objects or string literal union types\n\
             \n\
             **Correct patterns:**\n\
             1. Strict tsconfig: `strict: true`, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`\n\
             2. Explicit return types on exported functions\n\
             3. Zod schema validation for external data — derive types with `z.infer<typeof Schema>`\n\
             4. Discriminated unions with exhaustiveness: `default: throw new Error(\\`Unhandled: ${x satisfies never}\\`)`\n\
             5. `interface` for object shapes, `type` for unions/intersections/mapped types",
        ),
        "javascript" | "jsx" => Some(
            "### JavaScript\n\
             \n\
             **Anti-patterns (Don't → Do):**\n\
             1. Missing Promise error handling → every `.then()` needs `.catch()`, every `async/await` needs try/catch\n\
             2. Stale closures in React hooks → ensure exhaustive dependency arrays in useEffect/useCallback/useMemo\n\
             3. Event listener / timer memory leaks → cleanup with `removeEventListener`, `clearInterval`, `AbortController`\n\
             4. `var` declarations → `const` by default, `let` only for reassignment\n\
             5. Loose equality `==` → always `===` and `!==`\n\
             \n\
             **Correct patterns:**\n\
             1. Proper useEffect async: define async inside effect, call it, return cleanup with AbortController\n\
             2. `const` by default, destructuring at function boundaries\n\
             3. Named exports over default exports — aids tree-shaking and refactoring\n\
             4. Template literals over string concatenation\n\
             5. `jsconfig.json` with `checkJs: true` for type safety in JS projects",
        ),
        "go" => Some(
            "### Go\n\
             \n\
             **Anti-patterns (Don't → Do):**\n\
             1. `ioutil` package → `io.ReadAll`, `os.ReadFile`, `os.MkdirTemp` (deprecated since Go 1.16)\n\
             2. Pre-modern patterns → `slices.Contains()`, `min`/`max` builtins (1.21), `for range n` (1.22)\n\
             3. Java-style large interfaces at producer → accept interfaces at consumer, return structs, keep interfaces small (1-3 methods)\n\
             4. Error wrapping with `%v` → `fmt.Errorf(\"context: %w\", err)`, use `errors.Is`/`errors.As`\n\
             5. `context.Background()` deep in call chains → ctx as first param, pass through entire chain, never store in structs\n\
             \n\
             **Correct patterns:**\n\
             1. Table-driven tests with `t.Parallel()` and `t.Run()` subtests\n\
             2. `errgroup` for structured concurrency: `g, ctx := errgroup.WithContext(ctx)`\n\
             3. Functional options pattern: `WithPort(8080)`, `WithTimeout(30*time.Second)`\n\
             4. `slog` for structured logging (Go 1.21+), not `log.Println`\n\
             5. No name stuttering: `package kv; type Store` not `type KVStore`",
        ),
        "java" => Some(
            "### Java\n\
             \n\
             **Anti-patterns (Don't → Do):**\n\
             1. `@Autowired` field injection → constructor injection with `final` fields (Spring 4.3+ auto-infers)\n\
             2. `Optional.get()` without check → `orElseThrow(() -> new NotFoundException(id))`, Optional for return types only\n\
             3. `throws Exception` / bare catches → declare and catch specific exceptions, log with context\n\
             4. `Date`/`Calendar`/`SimpleDateFormat` → `java.time`: `LocalDate`, `ZonedDateTime`, `DateTimeFormatter`\n\
             5. Raw types `List items` → `List<String> items = new ArrayList<>()`\n\
             \n\
             **Correct patterns:**\n\
             1. Records for data carriers (Java 16+): `public record UserDto(String name, String email) {}`\n\
             2. Sealed classes + pattern matching (Java 17+/21+) with switch expressions\n\
             3. Text blocks `\"\"\"` for multi-line strings (Java 15+)\n\
             4. Pattern matching instanceof (Java 16+): `if (obj instanceof String s) { s.length(); }`\n\
             5. Immutable collections: `List.of()`, `Map.of()`, `Set.of()`",
        ),
        "kotlin" => Some(
            "### Kotlin\n\
             \n\
             **Anti-patterns (Don't → Do):**\n\
             1. `!!` (not-null assertion) overuse → `?.let`, `?:`, `?.` chaining, or redesign to eliminate nullability\n\
             2. `GlobalScope.launch`/`async` → lifecycle-bound scopes: `viewModelScope`, `lifecycleScope`, injected `CoroutineScope`\n\
             3. `runBlocking` in production code → only for `main()` and tests, use suspend functions\n\
             4. Mutable `var` in data classes → `val` + `List` (not `MutableList`), immutability by default\n\
             5. `enum` when sealed class is needed → `sealed class`/`sealed interface` for state with per-variant data\n\
             \n\
             **Correct patterns:**\n\
             1. `val` over `var`, `List` over `MutableList` — expose read-only interfaces\n\
             2. Structured concurrency: `coroutineScope { launch { a() }; launch { b() } }`\n\
             3. Sealed class/interface for all state and result types\n\
             4. `Sequence` for large collections with chained operations\n\
             5. `require`/`check`/`error` for preconditions: `require(age >= 0) { \"Age must be non-negative\" }`",
        ),
        _ => None,
    }
}

/// Assembles a language-patterns memory from detected project languages.
/// Returns None if no detected languages have pattern data.
pub(crate) fn build_language_patterns_memory(languages: &[String]) -> Option<String> {
    let sections: Vec<&str> = languages
        .iter()
        .filter_map(|lang| language_patterns(lang))
        .collect();

    if sections.is_empty() {
        return None;
    }

    let mut content = String::from(
        "# Language Patterns\n\n\
         Per-language anti-patterns and correct patterns for this project's languages.\n\
         Each section lists the top 5 mistakes LLMs make and the top 5 idiomatic patterns.\n\n",
    );

    for (i, section) in sections.iter().enumerate() {
        if i > 0 {
            content.push_str("\n---\n\n");
        }
        content.push_str(section);
        content.push('\n');
    }

    Some(content)
}

pub(crate) fn build_system_prompt_draft(
    languages: &[String],
    entry_points: &[String],
    project_root: Option<&Path>,
    projects: Option<&[crate::workspace::DiscoveredProject]>,
    libraries: &[crate::library::registry::LibraryEntry],
) -> String {
    let mut draft = String::new();
    draft.push_str("# Project — Code Explorer Guidance\n\n");

    let projects_slice = projects.unwrap_or(&[]);

    // Entry points section
    draft.push_str("## Entry Points\n");
    if entry_points.is_empty() {
        draft.push_str("- Explore with `tree(\".\")` then `symbols` on key files\n");
    } else {
        for ep in entry_points {
            draft.push_str(&format!("- `{}` — start here\n", ep));
        }
    }
    draft.push('\n');

    // Key abstractions — placeholder for the LLM to fill
    draft.push_str("## Key Abstractions\n");
    draft.push_str("- [3-5 entries max. Each = one line: `TypeName` (`path/`) — one-line purpose only. No narrative.]\n\n");

    // Search tips
    draft.push_str("## Search Tips\n");
    if !languages.is_empty() {
        draft.push_str(&format!("- This is a {} project\n", languages.join("/")));
    }
    draft.push_str("- Use specific terms over generic ones (e.g., avoid 'data', 'utils')\n");
    if projects_slice.len() > 1 {
        draft.push_str(
            "- **Workspace mode:** always scope `search_by_description` with `project_id=\"<id>\"` — \
             broad terms match all projects and return mixed results\n",
        );
        for p in projects_slice {
            let example_term = if p.languages.iter().any(|l| l == "rust") {
                "key type or trait name"
            } else if p
                .languages
                .iter()
                .any(|l| l == "typescript" || l == "javascript")
            {
                "handler or component name"
            } else if p.languages.iter().any(|l| l == "python") {
                "class or function name"
            } else {
                "concept specific to this project"
            };
            draft.push_str(&format!(
                "  - `{}`: `search_by_description(\"<{}>\", project_id=\"{}\")` \
                 — [fill in good query examples during onboarding]\n",
                p.id, example_term, p.id
            ));
        }
    }
    draft.push('\n');

    // Language patterns reference — only if at least one language has patterns
    let has_patterns = languages.iter().any(|l| language_patterns(l).is_some());
    if has_patterns {
        let pattern_langs: Vec<&str> = languages
            .iter()
            .filter(|l| language_patterns(l).is_some())
            .map(|s| s.as_str())
            .collect();
        draft.push_str("## Language Patterns\n");
        draft.push_str(&format!(
            "This project uses {}. Read `memory(action=\"read\", topic=\"language-patterns\")` before writing, editing, or reviewing code.\n\n",
            pattern_langs.join(", ")
        ));
    }

    // Navigation strategy — per-project subsections for multi-project workspaces
    if projects_slice.len() > 1 {
        draft.push_str("## Navigation Strategy\n\n");
        draft.push_str("1. The memory `repo-architecture` — orient yourself to the workspace; the project map says where the memories are\n");
        draft.push_str(
            "2. `search_by_description(\"your concept\")` — find relevant code across projects\n",
        );
        draft.push_str(
            "3. `memory(action=\"read\", query=\"...\")` — search memories by meaning\n\n",
        );
        draft.push_str("**Per-project navigation:**\n\n");
        for p in projects_slice {
            let langs = if p.languages.is_empty() {
                String::new()
            } else {
                format!(" ({})", p.languages.join(", "))
            };
            draft.push_str(&format!("### {}{}\n", p.id, langs));
            draft.push_str(&format!(
                "1. `symbols(\"{}\")` — [fill in entry point during onboarding]\n",
                crate::util::fs::to_forward_slash(&p.relative_root)
            ));
            draft.push_str(&format!(
                "2. `search_by_description(\"your concept\", project_id=\"{}\")` — search within this project\n",
                p.id
            ));
            draft.push_str(&format!(
                "3. `memory(project_id=\"{}\", action=\"read\", topic=\"architecture\")` — project-specific knowledge\n",
                p.id
            ));
            draft.push_str(
                "3b. `symbol_at(path, line)` — hover + type sig when you have an exact location\n",
            );
            draft.push_str("3c. `references(symbol, path)` — all call sites before any edit\n\n");
        }

        draft.push_str("**Cross-project navigation:**\n");
        draft.push_str("- **Quick lookups** (1–3 calls): pass `project_id=\"<id>\"` to scope the call — no state change.\n");
        draft.push_str("- **Sustained exploration** (reading memories, semantic search, many tool calls): \
                         use `workspace(action=\"activate\", path=\"<id>\")` (main agent only: a subagent cannot activate a member by id and passes `project_id=`), but **always `workspace(action=\"activate\")` back to your original \
                         project when done.** Forgetting to return leaves all subsequent tool calls operating \
                         against the wrong project.\n");
        draft.push_str("- **Subagents:** where the server knows the caller (Claude Code with the \
                         companion plugin, OpenCode), a subagent's activate moves only that subagent. \
                         Unless the activate response says `moved: this subagent`, activate the original \
                         project again before completing the task. In Codex pass `workspace=<absolute root>` on each call.\n\n");
        draft.push_str(
            "**Markdown files** (memories, plans, docs): \
             `read_file(\"path\")` returns the heading map; `read_file(\"path\", heading=\"## Section\")` returns one section.\n\n",
        );
    } else {
        draft.push_str("## Navigation Strategy\n");
        draft.push_str("1. `memory(action=\"read\", topic=\"architecture\")` — orient yourself\n");
        if !entry_points.is_empty() {
            draft.push_str(&format!(
                "2. `symbols(\"{}\")` — see main structure\n",
                entry_points[0]
            ));
        } else {
            draft.push_str("2. `symbols(\"src/\")` — see main structure\n");
        }
        draft.push_str("3. `search_by_description(\"your concept\")` — find relevant code\n");
        draft.push_str("4. `symbols(name=\"Name\", include_body=true)` — read implementation\n");
        draft.push_str("   - regex-like patterns belong in `grep`, not `symbols`\n");
        draft.push_str("4b. `symbol_at(path, line)` — hover + type sig when you have an exact location from prior tool output; skip re-searching\n");
        draft.push_str("4c. `references(symbol, path)` — all call sites before any edit\n");
        draft.push_str(
            "5. `memory(action=\"read\", query=\"...\")` — search memories by meaning\n\n",
        );
        draft.push_str(
            "6. `read_file(\"path/to/file.md\")` returns the heading map; `heading=\"## Section\"` returns one section.\n\n",
        );
    }

    // Retrieval stack — search_by_description routes through Qdrant
    draft.push_str("## Retrieval Stack\n");
    draft.push_str(
        "`search_by_description` queries the index built by `codescout index`. \
         If a call returns `retrieval stack offline`, follow the hint in the error: it names the fix for the active backend.\n\n",
    );

    // MCP resource pointers — always included so agents know where to get extended docs
    draft.push_str("## MCP Resources\n");
    draft.push_str(
        "Extended docs and project context are available via MCP resources (`resources/read <uri>`):\n",
    );
    draft.push_str("- `doc://codescout-tool-guide` — long-form usage notes for every tool (examples, tradeoffs)\n");
    draft.push_str(
        "- `memory://<name>` — project memory files (architecture, conventions, gotchas)\n",
    );
    draft.push_str("- `project://summary` — active project + index + LSP snapshot\n\n");

    // Project rules — empty section for the LLM to fill from exploration
    draft.push_str("## Project Rules\n");
    draft.push_str("- [Fill from exploration: linting, formatting, commit conventions]\n");

    // Workspace projects table — only for multi-project repos
    if projects_slice.len() > 1 {
        draft.push_str("\n## Workspace Projects\n\n");
        draft.push_str("| Project | Root | Languages | Build |\n");
        draft.push_str("|---------|------|-----------|-------|\n");
        for p in projects_slice {
            draft.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                p.id,
                crate::util::fs::to_forward_slash(&p.relative_root),
                p.languages.join(", "),
                p.manifest.as_deref().unwrap_or("-"),
            ));
        }
        draft.push('\n');

        // Load depends_on from workspace.toml if available
        if let Some(root) = project_root {
            if let Some(ws) = crate::config::workspace::load_workspace_config(root) {
                let deps: Vec<_> = ws
                    .projects
                    .iter()
                    .filter(|p| !p.depends_on.is_empty())
                    .collect();
                if !deps.is_empty() {
                    draft.push_str("**Cross-project dependencies:**\n");
                    for p in deps {
                        draft.push_str(&format!(
                            "- {} depends on {}\n",
                            p.id,
                            p.depends_on.join(", "),
                        ));
                    }
                    draft.push('\n');
                }
            }
        }

        draft.push_str(
            "Use `project_id=\"name\"` parameter to scope search/navigation to a specific project.\n\n",
        );

        draft.push_str(
            "**Per-project details:** Use `memory(action=\"read\", project_id=\"<id>\", topic=\"architecture\")` \
             or `topic=\"conventions\"` for project-specific knowledge.\n\n",
        );
    }

    // Registered libraries — only included when at least one is registered
    if !libraries.is_empty() {
        draft.push_str("\n## Registered Libraries\n\n");
        for lib in libraries {
            let status = if lib.indexed {
                if lib.version.is_some()
                    && lib.version_indexed.is_some()
                    && lib.version != lib.version_indexed
                {
                    "indexed [stale]"
                } else {
                    "indexed"
                }
            } else {
                "not indexed"
            };
            draft.push_str(&format!(
                "- **{}** ({}) — {}\n",
                lib.name, lib.language, status
            ));
        }
        draft.push_str(
            "\nUse `scope=\"lib:<name>\"` with `symbols`, `references` \
             and `search_by_description` to navigate library code. \
             With `auto_index = true` under `[libraries]` in .codescout/project.toml, a `search_by_description` over a library starts its index in the background.\n",
        );
    }

    // Preferences auto-inject moved out of this sync builder — see
    // `append_preferences_section()` and its caller in onboarding.rs.
    let _ = project_root;

    draft
}
/// Append a `## User Preferences` section to a system-prompt draft using the
/// top-10 most-recently-updated memories in the `preferences` bucket.
///
/// Lives outside `build_system_prompt_draft` because the storage layer is
/// async (Qdrant) and the draft builder must stay sync to keep its 16+ test
/// call sites simple. Best-effort: any failure (store unavailable, empty,
/// network error) leaves `draft` untouched.
///
/// `workspace_override` is the calling tool's `workspace=` pin: the project id and the store
/// both follow it. Both used to be the session default's — and the store a cell built once
/// for whichever project first filled it, so after an `activate` the preferences were read from
/// the PREVIOUS project's directory.
pub(crate) async fn append_preferences_section(
    agent: &crate::agent::Agent,
    workspace_override: Option<&Path>,
    draft: &mut String,
) {
    let Ok(keys) = agent.checkout_keys(workspace_override, None).await else {
        return;
    };
    let Ok(memory) = agent.checkout_memory(keys, workspace_override).await else {
        return;
    };
    append_preferences_from_store(&memory, draft).await;
}

/// The store-reading half of [`append_preferences_section`], split out so a test can hand it a
/// checkout's memory without an `Agent`.
async fn append_preferences_from_store(
    memory: &crate::memory::checkout::CheckoutMemory,
    draft: &mut String,
) {
    let filter = crate::memory::semantic_store::MemoryFilter {
        bucket: Some("preferences".into()),
        order_by: crate::memory::semantic_store::MemoryOrder::UpdatedAtDesc,
        limit: Some(10),
        ..Default::default()
    };
    let hits = match memory.list(filter).await {
        Ok(h) => h,
        Err(_) => return,
    };
    if hits.is_empty() {
        return;
    }
    draft.push_str("\n## User Preferences\n\n");
    for hit in &hits {
        let m = &hit.memory;
        let summary = if m.content.len() > 200 {
            let end = crate::tools::floor_char_boundary(&m.content, 200);
            format!("{}...", &m.content[..end])
        } else {
            m.content.clone()
        };
        draft.push_str(&format!("- **{}:** {}\n", m.title, summary));
    }
}

/// Wrap `body` in a fenced `markdown` code block whose backtick fence is strictly longer than
/// any consecutive backtick run in `body`. Keeps headings inside an embedded document invisible
/// to `markdown::headings::parse_all_headings` so `read_file(..., heading="...")` returns the
/// entire embedded document intact.
pub(crate) fn fence_markdown_block(body: &str) -> String {
    let mut max_run = 0usize;
    let mut current = 0usize;
    for b in body.bytes() {
        if b == b'`' {
            current += 1;
            if current > max_run {
                max_run = current;
            }
        } else {
            current = 0;
        }
    }
    let fence = "`".repeat(max_run.max(2) + 1);
    let trimmed = body.trim_end_matches('\n');
    format!("{fence}markdown\n{trimmed}\n{fence}\n")
}

/// Build a self-contained onboarding prompt for one project in a workspace.
///
/// Each per-project subagent gets this prompt. It includes:
/// - Iron Law, exploration steps, and red flags
/// - Project-specific context (id, root, languages, nested members and/or siblings)
/// - Per-project protected memory topics and existing content (merge, do not overwrite)
/// - Per-project memory writing instructions (scoped with `project_id=`)
/// - Return contract
pub(crate) fn build_per_project_prompt(
    project: &crate::workspace::DiscoveredProject,
    other_projects: &[crate::workspace::DiscoveredProject],
    protected_memories: Option<&serde_json::Value>,
) -> String {
    let mut prompt = String::new();

    let project_root = crate::util::fs::to_forward_slash(&project.relative_root);
    let is_root = project_root.is_empty() || project_root == ".";
    let nested_prefix = if is_root {
        String::new()
    } else {
        format!("{}/", project_root.trim_end_matches('/'))
    };

    let mut nested: Vec<(&crate::workspace::DiscoveredProject, String)> = Vec::new();
    let mut siblings: Vec<(&crate::workspace::DiscoveredProject, String)> = Vec::new();
    for other in other_projects {
        if other.id == project.id {
            continue;
        }
        let other_root = crate::util::fs::to_forward_slash(&other.relative_root);
        let is_nested = if is_root {
            !other_root.is_empty() && other_root != "."
        } else {
            other_root.starts_with(&nested_prefix)
        };
        if is_nested {
            nested.push((other, other_root));
        } else {
            siblings.push((other, other_root));
        }
    }

    // Iron Law
    prompt.push_str("## THE IRON LAW\n\n");
    prompt.push_str(
        "```\nNO MEMORIES WRITTEN WITHOUT COMPLETING ALL EXPLORATION STEPS FIRST\n```\n\n",
    );
    prompt.push_str("You may only call `memory(action: \"write\", ...)` after you have:\n");
    prompt.push_str("1. Completed ALL exploration steps below\n");
    prompt.push_str("2. Verified EVERY item in the Phase 2 Gate Checklist\n\n");
    prompt.push_str("---\n\n");

    // Project context
    prompt.push_str("## Your Project\n\n");
    prompt.push_str(&format!("- **ID:** {}\n", project.id));
    prompt.push_str(&format!("- **Root:** {project_root}\n"));
    prompt.push_str(&format!(
        "- **Languages:** {}\n",
        project.languages.join(", ")
    ));
    if let Some(ref manifest) = project.manifest {
        prompt.push_str(&format!("- **Manifest:** {}\n", manifest));
    }

    if !nested.is_empty() {
        prompt.push_str(
            "\n**Nested member projects** (handled separately — Do NOT deep-dive or explore these directories):\n",
        );
        for (other, other_root) in &nested {
            let dir = other_root.trim_end_matches('/');
            prompt.push_str(&format!(
                "- `{dir}/` — {} ({})\n",
                other.id,
                other.languages.join(", ")
            ));
        }
    }

    if !siblings.is_empty() {
        prompt.push_str("\n**Sibling projects** (for context — Do NOT deep-dive these):\n");
        for (other, other_root) in &siblings {
            if other_root.is_empty() || other_root == "." {
                prompt.push_str(&format!(
                    "- {} (workspace root `.`, {})\n",
                    other.id,
                    other.languages.join(", ")
                ));
            } else {
                let dir = other_root.trim_end_matches('/');
                prompt.push_str(&format!(
                    "- {} (`{dir}/`, {})\n",
                    other.id,
                    other.languages.join(", ")
                ));
            }
        }
    }
    prompt.push_str("\n---\n\n");

    // Phase 2: Explore (scoped to this project)
    prompt.push_str("## Phase 2: Explore the Code\n\n");
    let excluded_dirs: Vec<String> = nested
        .iter()
        .map(|(_, r)| format!("`{}/`", r.trim_end_matches('/')))
        .collect();
    if !excluded_dirs.is_empty() {
        let excluded_list = excluded_dirs.join(", ");
        prompt.push_str(&format!(
            "This project lives at `{project_root}` and contains nested member projects. \
             Explore ONLY files belonging to this project (including its own source directories, \
             build config, scripts, and docs), while explicitly skipping the nested member \
             project directories: {excluded_list}.\n\n"
        ));
        prompt.push_str(&format!(
            "### Step 1: Map the Codebase Structure\n\n\
             - `tree({root})` — top-level structure\n\
             - `tree` on each subdirectory belonging to this project (skipping nested member directories: {excluded_list})\n\
             - `read_file` on the build config\n\
             - `read_file(\"README.md\")` if present\n\n",
            root = crate::util::text::json_quote(&project_root),
        ));
        prompt.push_str(&format!(
            "### Step 2: Full Symbol Survey\n\n\
             - Run `symbols` on this project's main source directory\n\
             - Run `symbols` on EACH source subdirectory belonging to this project individually (skipping nested member directories: {excluded_list})\n\
             - Survey at least 5 distinct source files\n\n"
        ));
    } else {
        prompt.push_str(&format!(
            "Explore ONLY your project root (`{project_root}`). Do NOT explore sibling projects.\n\n"
        ));
        prompt.push_str(&format!(
            "### Step 1: Map the Codebase Structure\n\n\
             - `tree({root})` — top-level structure\n\
             - `tree` on each subdirectory\n\
             - `read_file` on the build config\n\
             - `read_file(\"README.md\")` if present\n\n",
            root = crate::util::text::json_quote(&project_root),
        ));
        prompt.push_str(
            "### Step 2: Full Symbol Survey\n\n\
             - Run `symbols` on the main source directory\n\
             - Run `symbols` on EACH subdirectory individually\n\
             - Survey at least 5 distinct source files\n\n",
        );
    }
    prompt.push_str(
        "### Step 3: Read Core Implementations\n\n\
         - Identify 5+ central types/functions from Step 2\n\
         - `symbols(name=..., include_body=true)` for each\n\
         - Read the FULL body, not just signatures\n\n",
    );
    prompt.push_str(
        "### Step 4: Read Architecture Documentation\n\n\
         - `read_file` on any docs found in the project\n\
         - Read completely — do not skim\n\n",
    );
    prompt.push_str(
        "### Step 5: Trace Two Data Flows\n\n\
         - Trace the most representative operation end-to-end\n\
         - Trace a second distinct path (error, write vs read, etc.)\n\n",
    );
    prompt.push_str(
        "### Step 6: Concept-Level Search (5+ queries)\n\n\
         - Error handling, data flow, testing, config, domain concept\n\
         - Use `search_by_description` or `grep` as fallback\n\n",
    );
    prompt.push_str(
        "### Step 7: Examine Tests\n\n\
         - `symbols` on test directory\n\
         - Read 2-3 test files for patterns\n\n",
    );

    // Phase 2 Gate Checklist
    prompt.push_str(
        "### Phase 2 Gate Checklist\n\n\
         Before writing ANY memory, verify ALL true:\n\
         - [ ] Listed structure AND ran tree on major subdirectories\n\
         - [ ] Symbol survey on 5+ source files\n\
         - [ ] Read full body of 5+ core implementations\n\
         - [ ] Read all architecture docs\n\
         - [ ] Traced two data flows\n\
         - [ ] Ran 5+ concept queries\n\
         - [ ] Read 2-3 test files\n\n\
         ---\n\n",
    );

    // Red Flags
    prompt.push_str(
        "## Red Flags — STOP and Return to Phase 2\n\n\
         If you notice any of these, STOP and go back:\n\
         - \"I have a good enough picture\" — No, read the code.\n\
         - \"The README covers this\" — READMEs lie. Verify in code.\n\
         - \"This is similar to...\" — Explore anyway. Differences matter.\n\n\
         ---\n\n",
    );

    // Phase 3: Write per-project memories
    prompt.push_str("## Phase 3: Write the Memories\n\n");
    if let Some(serde_json::Value::Object(protected)) = protected_memories {
        if !protected.is_empty() {
            prompt.push_str("### Protected Memories — Preserve and Merge, Do NOT Overwrite\n\n");
            prompt.push_str(
                "These topics are configured as protected for this project. Before writing any \
                 protected topic that already exists, preserve existing user-authored notes and \
                 merge new findings into it rather than blindly overwriting it:\n\n",
            );
            let mut topics: Vec<&String> = protected.keys().collect();
            topics.sort();
            for topic in topics {
                let state = &protected[topic];
                if state["unreadable"].as_bool().unwrap_or(false) {
                    let err = state["error"].as_str().unwrap_or("unreadable");
                    prompt.push_str(&format!(
                        "- `{topic}`: **unreadable** ({err}) — do NOT overwrite it.\n"
                    ));
                } else if state["exists"].as_bool().unwrap_or(false) {
                    prompt.push_str(&format!(
                        "- `{topic}`: **exists** — preserve existing content and merge new findings:\n\n"
                    ));
                    if let Some(content) = state["content"].as_str() {
                        prompt.push_str(&fence_markdown_block(content));
                        prompt.push('\n');
                    }
                } else {
                    prompt.push_str(&format!(
                        "- `{topic}`: protected (not yet written — safe to create fresh if listed below; future runs will merge rather than overwrite).\n"
                    ));
                }
            }
            prompt.push('\n');
        }
    }
    prompt.push_str(&format!(
        "Write these memories using `memory(action=\"write\", project_id=\"{id}\", topic=\"...\", content=\"...\")`.\n\n",
        id = project.id
    ));
    prompt.push_str(&format!(
        "### 1. `project-overview`\n\
         Purpose, tech stack, key dependencies, runtime requirements, per-project build/test/run commands, \
         and project-specific domain terms. 15-30 lines.\n\n\
         ### 2. `architecture`\n\
         Module structure, key abstractions, data flow, design patterns, and project-specific terminology \
         where it names core concepts. 20-40 lines.\n\
         Include 3-5 good `search_by_description(query, project_id=\"{id}\")` examples.\n\n\
         ### 3. `conventions`\n\
         Language/framework patterns, naming, testing approach, and project-specific gotchas. 15-30 lines.\n\n",
        id = project.id
    ));

    // Return contract
    prompt.push_str("---\n\n");
    prompt.push_str(
        "## Return Contract\n\n\
         Return a summary with:\n\
         - What this project does (your own words)\n\
         - 3-5 most important types/modules\n\
         - How a typical operation flows\n\
         - Memories written (list topics)\n\
         - Any issues encountered\n",
    );

    prompt
}

/// Build the workspace synthesis prompt that runs after all per-project explorations complete.
///
/// The main agent reads this to:
/// 1. Read back all per-project memories (3 per project)
/// 2. Write 5 workspace-level memories
/// 3. Generate `.codescout/system-prompt.md` from the draft appended to this file
/// 4. Offer to refresh CLAUDE.md with memory references
pub(crate) fn build_synthesis_prompt(projects: &[(String, Vec<String>)]) -> String {
    let mut prompt = String::new();

    // Step 1: Read back per-project memories
    prompt.push_str("## Read Per-Project Memories\n\n");
    prompt.push_str("Read these memories to understand what each subagent discovered:\n\n");
    for (id, _langs) in projects {
        prompt.push_str(&format!(
            "- `memory(action=\"read\", project_id=\"{id}\", topic=\"project-overview\")`\n\
             - `memory(action=\"read\", project_id=\"{id}\", topic=\"architecture\")`\n\
             - `memory(action=\"read\", project_id=\"{id}\", topic=\"conventions\")`\n"
        ));
    }
    prompt.push_str("\n---\n\n");

    // Step 2: Write workspace-level memories
    prompt.push_str("## Write Workspace Memories\n\n");
    prompt.push_str(
        "These 5 memories are about the whole workspace. File them in the memories box, with `run_command`:\n\n\
         - `codescout box new memory memories/core --title \"Core repository memories\"` once; skip it when the box exists\n\
         - `codescout box memories/core add --title <name> --text body -` for each, the memory on stdin\n\
         - then any commit line a call prints (an entry commits itself once its box is committed)\n\n\
         Without the user's yes, or when the first call is refused because no box can be made here, write each with \
         `memory(action=\"write\", topic=<name>, content=<text>)` instead. One that already exists holds \
         someone's content: merge into it where it is.\n\n",
    );
    prompt.push_str(
        "### 1. `repo-architecture`\n\
         Workspace-level architecture:\n\
         - Project map: each project's purpose (1 sentence each)\n\
         - Cross-project dependencies (which imports from which)\n\
         - Shared infrastructure (CI, deployment, tooling)\n\
         15-30 lines.\n\n\
         ### 2. `repo-conventions`\n\
         Shared patterns across projects: commit style, PR process, CI rules.\n\
         Per-project: reference `memory(action=\"read\", project_id=\"<id>\", topic=\"conventions\")`.\n\
         15-30 lines.\n\n\
         ### 3. `development-commands`\n\
         Workspace-level build/test/lint commands. Per-project build/test/run commands live in each project's `project-overview` memory.\n\
         10-20 lines.\n\n\
         ### 4. `domain-glossary`\n\
         Terms used across multiple projects. Project-specific terms live in each project's `project-overview` / `architecture` memory.\n\
         10-20 lines.\n\n\
         ### 5. `gotchas`\n\
         Cross-project pitfalls, version mismatches, integration gotchas. Project-specific gotchas live in each project's `conventions` memory.\n\
         10-20 lines.\n\n",
    );

    // Step 3: System prompt
    prompt.push_str("---\n\n## Generate System Prompt\n\n");
    prompt.push_str(
        "Start from the `## System Prompt Draft` section below, fill in the bracketed placeholders \
         from the memories you just read, and write the result directly to `.codescout/system-prompt.md` \
         with `create_file` (NOT `memory(action=\"write\", topic=\"system-prompt\")` — it is the \
         always-on root file injected into every session, not a memory topic).\n\
         Include: entry points per project, key abstractions, search tips scoped by project,\n\
         navigation strategy for the workspace, and project rules.\n\n\
         Put these lines, word for word, in `## Project Rules`:\n\n\
         Tracking work goes to a box: run `codescout box`, and get_guide(\"box\") shows the card and the citation grammar.\n\n\
         A tracker job of about ten entries or twenty box writes, with work left for you, goes to a background fork. See get_guide(\"scribe\").\n\n",
    );

    // Step 4: CLAUDE.md refresh
    prompt.push_str("---\n\n## Refresh CLAUDE.md\n\n");
    prompt.push_str(
        "In a repository with no `CLAUDE.md`, offer to make a short one with `create_file` that says \
         where the memories are, and skip the rest of this section.\n\n\
         Read `read_file(\"CLAUDE.md\")` to see its heading structure.\n\n\
         Compare each section with the memories you just wrote. For sections that\n\
         overlap with memory content, offer to replace the body with a memory reference:\n\
         `See codescout memory 'repo-architecture' (Key Patterns section).`\n\n\
         **preserve user-specific content:** personal preferences, code style rules,\n\
         iron rules, git workflow specifics, private notes — anything not derivable\n\
         from the codebase. Do NOT touch sections the user wrote for their own use.\n\n\
         **Add memory discovery hints** if CLAUDE.md doesn't already list available memories.\n\n\
         Present a summary of proposed changes and ask for approval before modifying.\n\n",
    );

    // The end of the run: what no call before it makes or commits.
    prompt.push_str("---\n\n## Finish\n\n");
    prompt.push_str(
        "With the user's yes:\n\n\
         - run `codescout box` once: it makes the index and the root ledger; run the commit line it prints\n\
         - commit the new files under `.codescout/`, and `CLAUDE.md` when you changed it\n\n",
    );

    // Return contract
    prompt.push_str("---\n\n## Return Contract\n\n");
    prompt.push_str(
        "Return a summary with:\n\
         - Workspace-level memories written (list topics)\n\
         - System prompt written (`.codescout/system-prompt.md`)\n\
         - Cross-project patterns discovered\n\
         - CLAUDE.md changes proposed/applied\n\
         - Any issues or gaps\n",
    );

    prompt
}

/// Build dispatch instructions for workspace onboarding.
pub(crate) fn build_workspace_instructions(
    project_prompts: &[(String, String)],
    synthesis_path: &str,
    subagent_capable: bool,
    index_missing: bool,
) -> String {
    // The project prompts search the index, so it is built before the first of them is read.
    let index_first = if index_missing {
        "Run `codescout index` and wait for it (with `run_in_background=true` on a large \
         repository):\n  the semantic index is not built, and the project prompts search it. If \
         it fails, go on: they\n  use `grep`. Then "
    } else {
        ""
    };
    if subagent_capable {
        let mut instructions = format!(
            "\
Onboarding required — this is a workspace with {} projects.

Step 1: Ask the user, in one message, whether you may commit what onboarding writes:
  `.gitignore` when it changed, `.codescout/`, and the memories box.
  With the yes, run the `gitignore_commit` of this response when present: the box needs it.

Step 2: {index_first}{} {} subagents IN PARALLEL — one per project:",
            project_prompts.len(),
            if index_missing { "spawn" } else { "Spawn" },
            project_prompts.len(),
        );

        for (id, path) in project_prompts {
            // `path` carries the project's id (`onboarding-project-<id>.md`), which a workspace
            // file names: a JSON string literal, so a `"` or `\` in an id still parses.
            instructions.push_str(&format!(
                "\n  - {id}: read_file({}) and follow all instructions",
                crate::util::text::json_quote(path),
            ));
        }

        instructions.push_str(&format!(
            "\n\n\
Step 3: Wait for ALL subagents to complete.\n\n\
Step 4: Read the synthesis prompt and write workspace memories:\n\
  read_file(\"{synthesis_path}\")\n\n\
Follow the synthesis instructions to read back per-project memories,\n\
write workspace-level memories, generate `.codescout/system-prompt.md`\n\
from the draft in that file, and offer to refresh CLAUDE.md."
        ));

        instructions
    } else {
        let mut instructions = format!(
            "\
Onboarding required — this is a workspace with {} projects.

Step 1: Ask the user, in one message, whether you may commit what onboarding writes:
  `.gitignore` when it changed, `.codescout/`, and the memories box.
  With the yes, run the `gitignore_commit` of this response when present: the box needs it.

Step 2: {index_first}{} each project one at a time:",
            project_prompts.len(),
            if index_missing { "explore" } else { "Explore" },
        );

        for (id, path) in project_prompts {
            // `path` carries the project's id (`onboarding-project-<id>.md`), which a workspace
            // file names: a JSON string literal, so a `"` or `\` in an id still parses.
            instructions.push_str(&format!(
                "\n  - {id}: read_file({}) and follow all instructions",
                crate::util::text::json_quote(path),
            ));
        }

        instructions.push_str(&format!(
            "\n\n\
Step 3: Read the synthesis prompt and write workspace memories:\n\
  read_file(\"{synthesis_path}\")"
        ));

        instructions
    }
}

#[cfg(test)]
mod route_path_tests {
    use super::build_workspace_instructions;
    use crate::util::text::json_string_after;

    /// What a project id can hold that a raw `read_file("…")` cannot carry. The prompt file of a
    /// project is `.codescout/tmp/onboarding-project-<id>.md`, so the id is in the path. Not files:
    /// the builder takes the paths as `&str`.
    const IDS: [&str; 9] = [
        "plain",
        "sp ace",
        "q\"uote",
        "it's",
        "back\\slash",
        "tab\there",
        "ünï€😀 日本",
        "a\"b\\c 'd' $e `f` ü",
        "e\\\"\\\\\"",
    ];

    /// Each project's prompt is named as a `read_file(<path>)` call that reads back to the path,
    /// in the instructions for a client that spawns subagents and in the ones for a client that
    /// does not: the two build the line at two sites.
    #[test]
    fn the_prompt_file_of_each_project_reads_back_to_its_path() {
        let project_prompts: Vec<(String, String)> = IDS
            .iter()
            .map(|id| {
                (
                    id.to_string(),
                    format!(".codescout/tmp/onboarding-project-{id}.md"),
                )
            })
            .collect();
        for subagent_capable in [true, false] {
            let text = build_workspace_instructions(
                &project_prompts,
                ".codescout/tmp/onboarding-workspace-synthesis.md",
                subagent_capable,
                true,
            );
            for (id, path) in &project_prompts {
                let marker = format!("  - {id}: read_file(");
                let (got, rest) = json_string_after(&text, &marker);
                assert_eq!(
                    &got, path,
                    "subagent_capable={subagent_capable} {id:?}: {text}"
                );
                assert!(
                    rest.starts_with(") and follow all instructions"),
                    "subagent_capable={subagent_capable} {id:?}: {text}"
                );
            }
        }
    }

    /// The first step of a project's prompt tells the subagent to `tree(<root>)`. The root is the
    /// project's directory relative to the workspace, written in forward-slash form (the
    /// convention of `to_forward_slash`, which turns a `\` into a `/`) and as a JSON string
    /// literal, so a `"` or a `'` in a directory name still parses. Fed a `&str`, no directory.
    #[test]
    fn the_tree_call_of_a_project_prompt_reads_back_to_its_root() {
        for root in [
            "plain/sub",
            "sp ace/it's",
            "q\"uote/dir",
            "back\\slash\\dir",
            "tab\there",
            "ünï€😀 日本/x",
            "a\"b\\c 'd' $e `f` ü",
        ] {
            let project = crate::workspace::DiscoveredProject {
                id: "p".to_string(),
                relative_root: std::path::PathBuf::from(root),
                languages: vec!["rust".to_string()],
                manifest: None,
            };
            let text = super::build_per_project_prompt(&project, &[], None);
            let (got, rest) = json_string_after(&text, "- `tree(");
            assert_eq!(got, root.replace('\\', "/"), "{root:?}");
            assert!(
                rest.starts_with(")` — top-level structure"),
                "{root:?}: {rest:.80}"
            );
        }
    }

    #[test]
    fn nested_detection_distinguishes_prefix_siblings_from_nested_members_and_normalizes_backslashes(
    ) {
        let api = crate::workspace::DiscoveredProject {
            id: "api".to_string(),
            relative_root: std::path::PathBuf::from("api"),
            languages: vec!["rust".to_string()],
            manifest: Some("Cargo.toml".to_string()),
        };
        let api_v2 = crate::workspace::DiscoveredProject {
            id: "api-v2".to_string(),
            relative_root: std::path::PathBuf::from("api-v2"),
            languages: vec!["rust".to_string()],
            manifest: Some("Cargo.toml".to_string()),
        };
        let api_worker = crate::workspace::DiscoveredProject {
            id: "worker".to_string(),
            relative_root: std::path::PathBuf::from("api/worker"),
            languages: vec!["python".to_string()],
            manifest: Some("pyproject.toml".to_string()),
        };
        let api_worker_win = crate::workspace::DiscoveredProject {
            id: "worker-win".to_string(),
            relative_root: std::path::PathBuf::from(r"api\worker-win"),
            languages: vec!["python".to_string()],
            manifest: None,
        };

        // api vs api-v2 only: api-v2 is a sibling, NOT nested under api.
        let sibling_only =
            super::build_per_project_prompt(&api, &[api.clone(), api_v2.clone()], None);
        assert!(
            sibling_only.contains("Sibling projects") && sibling_only.contains("api-v2"),
            "api-v2 must be treated as a sibling of api:\n{sibling_only}"
        );
        assert!(
            !sibling_only.contains("Nested member projects"),
            "api-v2 must NOT be treated as nested inside api:\n{sibling_only}"
        );
        assert!(
            sibling_only.contains("Do NOT explore sibling projects"),
            "{sibling_only}"
        );

        // api vs api/worker and api\worker-win + api-v2: worker and worker-win are nested,
        // api-v2 stays a sibling.
        let mixed = super::build_per_project_prompt(
            &api,
            &[api.clone(), api_v2, api_worker, api_worker_win],
            None,
        );
        assert!(
            mixed.contains("Nested member projects")
                && mixed.contains("`api/worker/`")
                && mixed.contains("`api/worker-win/`"),
            "nested children (including backslash-separated paths) must be listed:\n{mixed}"
        );
        assert!(
            mixed.contains("Sibling projects") && mixed.contains("api-v2"),
            "api-v2 must remain under Sibling projects:\n{mixed}"
        );
        assert!(
            mixed.contains("including its own source directories")
                && mixed.contains(
                    "EACH source subdirectory belonging to this project individually (skipping nested member directories: `api/worker/`, `api/worker-win/`)"
                ),
            "Step 2 and Phase 2 must preserve own source dirs while skipping nested members:\n{mixed}"
        );
    }

    #[test]
    fn fence_markdown_block_hides_embedded_headings_from_section_resolution() {
        let draft = super::build_system_prompt_draft(
            &["rust".into()],
            &["src/main.rs".into()],
            None,
            None,
            &[],
        );
        let doc = format!(
            "## Before\n\ntext\n\n## System Prompt Draft\n\n{}\n## Optional: FEATURES.md\n\n> note\n",
            super::fence_markdown_block(&draft)
        );
        let range =
            crate::markdown::headings::resolve_section_range(&doc, "## System Prompt Draft")
                .expect("resolve System Prompt Draft");
        let lines: Vec<&str> = doc.lines().collect();
        let slice = lines[range.heading_line - 1..range.end_line].join("\n");
        assert!(
            slice.contains("# Project — Code Explorer Guidance")
                && slice.contains("## Project Rules"),
            "resolved section must include the complete draft:\n{slice}"
        );
        assert!(
            !slice.contains("## Optional: FEATURES.md"),
            "resolved section must stop before Optional: FEATURES.md:\n{slice}"
        );

        // A draft containing triple backticks gets a 4-backtick outer fence so headings after
        // the inner fence remain hidden too.
        let with_inner_fence = "# Inner\n\n```rust\nfn x() {}\n```\n\n## After Inner Fence\nbody\n";
        let fenced = super::fence_markdown_block(with_inner_fence);
        assert!(fenced.starts_with("````markdown\n"), "{fenced}");
        let doc2 =
            format!("## System Prompt Draft\n\n{fenced}\n## Gathered Workspace Data\n\ndata\n");
        let r2 = crate::markdown::headings::resolve_section_range(&doc2, "## System Prompt Draft")
            .expect("resolve with inner fence");
        let lines2: Vec<&str> = doc2.lines().collect();
        let slice2 = lines2[r2.heading_line - 1..r2.end_line].join("\n");
        assert!(slice2.contains("## After Inner Fence"), "{slice2}");
        assert!(!slice2.contains("## Gathered Workspace Data"), "{slice2}");
    }
}

/// `build_system_prompt_draft` reads `workspace.toml` for the dependency table; the file is
/// repository content, so a FIFO there must not hold the onboarding call.
#[cfg(all(test, unix))]
mod workspace_toml_read_tests {
    use super::*;
    use crate::util::fs::special_file_fixtures::{make_fifo, within_deadline};

    fn two_projects() -> Vec<crate::workspace::DiscoveredProject> {
        ["api", "web"]
            .iter()
            .map(|id| crate::workspace::DiscoveredProject {
                id: (*id).to_string(),
                relative_root: std::path::PathBuf::from(id),
                languages: vec!["rust".to_string()],
                manifest: None,
            })
            .collect()
    }

    fn draft(root: std::path::PathBuf) -> String {
        build_system_prompt_draft(&[], &[], Some(&root), Some(&two_projects()), &[])
    }

    #[test]
    fn a_fifo_workspace_toml_does_not_hold_the_draft_and_a_regular_one_still_adds_dependencies() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let ws = crate::config::workspace::workspace_config_path(dir.path());

        std::fs::write(
            &ws,
            "[workspace]\nname = \"w\"\n[[project]]\nid = \"web\"\nroot = \"web\"\ndepends_on = [\"api\"]\n",
        )
        .unwrap();
        let with_deps = draft(dir.path().to_path_buf());
        assert!(
            with_deps.contains("web depends on api"),
            "control: a readable workspace.toml adds the table"
        );
        std::fs::remove_file(&ws).unwrap();

        make_fifo(&ws);
        let root = dir.path().to_path_buf();
        let got = within_deadline(
            "build_system_prompt_draft on a FIFO workspace.toml",
            move || draft(root),
        );
        assert!(got.contains("## Workspace Projects"), "{got}");
        assert!(!got.contains("Cross-project dependencies"), "{got}");
    }
}
/// `append_preferences_section` reads the preferences of the project it is given, from the store
/// it is given. The wiring to the call's pin (`semantic_memory_store_for`) is covered by the
/// `Agent` store tests; this pins the rendering and the project scoping of the store read.
#[cfg(test)]
mod preferences_tests {
    use super::append_preferences_from_store;
    use crate::memory::checkout::{CheckoutKeys, CheckoutMemory};
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::SemanticMemoryStore;
    use crate::retrieval::memory_payload::SemanticMemory;

    /// The memory of a checkout whose key is `key`, over `store`.
    fn view(key: &str, store: &std::sync::Arc<InMemorySemanticMemoryStore>) -> CheckoutMemory {
        let keys = CheckoutKeys {
            own: key.into(),
            main: None,
        };
        CheckoutMemory::new(keys, store.clone(), None)
    }

    fn preference(project: &str, title: &str) -> SemanticMemory {
        SemanticMemory {
            project_id: project.into(),
            bucket: "preferences".into(),
            title: title.into(),
            content: format!("content of {title}"),
            anchors: Vec::new(),
            created_at: "2026-10-24T00:00:00Z".into(),
            updated_at: "2026-10-24T00:00:00Z".into(),
        }
    }

    #[tokio::test]
    async fn the_section_lists_only_the_given_projects_preferences() {
        let store = std::sync::Arc::new(InMemorySemanticMemoryStore::new());
        store
            .upsert(&preference("proj-a", "tabs"), &[1.0])
            .await
            .unwrap();
        store
            .upsert(&preference("proj-b", "spaces"), &[1.0])
            .await
            .unwrap();

        let mut for_b = String::new();
        append_preferences_from_store(&view("proj-b", &store), &mut for_b).await;
        assert!(for_b.contains("## User Preferences"), "{for_b}");
        assert!(for_b.contains("**spaces:**"), "{for_b}");
        assert!(
            !for_b.contains("tabs"),
            "another project's preference leaked: {for_b}"
        );

        let mut for_none = String::new();
        append_preferences_from_store(&view("proj-c", &store), &mut for_none).await;
        assert!(
            for_none.is_empty(),
            "no preferences, no section: {for_none}"
        );
    }
}
