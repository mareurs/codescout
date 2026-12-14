Query the buffer instead of re-running the tool:

```
grep PATTERN @cmd_abc                             # search the buffer
read_file("@tool_xyz", json_path="$.rows[*].id")  # that field from EVERY row
```

