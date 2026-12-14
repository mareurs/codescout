## Per-call workspace pinning

Pass `workspace=<absolute path>` on a call to resolve it against that root, whatever the
active project is. Concurrent pins never collide. Prefer it over `activate` for parallel
multi-workspace work: re-activating moves the root under a peer.

