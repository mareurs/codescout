- **A big result round-tripped into an argument.** Every read of a result over ~9 KB buffers,
  so write it to a file and pass the path where the tool takes a file parameter, instead of
  the content.
