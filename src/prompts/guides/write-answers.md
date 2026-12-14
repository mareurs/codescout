<!-- @seg write-answer-fields -->
# What a write answer says

`lines` names the lines the write changed, in the file as it is now (`"313-372"`; at most 10, then `"+N more"`). A removal names the line at the seam. `checked` names the checks that ran and passed: `syntax` (the language has a parser, the file parses after the write), `symbols` (no symbol was lost). Use `lines` for the next edit instead of reading the file again. An empty `checked` means only that the bytes were written: read the file if the result matters.
