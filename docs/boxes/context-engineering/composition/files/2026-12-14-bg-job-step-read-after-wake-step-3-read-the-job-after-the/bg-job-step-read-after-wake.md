3. **After the wake, read the job:** `run_command("tail -50 @bg_N")`. That response carries the
   job's state and its output. The exit code in the wake is the last command's. For `cargo test | tail`
   that is `tail`'s `0`, even when cargo failed, so start the job without the pipe and search its
   buffer with `grep`.

