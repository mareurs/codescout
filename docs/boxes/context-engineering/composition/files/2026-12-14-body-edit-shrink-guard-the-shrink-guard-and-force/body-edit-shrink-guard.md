### The shrink guard, `force`, and `patch`'s accepted keys
<!-- serves: doc.update -->

The guard exempts files under 200 B and `append_mode` + `history_cap` artifacts, whose
trimming is meant to shrink them. Otherwise a body write that loses more than half the bytes
or lines is refused, naming which, until you pass `force=true`. `patch` takes only the keys
the schema lists; an unknown key is refused with the valid ones.

