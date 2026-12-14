## Phase 1 — Workspace Survey

Breadth-first sweep of all projects before any deep dive.

For each project in the workspace:
1. `tree("{project_root}")` — top-level structure
2. `symbols` on the main source directory
3. `read_file` the build config (Cargo.toml / package.json / go.mod)
4. Note: purpose, tech stack, rough file count, key entry points

