**Do not `replace` a parent to add a child.** `replace` always consumes the section's
subsections; `include_subsections: true` only permits it. Rebuilding `## Wins` from memory
to add `### W-3` drops every child you forgot, and the shrink guard cannot see that when the
write grows the file. The response lists what it consumed in `replaced_subsections`: read it
(afterwards, § *doc — Event Log*). To add a sibling, `insert_after` the last existing child.

