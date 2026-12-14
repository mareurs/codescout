- **A pipe into a trimmer.** A foreground pipe that ends in a terminal filter
  (`cargo test 2>&1 | grep FAILED`) returns the filtered result plus an `unfiltered_output`
  handle to the first command's stdout. Under `CODESCOUT_GUARDS=strict` a pipe the capture
  cannot serve is refused, and so is every pipe under `run_in_background`: run the command
  bare and grep its buffer.
