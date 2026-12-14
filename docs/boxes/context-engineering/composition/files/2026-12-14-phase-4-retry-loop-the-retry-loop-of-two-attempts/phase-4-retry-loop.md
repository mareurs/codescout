If the matrix has any MISSING cells, run the **retry loop** (max 2 attempts):

```
attempt = 0
while attempt < 2 and matrix has MISSING:
    failed_projects = projects with at least one MISSING cell
    re-dispatch ONE subagent per failed project with prompt:

        "Re-onboarding: {project_id}.
         Previous run was incomplete. You wrote: {present_topics}.
         Missing: {missing_topics}.
         Constraints:
           - Do NOT re-read sibling projects.
           - Do NOT rewrite topics already present.
           - For empty-stub eligible topics with nothing to say, write the
             stub exactly:
             {paste EMPTY_STUB block from memory-templates.md}
         End with: MANIFEST: {missing_topics}"

    wait for all subagents to return
    re-read missing cells
    attempt += 1
```

