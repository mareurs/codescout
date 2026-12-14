### Reading the stderr of a buffered command: the `.err` suffix

A `@cmd_*` handle holds **both streams**, and the bare handle answers from
**stdout only**. Append `.err` to read the stderr instead:

```
grep "error" @cmd_abc.err                  # search the stderr
read_file("@cmd_abc.err")                  # read it
run_command("tail -20 @cmd_abc.err")       # slice it
```

