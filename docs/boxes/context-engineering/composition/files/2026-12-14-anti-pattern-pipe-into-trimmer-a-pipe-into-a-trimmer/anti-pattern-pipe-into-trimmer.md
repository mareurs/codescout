- **A pipe into a trimmer.** A pipe that ends in a terminal filter
  (`cargo test 2>&1 | grep FAILED`) returns the filtered result plus an `unfiltered_output`
  handle to the first command's stdout; under `run_in_background` the job names that handle
  when it ends. Under `CODESCOUT_GUARDS=strict` a pipe the capture cannot serve is refused:
  run the command bare and grep its buffer.
