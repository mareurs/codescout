Line numbers are per-stream: `@cmd_abc` numbers stdout, `@cmd_abc.err` numbers
stderr, so a slice of one is never an offset into the other.

