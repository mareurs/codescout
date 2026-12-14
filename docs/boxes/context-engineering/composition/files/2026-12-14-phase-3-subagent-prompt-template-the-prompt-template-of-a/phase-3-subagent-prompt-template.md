**Subagent prompt template** (fill placeholders for each project):

```
You are deep-diving the "{project_id}" project in a multi-project workspace.

## Workspace Context
{paste the Workspace Exploration Summary from Phase 1}

## Your Assignment

Write all 6 memories (project-scope) defined in memory-templates.md:
1. project-overview
2. architecture
3. conventions
4. development-commands
5. domain-glossary
6. gotchas

For domain-glossary and gotchas with nothing project-specific to record,
write the empty stub from memory-templates.md (do NOT skip).

Use: memory(action: "write", project_id: "{project_id}", topic: "<topic>", content: "...")

## Sibling Projects (for context, do NOT deep-dive these)
{list other projects with 1-sentence descriptions}

## Exploration Steps (scoped to {project_root}/)
1. tree("{project_root}") — structure
2. symbols on ALL source files in the project
3. read_file on build config, README if present
4. symbols(name=..., include_body=true) on 3-5 key functions/types
5. search_by_description for 3+ concepts specific to this project
6. Read test files to understand testing patterns

## Rules
- Be specific: file paths, function names, concrete patterns
- Do NOT document sibling project internals — note dependencies only
- 15-40 lines per memory (or empty stub for eligible topics)
- When you encounter types from sibling projects, note them as
  "imports FooType from {sibling}" but do not document FooType itself

## End-of-Run Manifest
End your final response with a single line listing exactly what you wrote:

  MANIFEST: project-overview, architecture, conventions, development-commands, domain-glossary, gotchas

The line is advisory — the parent verifies by reading back. Topics MUST
exactly match the 6 above (use empty-stub when nothing to say).
```

