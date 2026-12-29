# File Diversity in `search_by_description`

A page of results answers "which file do I open?". Two things fill it with places that do not help:
several chunks of one long file, and test files, whose words match a query as well as the code they
test.

## The order

Code and documents are ranked apart. Inside each group, after the ranking:

1. The first chunk of each file comes first. A second chunk of the same file goes after them.
2. A test file goes after the files that are not tests. This rule is off when the query holds the
   word `test`, `tests` or `testing`.

No result is dropped, so a search with `path` set to one file still fills its page. The order is
applied to blocks of 20 ranked results, so that a page does not change when a later page is asked
for (`offset`).

A test file is known by its path: a folder such as `tests/`, or a name such as `a_test.go`,
`test_a.py`, `a.test.ts` or `ATest.kt`. Tests inside a source file (`mod tests` in Rust) stay with
their file.

## When it may hurt

- You look for a test and do not say so. Put the word `test` in the query, or set `path` to the
  test folder.
- You want every matching chunk of one file. Set `path` to that file.
