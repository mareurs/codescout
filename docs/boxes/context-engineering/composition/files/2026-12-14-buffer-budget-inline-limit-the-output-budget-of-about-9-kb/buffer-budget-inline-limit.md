## Output budgets
<!-- serves: run_command, grep, read_file, tree, search_by_description, symbols, references -->

Results over the inline budget (about 9 KB; tokens are estimated as bytes / 4) are stored in a
server-side `@tool_*` buffer, and the response shrinks to `{output_id, summary, hint, …}`
with a summary of about 2 KB (for a shell read of source: its first page).

