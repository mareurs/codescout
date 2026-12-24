---
kind: entry
status: done
title: 'box-files: the first spec said edit commits its files and a key-space glob excludes files/'
closed: 2026-12-24
created: 2026-11-24
entry_kind: friction
log:
- '2026-11-24 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the spec `docs/superpowers/specs/2026-11-24-box-memories-and-attachments-design.md` said that the commit of `edit` holds the attached files, but `edit` commits nothing and prints a git line (`rewrite`, `src/cli/boxes/write/rewrite.rs:420`, passes its paths to `changed(...)`). It also put `files/` outside the key space with a `key-space.toml` glob, but the key space uses `globset`, where `*` crosses `/` (`KeySpace::from_patterns`, `src/librarian/identity/key_space.rs:71`), so `docs/trackers/*/files` would also exclude a whole box keyed `files`.

**What I did:** changed the spec before the plan: `edit` names its committed files in its printed line, and the git scan drops the paths that `place()` skips (a rule in code, exact, and valid in every repository).

**Worth keeping:** a design line that names a commit step or a config glob needs the verb's commit mode and the glob engine read first.

## Closed

The work it describes has ended. Spec was amended before the plan; box-files landed. (src/librarian/lifecycle/layout.rs:253 entry_files_of)
