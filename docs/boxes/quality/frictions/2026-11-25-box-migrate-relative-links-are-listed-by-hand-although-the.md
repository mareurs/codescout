---
kind: entry
status: fixed-verified
title: 'box migrate: relative links are listed by hand although the old and the new path are both known'
closed: 2026-11-27
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-11-27 inbox -> fixed-verified codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-27
tool: codescout box migrate
---

Of 20 by-hand items on claude-plugins, 19 were relative links such as ../../trackers/ledgers/bugs/<entry>.md, whose target migrate has just moved to docs/boxes/bugs/bugs/<entry>.md. Four files held five links and one dead artifact id; the fix was a sed per line (claude-plugins:bd55233). The rewrite is mechanical when the target is a moved file, and the link text is not changed.

## Closed

Fixed by the commit that follows e44645222 (feat(migrate): a relative link that the move breaks is rewritten, not listed by hand). fixed_relative_link rewrites the link to the path from the folder the file lands in to the place its target lands; the #fragment, the ?query and a trailing / stay, the link text is not touched, a link that holds is left alone. The by-hand list keeps the citations in a frontmatter. Tests: a_relative_link_whose_target_moves_is_rewritten_to_the_new_place, a_relative_link_keeps_its_fragment_and_a_link_that_holds_is_not_touched, relative_to_climbs_out_of_the_folder_and_descends_into_the_target; three mutants killed (fragment dropped, fixes applied front to back, a link that holds rewritten); cli::boxes:: and lifecycle::relayout 984 passed. Not checked: a second run on the rewritten files (by reading the code it finds the links holding, but no test runs it); the claude-plugins run that the entry measured (19 of 20 by-hand items); links with percent-encoded names, which the resolver reads as written.
