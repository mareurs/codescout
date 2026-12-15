# Task 6 report: `box check` reports what the layout forbids

Commit: f5a1c0bfd `feat(box): check reports a collection inside a collection and a shared readme key` (branch feat/nested-collections). One file changed: `src/cli/boxes/check.rs` (+164 lines, of which about 85 are tests).

## Implemented

A new field `Findings::layout: Vec<String>`, filled by `layout_findings(root, &address)`. It follows the pattern of the existing kinds: struct field, `is_empty`, `render_text` list labelled `layout`, `--json` key `layout` (both the plain and the `extra`/root-check object), exit status 1 (through `is_empty`).

1. Collection inside a collection: for each collection `inner` of `collection_addresses(root)`, `collection_above(root, inner)` (the shared helper of `create_lifecycle`) gives `outer`. Text verbatim from the brief.
2. Shared readme key: pairs of `collection_addresses` (sorted, so `a` before `b`) with equal `Address::readme_key()`. Text verbatim from the brief. I did not call `readme_key_refusal` (it formats a refusal for a new address, with other words); the rule it shares is `readme_key()` equality, which is the one rule used.
3. Third finding, `reserved_folders` (about 33 lines incl. helper `holds_readme`, so within the 40-line limit): in the box folder and in each group folder above the checked collection, a child folder named `files` or `scripts` that holds a readme at any depth. Skipped on purpose: the box's own `scripts/` (its verbs folder), and everything below a folder that holds a readme (a collection's `files/` and `scripts/` are its support folders).
   Text: `docs/boxes/l/files uses "files", a folder name reserved for a box's support files: move it by hand`.

Which check shows a finding: a finding shows in the check of every collection party to it (the inner and the outer; the two sharers). A reserved folder shows in the check of every collection below the box or group that holds it. I chose this because `check` runs once per collection (`on_box::over_each`) and a `files` folder has no address of its own to check; the cost is that `codescout box <box> check` over a box with several collections repeats the line once per affected collection.

## Verified facts about `files` and `scripts`

- `place("docs/boxes/<box>/files/readme.md")`: `support_split` treats `files` as a support folder only at index 2 or later, so at index 1 it is a collection readme. `collection_addresses` skips the folder (`RESERVED_SEGMENTS`), so no walk and no check ever sees it.
- `box mv` refuses its source: `resolve` calls `parse_target`, which refuses a path segment named `files` or `scripts` (`address.rs:146`), and `resolve` maps that to `BadKey`. The test asserts `resolve(root, "l/files").is_err()`. So the finding says `move it by hand` (the brief's fallback), not `rename it with codescout box mv`.
- `docs/boxes/<box>/scripts/readme.md`: `place` returns `None` (a file below a `scripts/` folder is a support path at any index), so it is inert, not a collection. It is not reported. A `scripts/` folder in a group is also inert; it is reported only when it holds a readme, since the author most likely meant a collection.

## Tests and TDD

Tests added: `check_reports_a_collection_inside_a_collection`, `check_reports_a_shared_readme_key`, `check_reports_a_readme_in_a_folder_named_files_or_scripts` (also asserts the box `scripts/` and a collection's own `files/` and `scripts/` are not reported, and the JSON `layout` key).

RED: `scripts/with-slot.sh cargo test --lib -- cli::boxes::check`
```
test result: FAILED. 80 passed; 3 failed
failures: check_reports_a_collection_inside_a_collection, check_reports_a_shared_readme_key, check_reports_a_readme_in_a_folder_named_files_or_scripts
(e.g. "l/l/inner: check: l/l/inner (docs/boxes/l/l/inner). ... no findings.  left: 0 right: 1")
```
GREEN: same command after the change: `test result: ok. 83 passed; 0 failed`.
Wider: `scripts/with-slot.sh cargo test --lib -- cli::boxes`: `1428 passed; 0 failed`.
`scripts/with-slot.sh cargo clippy --workspace --all-targets -- -D warnings`: clean. `./bundled/fmt-mine.sh --check`: first reported two rustfmt diffs in my tests; fixed with `rustfmt --edition 2021 src/cli/boxes/check.rs`; second run clean. The commit hook's `rustfmt --check` passed.

## Item 1: what `box check` prints for a collection inside a collection

Probe (throwaway test, removed): `l/l` (outer) with an entry, `l/l/inner` with a valid entry and a malformed one.
- No entry problem: both `check l/l` and `check l/l/inner` print exactly one `layout (1):` line, the same line (`l/l/inner is a collection inside the collection l/l: move it out (...) or make l/l a group by moving its entries`), exit 1. No duplicate noise about the inner collection's entries.
- With a malformed entry inside the inner collection: the `problems` line for that file (`docs/boxes/l/l/inner/bad.md: malformed frontmatter YAML ...`) appears in BOTH checks, because `read_collection_dir` loads the inner collection's entries into the outer tree. That is one line per check, not a double count within one check, and the layout finding stands next to it. I did not change `read_collection_dir`, `end.rs` (`readiness`) or `hot_view.rs`; the shape is forbidden and now reported, and the output is sane.

## Plan versus code

- The brief put the exact finding texts; used verbatim, except the third (tail `move it by hand`, per the brief's fallback).
- The list label `layout` and the field name `layout` are my choice (the plan names none).
- `collection_above` returns the shallowest collection above; a three-level nesting reports the pair (shallowest outer, inner) for each inner.

## Self-review and concerns

- A reserved `files` folder in a box with no other collection is reported by no check (nothing to run `check` on). Accepted; the box-level root check could cover it later.
- The same finding repeats across the collections of one box in `codescout box <box> check`. Follows from "a finding shows where it applies".
- `holds_readme` recurses with no depth limit and no symlink guard (`file_type()` of a `DirEntry` does not follow symlinks, so a symlink loop does not recurse). It runs only for folders literally named `files` or `scripts` above the collection.
- `collection_addresses` is walked once per check (same cost as the root check).
