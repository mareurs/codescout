---
kind: entry
status: adopted
title: The root box is the runtime box, with verbs from the binary and verbs the repository commits
closed: 2026-12-28
created: 2026-11-18
entry_kind: idea
log:
- '2026-11-18 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-12-28 open -> adopted codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
source: conversation with the operator, 2026-11-18, session 65d9443f
status_since: 2026-12-28
when: next
---

**The idea (operator, 2026-11-18):** one default box is the runtime of an agent in a repository. It holds `codescout py` and the utilities that agents use. Other agents may add a utility that proved useful. It also holds the templates from which a new box is made.

**What exists (read 2026-11-18):**

- The root box is `.codescout/`. Its index is `.codescout/harness.md`. A root verb is a `.py` file directly in `.codescout/scripts/`. `codescout box` lists what it finds, and today it prints `root verbs: none`.
- The Python environment is outside the checkout, and `.codescout/py/requirements.txt` is its committed manifest. This repository has no manifest today.
- The binary carries the helper module `codescout` and writes it into the environment, so the module cannot disagree with the binary that runs it.
- The stream `residuals` has an entry kind `script` for "a script that helped". No entry of that kind exists yet.

**What is missing:**

- **Verbs that come with the binary.** A default set is the same in every repository, so it has the reason the helper module has to be carried by the binary: a fix reaches every repository with one release, and a copy in each repository drifts.
- **A rule for a utility that an agent adds.** The rules for a verb apply: a test, a first docstring line as its description, no write except through the door. It is code that runs with the user's full rights, so it goes through the normal commit and review, never through the commit of new entries.
- **A place rule.** A utility that serves one box lives in that box. Only a utility that two boxes use belongs to the root. Without that rule the root becomes a drawer of unrelated scripts.

**First candidates, from use and not from a plan:**

- A verb that turns a markdown draft into an entry. The session that filed this entry wrote such a helper in its scratchpad to file its entries, because a verb reads JSON on stdin and a markdown body does not pass a shell argument safely.
- The shared `add` verb: [[2026-11-18-one-shared-add-verb-for-every-box]].
- A verb that makes a box from a template (see the idea on templates).

**Open for the operator:** which utilities the binary carries and which the repository commits. A carried verb changes only with a release; a committed verb changes with a commit and is under each repository's review.

## Closed

Built. The core verbs come with the binary, `codescout box new` makes a box from a template, `add` takes a markdown body, and `.codescout/harness.md`, section "Add a verb", says where a root, box or collection verb lives and that it needs a test.

**Promoted to:** [[2026-11-22-default-box-design]]
