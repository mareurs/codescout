# Constitution

> ⚠ **Unreleased — on the `experiments` branch only.** Not in v0.15.0 and not on
> crates.io; the API may change without notice. The full cohort is listed under
> `[Unreleased]` in
> [CHANGELOG.md](https://github.com/mareurs/codescout/blob/experiments/CHANGELOG.md).

A box collection for rules the agent must follow no matter what — enforced
mechanically by hooks rather than by trusting prose.

## What it is not

Not a place for advisory guidance. "Prefer X over Y", "consider Z" belong in a
regular box or a memory. A constitution rule is one whose violation should
*stop* a tool call, which means it has to be phrased tightly enough that a hook
can act on it without judgement.

## Enabling enforcement

Make the collection once, from the built-in `constitution` template:

```bash
codescout box new constitution --title "Constitution"
```

The hooks of codescout-companion read the collection `constitution`
(`docs/boxes/constitution/constitution/`). A repository without it has no rules,
and the hooks do nothing.

## Rule shape

One entry is one rule:

- the **title** names the rule;
- the **body** is the rule text a hook shows;
- the optional list field **`paths`** holds the globs that scope it;
- the **status** is `active` or `superseded`.

```bash
codescout box constitution add \
  '{"title":"Never disable a constraint via weight 0","kind":"rule","fields":{"paths":["**/solver/**"]}}' \
  --text body - <<'EOF'
A constraint_profiles weight of 0 or 1 is a sentinel, not disabled — read the lambda before touching it.
EOF
```

`paths` is what splits the two enforcement modes:

| Rule | Enforcement |
|---|---|
| `paths` present | `PreToolUse` deny — the call against a matching path is blocked |
| `paths` absent | `UserPromptSubmit` injection — the rule is put in front of the agent every turn |

Only an `active` rule counts.

## The CLI the hooks call

```bash
codescout constitution-check --path src/solver/Foo.kt   # path-scoped rules
codescout constitution-check                            # global, path-less rules
```

It prints a JSON array of `{id, tracker_id, title, rule}`. `id` is the key of the
entry and `tracker_id` the key of the collection.

Read-only and fast, because it runs on every tool call. It **always exits 0** and
prints `[]` on any internal error — a hook that could fail closed would make a
read hiccup look like a policy violation and block legitimate work.

`--project` overrides the project root, which otherwise defaults to the working
directory. The command reads the entry files of the git root at or above it, so it
needs no catalog.

## Maintaining a constitution

- Add rules with `codescout box constitution add`.
- **Never delete a rule.** Supersede it:
  `codescout box constitution supersede <old> --title T --text body -` files the
  new rule and closes the old one. The new rule does not take over `paths`: give
  them again with `'{"fields":{"paths":[…]}}'`. A denied tool call cites the key of a rule, and
  that citation has to keep resolving to something after the rule changes.
- When a call is denied citing a rule, read that rule's entry before retrying
  (`codescout box constitution show <key> --full`).

## Where this lives

`src/cli/boxes/templates/constitution/readme.md` (the template),
`src/librarian/tools/constitution_check.rs` (`find_matching_rules`,
`find_global_rules`), and `src/cli/constitution_check.rs` for the subcommand.

## Related

- [Entry Citations](entry-citations.md)
- [Routing Plugin](routing-plugin.md) — where the hooks live
