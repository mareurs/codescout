To move a whole `PREFIX-N` namespace, `doc(action="rekey_prefix", id=…, from="T", to="SRI")`
rewrites the ledger's file (the defining headings, the in-body citations, `entry_prefix` and the
`entry_high_water_<PREFIX>` mark) and the sidecar the ledger declares (the `params_schema` id
pattern and the `prompt`). It is a dry run until `force=true`. It refuses while another document
cites an entry of the old prefix (`[[key:T-3]]`), naming that document: repoint that text first.

---

