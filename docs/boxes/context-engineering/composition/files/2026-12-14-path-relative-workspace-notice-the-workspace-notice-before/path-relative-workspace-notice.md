That is a claim about relativization, not a property of the channel. One
other mechanism does write there: a live workspace notice is prepended
into `stdout`, so the warning sits in the
field that is actually read. `stdout` is therefore the command's own
bytes, optionally preceded by a `⚠ …` advisory and a blank line — so do
not hash, diff, or positionally parse it without allowing for that.

