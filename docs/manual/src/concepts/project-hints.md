# Project Hints
For a project that has not been onboarded, `workspace(action: activate)` adds a
`not onboarded:` line with manifest-derived context. An onboarded project gets no such
line: its memories hold this context.

## Why

An agent in a project with no memories sees only the `languages` line. This line adds the
manifest and the entry points from a cheap probe of the project root.

It reports what is on disk and names no build or test commands. A command guessed from a
manifest name can be wrong, and an agent that sees the manifest knows the usual ones.

## What you get

```text
activated my-tool (rw) at /home/you/work/my-tool · moved: every caller
index: not_indexed — Run codescout index to enable search_by_description.
languages: rust
memories: none
not onboarded: rust, Cargo.toml, entry points src/main.rs, src/lib.rs
```

The parts are, in order: the language inferred from the manifest, the manifest file name, and
at most 3 entry-point files that exist on disk. A part that was not detected is left out.
`(partial language scan)` ends the line when the language scan did not finish.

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

The line is **not** a replacement for `codescout onboard`. It's a
cheap fallback for when `codescout onboard` has never been run:

| Signal | Source |
|--------|--------|
| Primary language, manifest, entry points | the `not onboarded:` line — only before onboarding |
| README summary, architecture notes, memory writes | `onboarding` — only after full scan |
| System prompt draft | `onboarding` — only after full scan |

After onboarding, the memories (`project-overview`, `architecture`, `development-commands`)
are the source, and the activation response leaves the line out.

## Behaviour

- No probe runs if the project root has no recognised manifest — fields are
  `null` / empty arrays.
- All probes are read-only file-existence checks. No file parsing beyond
  checking `tsconfig.json` presence for TS vs JS disambiguation.
- First manifest match wins. `package.json` takes priority; otherwise the
  order is: Cargo.toml → pyproject.toml → setup.py → go.mod → pom.xml →
  build.gradle.kts → build.gradle.
