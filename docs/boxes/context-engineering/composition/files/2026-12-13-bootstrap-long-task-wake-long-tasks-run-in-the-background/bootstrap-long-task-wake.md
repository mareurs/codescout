- Long task: use `run_in_background=true`, end your turn, and the companion hook wakes you. Do not
  poll. To wait N minutes, start `sleep <N*60>` that way. Subagents get no wake.
