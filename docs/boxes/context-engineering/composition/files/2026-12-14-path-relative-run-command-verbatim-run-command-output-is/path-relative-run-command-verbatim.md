To compare a path, read the value straight from the
response — an allowlisted path field is relative, a root field absolute,
and content is verbatim. **Relativization never rewrites `run_command`
output**, so a path literal in shell output survives byte for byte.

