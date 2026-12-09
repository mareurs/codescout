# Rebase of box-v2-types onto experiments

Status: DONE_WITH_CONCERNS

- Old tip: `ad9243e6f71dc23583b4e82a8dcd7e77954a1e7f` (recorded before any change)
- Old merge base: `5c76e15df1749242f087048ec1523ae17e22a203`
- New tip: `6df752b413bb8be8da45b145fbc2dae9557b3421`
- Rebased onto: `1824e4cfbc44709c853a8ec7e403a39e66755262`
- Nothing pushed. The main checkout was not edited.

`experiments` moved during the work. The conflicts were resolved on `188861e8a`; three further
commits (`391079139`, `38e704d64`, `1824e4cfb`, all under docs) then arrived, and a second rebase
onto `1824e4cfb` applied with no conflict. The test run below is from the final tip.

## Commit map (`git range-diff`)

| old | new | change |
|---|---|---|
| b2bb209a3 | 990c586b4 | identical |
| 99baa744d | 324ad9f74 | identical |
| 16ad09b3f | 83651bc51 | identical |
| 218d4e688 | a64cb530d | identical |
| 26ef9cbb5 | 6209308b1 | conflict resolution |
| dbcf7755e | 5eec20dce | conflict resolution |
| ad9243e6f | eb616579b | identical |
| (new) | 6df752b41 | `test(box): promotion asks the required fields of the destination kind` |

Older SHAs in `progress.md` and the task reports of this folder name the old commits.

## Conflicts

### 1. `src/librarian/lifecycle/write.rs`, at 26ef9cbb5

`d392e183e` replaced the inline missing-field filter of `new_entry` with
`missing_required_entry_fields(schema, &input.fields)`. The branch changed the inline filter to
`required_for(input.entry_kind)`.

Resolution: keep the helper and give it the kind:
`missing_required_entry_fields(schema, input.entry_kind, &input.fields)`.

The following went into the same commit, so that it compiles and carries the rule:

- `entry.rs`: `missing_required_entry_fields(schema, kind, fields)` asks `schema.required_for(kind)`.
- `promote.rs`: `target_planned` settles the kind before it validates the fields, and
  `target_fields` takes `kind: Option<&str>`.

`cargo check -p codescout --all-targets --no-default-features` passed at this stop.

### 2. `src/cli/boxes/promote.rs`, at dbcf7755e

`d392e183e` kept the `(Some, _) / (None, [only]) / (None, _)` kind match and returned the fields
for an unsettled kind. The branch replaced the match with `schema.default_kind()`.

Resolution: `let kind = args.kind.as_deref().or_else(|| schema.default_kind());`, then
`target_fields(schema, kind, ...)`, then the early return that still carries `fields` and `notes`.
The gate's status stays the branch's `schema.initial_for(kind)`.

`cargo check` passed at this stop too.

## Unknown destination kind

With several kinds and no `--kind`, the behaviour of `d392e183e` is unchanged:
`required_for("")` falls back to the union `required_fields`, so the union is asked first, the
fields are passed on, and the filing then refuses for the missing kind. The test pins the first
step (refusal that names `severity`). An undeclared `--kind` takes the same fallback.

## `required_fields` uses checked

`d392e183e` added one read of `required_fields`: the body of `missing_required_entry_fields`.
It added none in `cli/boxes/write.rs` or `core.rs` (`write.rs` only gained `consume_field_flag`,
`core.rs` only usage text).

| place | judges one entry? | state |
|---|---|---|
| `entry.rs` `missing_required_entry_fields` | yes | now `required_for(kind)` |
| `lifecycle/write.rs` `new_entry` | yes | passes `input.entry_kind` |
| `cli/boxes/promote.rs` `target_fields` | yes | passes the destination kind |
| `lifecycle/write.rs` `apply_fields` | yes | already `required_for` (branch) |
| `cli/boxes/open.rs:191` `field_signature` | no, box view | unchanged, see Concerns |
| `cli/boxes/open.rs:268` `open_box` JSON `required_fields` | no, box view | unchanged |
| `schema.rs`, `templates.rs`, `mod.rs`, tests | no | unchanged |

Kind and initial status: `file_entry_in`, `cli/boxes/write.rs` `file`, `render_entry`,
`new_entry` and `target_planned` use `default_kind()` / `initial_for(kind)`.

## Tests added (`src/cli/boxes/promote.rs`, real `LibrarianDoor`)

- `promote_into_a_mixed_ledger_asks_only_the_required_fields_of_the_kind`: `--kind task` files with
  no severity; `--kind bug` without severity is refused naming it, source unchanged, nothing filed;
  with `--severity med` it files; no `--kind` asks the union.
- `promote_into_a_one_type_ledger_files_its_default_kind`: `type: task` with no `--kind` files
  `task`.

Mutation check: `target_fields` passing `""` as the kind turned the first test red (58 passed,
1 failed of 59); the line was then restored and `git status` was clean. It was done by hand in this
worktree, not with `scripts/mutation-probe.sh`, because that script runs `git reset --hard` in its
probe tree and the brief forbids it.

## Verification

| command | result |
|---|---|
| `cargo nextest run -p codescout --no-default-features -E "test(cli::boxes) \| test(librarian) \| test(memory) \| binary(cli_box)"` (final tip) | 6065 passed, 0 failed, 7863 skipped |
| `cargo clippy --workspace --all-targets --no-default-features -- -D warnings` | clean |
| `./bundled/fmt-mine.sh` | exit 0, no change |
| `git merge-tree --write-tree --name-only experiments box-v2-types` | tree `3ca62a414`, exit 0, no conflict |

Clippy ran on the same Rust sources as the final tip, before the second (docs-only) rebase.

Not run: the full gate, default-feature and `local-embed` builds, doc tests, Python tests.

## Concerns

1. The box view (`open.rs:191`, `:268`) marks a field `*` from the union. In a `types: [bug, task]`
   ledger it shows `severity*` although a task does not need it. This is not from `d392e183e` and
   judges no single entry, so it was left.
2. With the kind unknown, a caller is first asked for `severity` and only then told that `--kind`
   is missing. Kept as ruled.
3. The new one-type test pins the kind that is filed. It does not pin that `target_planned` itself
   uses the default kind, which shows only through a `files:` contract (early gate and hash plan).
