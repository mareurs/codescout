`doc(action="link")` also writes the line `**<Label>:** [[key]]` under a closing
`## Relations` heading of the source document, the label being the rel in sentence case
(`depends_on` gives `Depends on`). The link is that line in the file, an edge of the checkout's
derived index once indexed. The result names the file by `key` and
`rel_path`, and a skipped line returns `text_twin: "skipped: <reason>"`.
The same link twice leaves one line. A link whose source is a ledger or a
collection index is refused with the reason, since a line there names no one subject. A link
whose rel gives no label or whose destination has no key to cite is refused too. A link to a
ledger is written. Both ends resolve over the checkout's own derived index, as an event's do.

---

