Relativization applies only to a fixed allowlist of path-valued JSON fields — a
key outside that allowlist keeps its absolute path by design (verbose,
never corrupt; do not assume every path-looking field in a response is
relative). It never touches file content, shell output, prose, or error
text — all byte-faithful. Root-valued fields (`cwd`,
`git_root`, `new_root`, `old_root`, `project_root`, `repo_root`, `root`)
stay absolute — they are the anchor the rest resolve against. This is a
display-time transform, not a change to what's on disk.

