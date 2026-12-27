# Onboarding Improvements

Three properties of `codescout onboard` that make it safe for large
projects, keep its guidance current without a refresh step, and specific to
the machine it runs on.

---

## Where the Exploration Runs

Onboarding keeps project exploration out of the main agent's context window
where the project is large.

### How it works

When `codescout onboard` runs on a project that has not been onboarded yet, it
returns the facts it gathered (languages, entry points, test directories,
index status) and one prompt:

- **One project:** `agent_prompt`. The calling agent follows it itself. It
  asks for two memories, `development-commands` and `gotchas`, and nothing
  else. They go into the memories box, `docs/boxes/memories/core/`, which the
  agent makes once you agree to the commit. Without your yes, or outside the
  root of a git repository, they go to `.codescout/memories/`.
- **A workspace of several projects:** `codescout onboard` prints the dispatch
  steps and writes one prompt file per project
  (`.codescout/tmp/onboarding-project-<id>.md`) plus one synthesis file
  (`.codescout/tmp/onboarding-workspace-synthesis.md`) carrying the
  system-prompt draft and gathered workspace data. Each project is explored in
  isolation (in parallel via subagents when the client supports them, or
  sequentially otherwise), writing 3 per-project memories; synthesis then files
  the 5 workspace memories in `docs/boxes/memories/core/` and generates
  `.codescout/system-prompt.md`.

```
Agent runs codescout onboard
  -> single project: receives gathered facts + agent_prompt, writes development-commands and gotchas
  -> workspace: explores per-project prompt files, then follows synthesis file
  -> main agent continues
```

### Fast path

If the project is already onboarded, `codescout onboard` prints one line that
points at the project map in the instructions. The map names the memories
that matter; the line names the command that lists them all: `codescout box
memories`, or `memory(action="list")` for a project that keeps topics. The command takes one
optional flag, `--repo-name`, and no `--force`: a project is onboarded once.

---

## A Project Map That Needs No Refresh

The instructions an agent receives at session start carry a generated
**project map**: the boxes and the memories of the project, rendered from
the repository. It has a row
for bugs, decisions and frictions, and one row that counts the other
collections and names the largest of them when they fit. Nothing
stored in `.codescout/project.toml` ages, so no version counter, no
regenerated system prompt and no `refresh_prompt` parameter exist.

### Why it exists

When codescout's tool API changes (renames, new tools, removed parameters),
a stored prompt would name the old tools. A map rendered from the current
state of the repository cannot drift from it.

### What onboarding leaves behind

Onboarding writes the two memories above and, when `.gitignore` lacks them,
adds the derived-index and lock lines. It reports that edit and does not
commit it: the agent does, after your yes. The memories box and the root ledger
both need that committed line.

When the map does not fit the persistent channel, it arrives whole in the first
tool response, and the note that trims the instructions names it.

---

## Hardware-Aware Model Selection

Onboarding picks the starting value for `[embeddings]` from the machine it runs
on. It writes the recommended option into `.codescout/project.toml` only when
that option needs no URL and no key; otherwise the built-in default stays and
the response names the line to set. The full ranked list — every option, with
the reason it was ranked where it was — travels only in the workspace synthesis
file (`onboarding-workspace-synthesis.md`) under **Model options**.

### What each probe is evidence for

| Probe | Ranks | Why |
|---|---|---|
| `gpu` | the **Ollama** entry, never a `local:` one | The local ONNX path is CPU-only in every shipped build — `codescout-embed` selects `ort`'s CPU backend and registers no execution provider. A GPU accelerates what Ollama serves and does nothing for `local:`. |
| `ram_gb`, `cpu_cores` | which local model leads | Local embedding is CPU-bound and runs over the whole repo at index time, so a ~300 MB code model is a real cost on a small host, not a preference. |
| `ollama_available` | whether the Ollama entry exists at all | A TCP probe of `$OLLAMA_HOST`. |

The local crossover is **16 GB RAM and 8 cores**: at or above both,
`local:JinaEmbeddingsV2BaseCode` leads (768d, 8192-token context,
code-specialized); below either, `local:AllMiniLML6V2Q` leads (384d, 22 MB).

### Compiled features are part of the ranking

A binary built without `local-embed` cannot load a `local:` model — it answers
`Local embedding requires the 'local-embed' feature`. The ranking reads its own
feature set, so such a build never recommends one: it leads with Ollama if a
server is reachable, and otherwise with the external-server option. A build with
neither `local-embed` nor `remote-embed` says so in the option's `reason` rather
than recommending something that cannot run.

### Reading an option

Each entry carries a `target` naming which field to set:

```json
{"target": "model",  "model": "local:AllMiniLML6V2Q"}
{"target": "server", "url": "http://localhost:11434/v1", "model": "nomic-embed-text"}
```

`available: false` means the option needs something first — a key, a url, or a
rebuild. It is why the OpenAI entry is never marked available: no key is probed
for.

> The `openai:` entry exists so the API-key path is *offered* at onboarding
> rather than only documented. See
> [Embedding Backends](../configuration/embedding-backends.md) § Authentication.
