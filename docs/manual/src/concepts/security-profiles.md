# Security Profiles


codescout now supports a `profile` field in the `[security]` section of
`.codescout/project.toml`. The profile controls how strictly path validation
and shell command safety checks are enforced.

## Profiles

### `default` (standard sandbox)

This is the profile used when no `profile` key is present.

- **Read deny-list active** — credential paths (`~/.ssh/`, `~/.aws/`, `/etc/shadow`,
  etc.) are blocked for the file tools (`read_file`, `edit_file` and `create_file` were
  probed). `run_command` is not bound by the deny list: see
  [Built-in Read Deny List](security.md#built-in-read-deny-list).
- **Writes restricted** to the project root and the system temp directory.
  Additional directories can be added via `extra_write_roots`.
- **Dangerous shell commands** (e.g. `rm -rf`, `dd`, `mkfs`) and shell access to source
  files (`cat`, `sed`, `awk` on code) require `acknowledge_risk: true` in `run_command`
  when `CODESCOUT_GUARDS=strict`. In that mode `run_command` also refuses an unbounded
  pipe whose capture cannot be spliced in (`IL3 violation`); `acknowledge_risk` does not
  lift that one, so run the command bare. With the variable unset, or set to `permissive`,
  all three gates are skipped. Patterns listed in `security.shell_dangerous_patterns`, the
  commit-message backtick gate, the door shell-expansion gate and the `pgrep -f` wait-loop gate apply in both modes. Any
  other value of `CODESCOUT_GUARDS` means `strict`.

### `root` (unrestricted)

For system-administration projects that legitimately need full filesystem access.

- **No read deny-list** — any path readable by the OS user can be read.
- **Writes allowed anywhere** the OS user has permission.
- **Dangerous command check bypassed** — `run_command` executes without a
  speed bump.

Source-file shell access guidance (prefer `read_file`/`symbols` over `cat`) does
not depend on the profile: under `CODESCOUT_GUARDS=strict` it applies in both,
and in the default mode it is off. It improves tool output quality, not security.

## Configuration

Add a `[security]` section to `.codescout/project.toml`:

```toml
[security]
profile = "root"
```

The default value is `"default"` — omitting the field is equivalent to
`profile = "default"`.

## When to use `root` mode

Only switch to `root` if your project genuinely needs it:

- System administration scripts that read `/etc`, `/var`, or write outside the
  project tree.
- Dotfile managers, backup tools, or package managers where restricting paths
  would prevent the tool from functioning.

For regular application development, keep `profile = "default"`. The sandbox
prevents accidental reads of SSH keys or credential files, and under
`CODESCOUT_GUARDS=strict` catches destructive shell commands before they run.

## Limitations

- The profile is per-project, not per-tool. There is no way to lift the sandbox
  for a single tool call.
- `profile = "root"` does not bypass OS-level permissions — codescout can still
  only access paths the running user is allowed to read or write.
