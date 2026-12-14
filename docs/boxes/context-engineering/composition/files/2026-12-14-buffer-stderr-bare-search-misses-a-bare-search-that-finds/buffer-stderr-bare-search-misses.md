**A bare-handle search that finds nothing has not shown the command did not
print it** — it may have gone to stderr. That distinction matters most for a
wrapper script, which writes its own verdict to stderr while the program it
wraps writes to stdout.

