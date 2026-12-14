**If the wake says the server has ended, do not read `@bg_N`.** Handle numbers restart at
`@bg_00000001` in every server, so the handle may now name a different job. The old job's record
stays `running` for good, because only its server could finalise it. The job itself may still run:
the wake gives its pid. Check that pid, not the handle.

