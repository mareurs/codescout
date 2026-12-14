## Unpinned concurrent use is unsupported

Concurrent callers that share the default and need different roots must pin every call; unpinned
calls race on it. The server warns the switcher (`concurrent_activation_warning`, when it
replaces a root another caller activated within 5 s) and tells the next other caller once per
move (`_workspace_notice`, naming who moved it and the pin that fixes it). Both need the
companion's caller identity, and neither prevents the race.
