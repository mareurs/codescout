## Background jobs: wake at a time or on a condition

A wake needs a job, so a wait is a job. Do not wait in a loop inside a script: the loop holds the
turn until its own deadline, and an exit test that never matches costs that whole deadline
(measured: 180 s lost to one status string that the test did not match). End the turn instead.

