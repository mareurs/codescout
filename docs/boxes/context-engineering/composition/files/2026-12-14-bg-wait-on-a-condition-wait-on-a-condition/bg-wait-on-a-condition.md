- **On a condition:** `run_command("timeout 600 sh -c 'until <test>; do sleep 5; done'",
  run_in_background=true)`. `exited 0` means the test passed. `exited 124` means 600 s ran out.
  Run the test once by hand first, on real output, so it can match.

