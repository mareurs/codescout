## Background jobs: start, end the turn, read after the wake

`run_command(..., run_in_background=true)` returns at once with `output_id` (`@bg_N`), a `record`
path and a `hint`. The job's outcome is not in that response. Do not poll with sleeps or repeated
status calls.

