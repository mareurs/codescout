"""The `bash` gate of contrib/pi/codescout-mode.ts, driven through its `tool_call` handler.

Node 23.6 and later runs a TypeScript file as it is; without such a node the test is skipped.
"""

import json
import pathlib
import re
import shutil
import subprocess
import unittest

MODE = pathlib.Path(__file__).resolve().parent.parent / "contrib" / "pi" / "codescout-mode.ts"

DRIVER = """
const [url, commands] = process.argv.slice(1);
const handlers = {};
const pi = { getAllTools: () => [{ name: "codescout_read_file" }], on: (name, fn) => { handlers[name] = fn; } };
(await import(url)).default(pi);
const blocked = [];
for (const command of JSON.parse(commands)) {
  const verdict = await handlers.tool_call({ toolName: "bash", input: { command } });
  blocked.push(verdict?.block === true);
}
console.log(JSON.stringify(blocked));
"""


def node():
    path = shutil.which("node")
    if path is None:
        return None
    version = subprocess.run([path, "--version"], capture_output=True, encoding="utf-8").stdout
    found = re.match(r"v(\d+)\.(\d+)", version)
    return path if found and tuple(map(int, found.groups())) >= (23, 6) else None


@unittest.skipUnless(node(), "needs node >= 23.6")
class PiBashGate(unittest.TestCase):
    def blocked(self, commands):
        run = subprocess.run(
            [node(), "--input-type=module", "-e", DRIVER, MODE.as_uri(), json.dumps(commands)],
            capture_output=True, encoding="utf-8", timeout=60)
        self.assertEqual(run.returncode, 0, run.stderr)
        return dict(zip(commands, json.loads(run.stdout)))

    # mutation: compare the first word of the segment, not the command behind its prefix.
    def test_a_recursive_grep_is_blocked_behind_an_assignment_or_a_wrapper(self):
        commands = ["grep -rn x .", "LC_ALL=C grep -rn x .", "env grep -r x .", "env LC_ALL=C grep -R x .",
                    "timeout 5 grep -r x .", "nice -n 10 grep --recursive x .", "ls | LC_ALL=C grep -r x ."]
        self.assertEqual(self.blocked(commands), dict.fromkeys(commands, True))

    def test_a_command_that_is_not_a_recursive_grep_passes(self):
        commands = ["grep x f", "LC_ALL=C grep x f", "env", "FOO=1", "LC_ALL=C ls -r", "echo grep -r x"]
        self.assertEqual(self.blocked(commands), dict.fromkeys(commands, False))


if __name__ == "__main__":
    unittest.main()
