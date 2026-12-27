---
kind: entry
status: fixed
title: A workspace member with the root directory's name gets the root's id, so onboarding writes one prompt for both projects
closed: 2026-12-27
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-27 open -> fixed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
severity: low
status_since: 2026-12-27
---

Seen 2026-12-27 with the installed binary `b4a47b892` on a sample repository.

**Reproduction:** a repository in a directory `shop`, with a `Cargo.toml` at its root and a member `shop/Cargo.toml`. Run `codescout onboard`.

**Observed:** both projects have the id `shop`. `project_prompts` lists `.codescout/tmp/onboarding-project-shop.md` twice, step 2 names that file twice, and the file on disk is the member's (`Root: shop`). The prompt of the root project is overwritten, so nobody explores the root. The two also share `.codescout/projects/shop`.

**Expected:** one prompt per project, each under its own path.

**Where:** `src/tools/onboarding.rs` builds the file name from `project.id` alone (`onboarding-project-{}.md`); the ids come from the workspace discovery in `src/workspace.rs`, which does not make them unique.

**Not affected:** `search_by_description(project_id="shop")` picks the member since `83e999bee`.

**Fix idea:** make the ids unique at discovery (the member's relative path when the name is taken), so every surface keyed on the id follows. Check first what existing `.codescout/projects/<id>` folders and index keys hold under the old id.

## Closed

Fixed in `f131f1515`, merged to `experiments` in `bc8020a4b`; not yet in an installed binary.

Cause: `discover_projects` did have a fallback for a taken id, the path with `-` for `/`, but for a member directly below the root that path is the name again. A member directory `root` clashed the same way with the id of a root without a manifest.

Now both names of the root are reserved, and the fallbacks are the path, then `<workspace>-<path>`, then a number: `shop/shop` is `shop-shop`. In a linked worktree the main checkout's name counts, so the member's memory folder is the same there.

Checked: 7 new or changed tests fail with the old fallback and pass with the fix (714 passed for workspace, semantic, onboarding, member); clippy clean. No migration: a scan of the 106 codescout projects under `~/work` and `~/agents` found none with this case.
