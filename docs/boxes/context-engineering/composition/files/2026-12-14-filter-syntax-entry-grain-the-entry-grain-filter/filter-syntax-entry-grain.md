**Entry grain.** `doc(action="get", entry_filter=…)` applies the same AST in memory to one
document's entries. There `contains` ignores case, and a field no entry has is not an error
but a `filter_warnings.unknown_fields` list, so an empty result can be a misspelt field.

---

