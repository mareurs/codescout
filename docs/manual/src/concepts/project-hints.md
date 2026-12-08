# Project Hints
For a project that has not been onboarded, `workspace(action: activate)` returns a
`project_hints` field with manifest-derived context. An onboarded project gets no such
field: its memories hold this context.

## Why

An agent in a project with no memories sees only the `languages` list. `project_hints`
adds the manifest and the entry points from a cheap probe of the project root.

It reports what is on disk and names no build or test commands. A command guessed from a
manifest name can be wrong, and an agent that sees the manifest knows the usual ones.

## What you get

```json
{
  "status": "ok",
  "project": "codescout",
  "project_root": "/home/you/work/codescout",
  "languages": ["rust"],
  "project_hints": {
    "primary_language": "rust",
    "manifest": "Cargo.toml",
    "entry_points": ["src/main.rs", "src/lib.rs"],
    "onboarded": false
  },
  "memories": [],
  "hint": "Run workspace(action: status) for health checks and memory staleness."
}
```

### Fields

| Field | Meaning |
|-------|---------|
| `primary_language` | Language inferred from the detected manifest. `null` when no manifest recognised. |
| `manifest` | Filename that drove detection (`Cargo.toml`, `package.json`, etc.). |
| `entry_points` | Canonical entry-point files that exist on disk. Capped at 3. |
| `onboarded` | Always `false` when the field is present: an onboarded project gets no `project_hints`. |

## Supported manifests

| Manifest | Language | Notes |
|----------|----------|-------|
| `package.json` | `typescript` if `tsconfig.json` also exists, else `javascript` | Checked first — Node projects sometimes ship a `pyproject.toml` for tooling. |
| `Cargo.toml` | `rust` | |
| `pyproject.toml` / `setup.py` | `python` | |
| `go.mod` | `go` | |
| `pom.xml` | `java` | |
| `build.gradle.kts` / `build.gradle` | `kotlin` | |

## Relationship to `onboarding`

`project_hints` is **not** a replacement for `codescout onboard`. It's a
cheap fallback for when `codescout onboard` has never been run:

| Signal | Source |
|--------|--------|
| Primary language, manifest, entry points | `project_hints` — only before onboarding |
| README summary, architecture notes, memory writes | `onboarding` — only after full scan |
| System prompt draft | `onboarding` — only after full scan |

After onboarding, the memories (`project-overview`, `architecture`, `development-commands`)
are the source, and the activation response leaves `project_hints` out.

## Behaviour

- No probe runs if the project root has no recognised manifest — fields are
  `null` / empty arrays.
- All probes are read-only file-existence checks. No file parsing beyond
  checking `tsconfig.json` presence for TS vs JS disambiguation.
- First manifest match wins. `package.json` takes priority; otherwise the
  order is: Cargo.toml → pyproject.toml → setup.py → go.mod → pom.xml →
  build.gradle.kts → build.gradle.
