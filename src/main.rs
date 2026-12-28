use anyhow::{Context, Result};
use clap::{CommandFactory, Parser, Subcommand};

#[cfg(unix)]
#[global_allocator]
static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

#[derive(Parser)]
#[command(
    name = "codescout",
    version,
    about = "High-performance coding agent MCP server"
)]
struct Cli {
    /// Client label recorded in `tool_calls.client_name` for CLI door calls (`box`, `call`, `doc`,
    /// `py`; place before `<key>` on `box` and before `<script>` on `py`; overrides `CODESCOUT_CLIENT`).
    #[arg(
        long,
        value_name = "NAME",
        value_parser = codescout::cli::parse_door_client
    )]
    client: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Start the MCP server
    Start {
        /// Project root path to activate on startup
        #[arg(short, long)]
        project: Option<std::path::PathBuf>,

        /// Transport mode
        #[arg(long, default_value = "stdio", value_parser = ["stdio", "http"])]
        transport: String,

        /// Listen address (HTTP transport only)
        #[arg(long, default_value = "127.0.0.1")]
        host: String,

        /// Listen port (HTTP transport only)
        #[arg(long, default_value_t = 8090)]
        port: u16,

        /// Bearer token for HTTP transport authentication.
        /// If not provided when using HTTP transport, a token is auto-generated.
        #[arg(long)]
        auth_token: Option<String>,

        /// Enable debug mode: verbose logging + detailed usage recording.
        /// Subsumes the former --diagnostic flag.
        #[arg(long)]
        debug: bool,

        /// Expose only this MCP tool. Repeat to select more than one.
        #[arg(long = "only-tool", conflicts_with = "exclude_tools")]
        only_tools: Vec<String>,

        /// Omit this MCP tool. Repeat to omit more than one.
        #[arg(long = "exclude-tool", conflicts_with = "only_tools")]
        exclude_tools: Vec<String>,

        /// Lock the server to the `-p / --project` root: refuse startup without `-p`, refuse
        /// `workspace(activate)` to other roots, pin workspace args, and filter out-of-root hits.
        #[arg(long)]
        locked_project: bool,

        /// Expose only read-only tools in `tools/list` and refuse write/exec tool calls.
        #[arg(long)]
        read_only: bool,

        /// Deprecated alias for --debug.
        #[arg(long, hide = true)]
        diagnostic: bool,

        /// Given by the launcher to the server that it runs: the pid of the client.
        #[arg(long, value_name = "PID", hide = true)]
        launched_by: Option<u32>,

        /// Given by the launcher to a server that takes the place of another one: the time, in
        /// Unix seconds.
        #[arg(long, value_name = "SECONDS", hide = true)]
        swapped_at: Option<i64>,
    },

    /// Print the tree-sitter symbol outline of a source file
    Symbols(codescout::cli::symbols::SymbolsArgs),

    /// Index the current project for semantic search
    Index {
        /// Project root path (defaults to CWD)
        #[arg(short, long)]
        project: Option<std::path::PathBuf>,

        /// Force full reindex (skip incremental)
        #[arg(long, conflicts_with_all = ["status", "verify"])]
        force: bool,

        /// Print the index status as JSON (chunk count, freshness) instead of building
        #[arg(long, conflicts_with = "verify")]
        status: bool,

        /// Print the index verification as JSON (stored chunks against the files on disk) instead of building
        #[arg(long)]
        verify: bool,

        /// Index a broad or oversized root without asking
        #[arg(short = 'y', long, conflicts_with_all = ["status", "verify"])]
        yes: bool,
    },

    /// Onboard the project: print the instructions to follow, or set the repo name
    Onboard(codescout::cli::onboard::OnboardArgs),

    /// Launch the project dashboard web UI
    #[cfg(feature = "dashboard")]
    Dashboard {
        /// Project root path (defaults to CWD)
        #[arg(short, long)]
        project: Option<std::path::PathBuf>,

        /// Listen address
        #[arg(long, default_value = "127.0.0.1")]
        host: String,

        /// Listen port
        #[arg(long, default_value_t = 8099)]
        port: u16,

        /// Don't auto-open the browser
        #[arg(long)]
        no_open: bool,
    },

    /// Run the LSP multiplexer (internal — spawned automatically by codescout)
    #[cfg(unix)]
    #[command(hide = true)]
    Mux {
        /// Path to the Unix socket to listen on
        #[arg(long)]
        socket: std::path::PathBuf,

        /// Path to the lock file for ownership
        #[arg(long)]
        lock: std::path::PathBuf,

        /// Working directory for the LSP server (workspace root)
        #[arg(long)]
        cwd: std::path::PathBuf,

        /// Seconds to wait with 0 clients before shutting down
        #[arg(long, default_value_t = 300)]
        idle_timeout: u64,

        /// Environment variables to set on the LSP server process. Repeat
        /// flag per variable. Format: `KEY=VAL`.
        #[arg(long = "env", value_parser = parse_env_kv)]
        server_env: Vec<(String, String)>,

        /// LSP server command and arguments (after --)
        #[arg(last = true, required = true)]
        server_cmd: Vec<String>,
    },

    /// Serve this workspace's read tools to peer codescout instances over a Unix socket.
    #[cfg(unix)]
    #[command(hide = true)]
    PeerServe {
        /// Path to the Unix socket to listen on. Defaults to the per-user
        /// derived socket for `--workspace` (codescout-peer-<hash>.sock) when omitted.
        #[arg(long)]
        socket: Option<std::path::PathBuf>,
        /// Workspace root to serve
        #[arg(long)]
        workspace: std::path::PathBuf,
        /// Serve read-only (Phase 1 is read-only regardless; flag reserved)
        #[arg(long, default_value_t = true)]
        read_only: bool,
        /// Idle timeout in seconds (reserved; not yet enforced)
        #[arg(long, default_value_t = 300)]
        idle_timeout: u64,
    },

    /// Import legacy SQLite memories or re-embed existing memories.
    /// SQLite dimension changes require rebuild-memory-vectors instead.
    MigrateMemories {
        /// Project root path (defaults to CWD).
        #[arg(short, long)]
        project: Option<std::path::PathBuf>,
        /// Explicit legacy database, default <project>/.codescout/embeddings/project.db.
        #[arg(long)]
        db_path: Option<std::path::PathBuf>,
        /// Read/count without writing.
        #[arg(long)]
        dry_run: bool,
        /// Re-embed stored memories and import missing disk memories.
        /// Failed rows retain their old state; inspect skipped. This mode uses
        /// ordinary store upserts and cannot rebuild a SQLite vector table at a
        /// different dimension. Use rebuild-memory-vectors for that repair.
        #[arg(long, conflicts_with = "db_path")]
        in_place: bool,
    },
    /// Rebuild all vectors in one existing SQLite memory database, preserving records.
    /// Stop writers and use a coherent copy first. Requires a fresh rollback backup.
    RebuildMemoryVectors {
        /// Existing *.memories.db file; never resolved from the current profile.
        #[arg(long)]
        db: std::path::PathBuf,
        /// Explicit offline local-dir:<snapshot> model matching the future query profile.
        #[arg(long)]
        model: String,
        /// Required output width, checked against every generated vector.
        #[arg(long)]
        dimensions: usize,
        /// Fresh backup destination. An existing file is never overwritten.
        #[arg(long)]
        backup: std::path::PathBuf,
        /// Validate/count read-only, without loading a model or making a backup.
        #[arg(long)]
        dry_run: bool,
    },

    /// Print the codescout git SHA, full SHA, and dirty status baked into this
    /// binary at build time. JSON output for use by the bench harness.
    Version,
    /// Control local stock-Codex observations (capture is opt-in per checkout).
    Observations {
        #[command(subcommand)]
        verb: codescout::cli::observations::Verb,
    },

    /// Search the typed text of past agent sessions by meaning (sync extracts and indexes it first)
    Transcripts {
        #[command(subcommand)]
        verb: codescout::cli::transcripts::Verb,
    },

    /// Read and mutate artifacts (find, get, graph, state-at, create, event,
    /// augment, refresh, …).
    Doc {
        // Boxed: `Verb` folds 11 subcommands (find/get/graph/state-at/create/
        // update/move/link/event/augment/refresh) into one enum, so it is now
        // the largest variant in `Commands` by a wide margin — clippy's
        // large_enum_variant fired at 344 bytes after Task 11's collapse
        // merged four smaller CLI enums into this one. Boxing keeps the enum
        // size down to whatever the next-largest variant needs instead of
        // sizing every `Commands` match on this one branch's payload.
        #[command(subcommand)]
        verb: Box<codescout::cli::doc::Verb>,
    },

    /// Audit markdown files for stale code references (file paths, symbols,
    /// line refs, link targets, module paths). Surfaces broken references
    /// against the current filesystem + LSP symbol index. Used by CI gates
    /// against `master`/PR docs to catch drift.
    AuditDocRefs(codescout::cli::audit_doc_refs::AuditArgs),

    /// Check that no markdown document's key (its lowercase filename stem) is invalid or
    /// shared, in the staged index (`--staged`: only the problems the staged changes add
    /// relative to HEAD) or in the whole index. Reads git only; needs no catalog. Exits 0
    /// when clean, 1 on problems, 2 and prints `NOT CHECKED — <reason>` when it cannot ask.
    KeyGate(codescout::cli::key_gate::KeyGateArgs),

    /// Show, set or re-hash the anchors of a spec or plan under `docs/superpowers/specs` or
    /// `plans`: the code symbols it rests on, each with the hash of its text. With no flag it
    /// prints each anchor as `fresh`, `changed` or `gone`. `--anchor <target>` replaces the list
    /// and hashes every target. `--drop <target>` removes a held target and preserves other hashes.
    /// `--reaffirm` re-hashes the held targets. It commits nothing and prints the commit line.
    /// Exits 0 when done, 2 and prints `NOT DONE — <reason>` when it is not.
    Anchors(codescout::cli::anchors::AnchorsArgs),

    /// Warn when the staged commit removes, moves or renames code that a live spec or plan under
    /// `docs/superpowers/specs` or `plans` is anchored at (see `codescout anchors`). Reads git
    /// only (`--staged` is required) and never refuses a commit. Exits 0 with no warning, 1 with
    /// warnings on stdout, 2 and prints `NOT CHECKED — <reason>` when it cannot ask.
    AnchorGate(codescout::cli::anchor_gate::AnchorGateArgs),

    /// Read-only: print the live hot entries of one lifecycle collection (the open ones, and the
    /// blocked or deferred ones whose revisit date has passed). Exits 0 when it printed the view;
    /// exits 2 and prints `NOT SHOWN — <reason>` when it could not. Exit 2 with EMPTY stdout is
    /// an argument error (for example a binary that lacks this command): treat any non-zero exit
    /// as "not shown", and read a reason only when stdout starts with `NOT SHOWN — ` (text) or
    /// parses as an object with `"shown": false` (`--json`). Used by session-start hooks.
    HotView(codescout::cli::hot_view::HotViewArgs),

    /// Read-only: print one public guide, the text `get_guide(<topic>)` serves, such as
    /// `codescout guide context-miner`. Exits 0 when it printed the guide; exits 2 and prints
    /// `NOT SHOWN — <reason>` when it could not (an unknown or non-public topic). Exit 2 with
    /// EMPTY stdout is an argument error (for example a binary that lacks this command): treat
    /// any non-zero exit as "not shown", and read a reason only when stdout starts with
    /// `NOT SHOWN — `. Used by hooks.
    Guide(codescout::cli::guide::GuideArgs),

    /// Open a box: the repository's root box, or the box of one collection. A view starts with the
    /// core line of the verbs every box has (the card, at the first call of a Claude Code session),
    /// then what the box declares, its own verbs (`docs/boxes/<box>/<collection>/scripts/<verb>.py`, a box's in `docs/boxes/<box>/scripts/`, listed from the file names and the first docstring line), the hot view and the readme. The root view is
    /// short and routes: the head of the index, the hot view of the root ledger `runtime/runtime`, one line
    /// per box, the box candidates, the root verbs, the templates and one line of state. It is
    /// capped at 4,000 bytes besides the core card, and `codescout box --json` is the full view.
    /// Exit 0 shown; exit 2 with a `NOT SHOWN — <reason>` line (or `NOT DONE — <reason>`) not.
    ///
    /// Without a key, `codescout box <verb> [args]` acts on the root ledger `runtime/runtime` for a core
    /// verb (`add`, `list`, `show`, `now`, `close`, `edit`, `find`, `check`); `codescout box runtime/runtime
    /// <verb>` is the same ledger as a normal box. The key-less `find` searches every live box, and
    /// the key-less `check` also reports the box candidates. A root script
    /// `docs/boxes/scripts/<verb>.py` runs as `codescout box <verb>` as a root verb (no ledger
    /// needed, nothing is committed); `codescout box runtime/runtime <verb>` runs it as a verb of the root
    /// ledger, which commits the entries it creates. Flags of `box` itself (`--project`, `--json`,
    /// `--help`) go before the verb.
    ///
    /// `codescout box <key> <verb> [args]`, where `<key>` is a collection's address
    /// `<box>/<collection>` (`<collection>` may be `<group>/…/<name>`; a group is read as a box of its collections) or its bare name when one box holds it: the binary answers the sixteen core verbs itself, in
    /// every box, with no Python: `add`, `check`, `close`, `decisions`, `edit`, `end`, `find`,
    /// `graph`, `help`, `list`, `now`, `promote`, `reaffirm`, `show`, `supersede` and `timeline`, except that
    /// `check` then runs the `check.py` of the collection's `scripts/` folder (or the root's) when it has one. A script named after one of the
    /// other fifteen
    /// (`add.py`, `close.py`, ...) never runs. `add` files one entry through the `doc` door and
    /// prints its key, and commits it when the readme says `commit: new-entries`; `now`, `edit`,
    /// `close`, `supersede` and `reaffirm` change entries, commit nothing and print the one
    /// `git commit` line to run. In a box whose readme says `commit: batched`, all of these
    /// record the write instead and print `pending: committed at the end of the turn`;
    /// `codescout box flush` commits it. `decisions`, `timeline` and `graph` also run with no key, over every box.
    /// A box write in a linked git worktree writes the worktree's own files.
    /// `codescout box help` prints the card; `codescout box <key> help check` adds the first
    /// docstring line of `check.py`. A verb that is not a core verb runs the script
    /// `docs/boxes/<box>/<collection>/scripts/<verb>.py` through `codescout py`; its exit code passes through,
    /// 70 is the runner's failure. `codescout box <key> check` prints the findings, then runs
    /// `check.py` (exit 1 findings). A script verb's new files are committed when the readme says
    /// `commit: new-entries`; `git config codescout.boxCommit false` forbids it in a checkout. No box
    /// write is committed on a spent branch (each of its code commits has a twin on the branch
    /// `codescout box target` names): the file stays in the working tree. Exit 1 when the commit
    /// step failed or was refused.
    ///
    /// `codescout box new` lists the templates (built in, or a folder `.codescout/box/templates/<name>/`
    /// of the repository); `codescout box new <template> <box>/<collection> --title "<title>"` makes
    /// the collection, and the box readme when the box has none, and prints the commit line (a
    /// bare `<name>` is the collection in the template's default box, or the box and the collection
    /// both when the template names none); `<template>` is a name, or the path of a
    /// template folder (`./recon`), and a name that no template has is read as the folder
    /// `./<name>` when it holds `readme.md`. `box new` copies the `scripts/` folder of the template into
    /// `docs/boxes/<box>/<collection>/scripts/`. `codescout box new -h` prints its
    /// usage.
    ///
    /// `codescout box flush [--session <id>] [--json]` commits the entries this session wrote in
    /// batched boxes (`commit: batched`), in one commit, and the entries of sessions that are gone.
    /// The session is `CLAUDE_CODE_SESSION_ID`; `--session` must name the same id. Exit 0 flush
    /// ran (stuck paths are printed, not errors); 1 the commit step failed or a commit stands; 2 `NOT DONE`.
    ///
    /// `codescout box changes [--since YYYY-MM-DD] [--json]` lists the entries added, edited, moved
    /// to another status or removed since this session last ran it: key, kind, status and title,
    /// in about 4,000 bytes (the rest waits for the next call).
    /// `codescout box help changes` prints its usage.
    ///
    /// `codescout box target [--json]` names the branch finished work merges into: the `target` of
    /// table `[branch]` in `.codescout/box/roles.toml`, else the branch `origin/HEAD` names, else none.
    ///
    /// `codescout box relayout [--to <ref>] [--apply] [--json]` replays on this branch the moves of
    /// `docs/boxes/moves.toml` at `<ref>` (default: the target branch), so the branch merges into it.
    /// `codescout box merge-entry <base> <ours> <theirs> [<path>]` is a git merge driver for box
    /// entries. `codescout box help relayout` and `codescout box help merge-entry` print their usage.
    ///
    /// `codescout box migrate [--mapping <file>] [--apply] [--json]` moves the old tracker layout
    /// `docs/trackers/<lifecycle>/<key>/` to `docs/boxes/<box>/<key>/` and rewrites its citations.
    /// Without `--apply` it is a dry run that writes nothing; `--apply` commits nothing and prints
    /// the commit line. `codescout box help migrate` prints its usage.
    ///
    /// A verb runs with your full rights. A permission rule that allows every `codescout box` call
    /// allows every script in the repository.
    #[command(name = "box")]
    Box(codescout::cli::boxes::BoxArgs),

    /// Run one MCP tool's own `call` from a shell or a script. Callable tools: `doc` (every `doc`
    /// action), `librarian` and `search_by_description` (semantic search of the code index). The
    /// input is the MCP tool's argument object, for example
    /// `codescout call doc '{"action":"find","kind":"spec"}'`. Give it as a JSON object, as
    /// `@<file>` to read it from a file, or as `-` to read it from stdin. Output is one JSON
    /// value on stdout: exit 0 and the tool's result, or exit 1 and
    /// `{"ok":false,"error":…}` (with `"hint"` when the error carries one). A write takes the
    /// project write lock, as the MCP server does. A `workspace` key in the input is refused:
    /// `--project <dir>` names the project (default: the current directory). `--schema` prints
    /// the tool's input schema and needs no project.
    Call(codescout::cli::call::CallArgs),

    /// Replay recorded greps through the concept detector, JSONL in and out (calibration).
    #[command(hide = true)]
    ConceptReplay(codescout::cli::concept_replay::ConceptReplayArgs),

    /// Incrementally sync derived vectors for one opted-in checkout (internal — spawned
    /// automatically after CLI writes).
    #[command(hide = true)]
    SyncDerivedVectors {
        /// Checkout root path to sync
        #[arg(long)]
        project: std::path::PathBuf,
    },

    /// Run a Python script in the project's own Python environment, where `from codescout import
    /// doc` calls the `doc` actions as functions (the module is embedded in this binary).
    ///
    /// Forms:
    ///
    ///   codescout py <script.py> [args...]   run a script file
    ///   codescout py - [args...]             run the script on stdin
    ///   codescout py add <package>...        install packages and record them in the manifest
    ///   codescout py sync                    rebuild the environment from the manifest
    ///   codescout py status [--json]         report on the environment
    ///   codescout py clean                   remove this project's environment
    ///
    /// A script whose file name is `add`, `sync`, `status` or `clean` is run as `./add`.
    /// `--project <dir>` names the project (default: the current directory). The environment
    /// lives outside the checkout, in `<state dir>/codescout/venvs/<key>/`: the state directory is
    /// `$XDG_STATE_HOME`, else `~/.local/state` (the local data directory on macOS and Windows),
    /// and the key is the first 16 hex digits of the SHA-256 of the project root's canonical path.
    /// The caller's `HOME` and `XDG_STATE_HOME` are trusted: if they point into a checkout, the
    /// environment is there. On unix a state directory that is a link is followed once; a link
    /// below it is refused.
    /// It is set up on first use with `uv` when it is on PATH, else `python3 -m venv` and pip;
    /// `CODESCOUT_PY_INSTALLER=uv|pip` forces the choice. `codescout py clean` removes it. A
    /// `.codescout/venv/` that an older build left in the project is never used; `status` names
    /// it, so you can delete it. `status --json` prints one object with the keys `venv` (the
    /// environment's directory), `installer`, `python`, `current` and `declared`, plus
    /// `legacy_venv` when such a directory is there and `refused` (why the environment cannot be
    /// used, so that the next run fails) when one is refused.
    ///
    /// The packages the environment holds are listed one per line in the committed
    /// `<project>/.codescout/py/requirements.txt`. The installer runs in the environment's
    /// directory, and uv with no configuration, so a `.python-version`, `uv.toml` or
    /// `pyproject.toml` in the project cannot choose the interpreter. A relative local path in the
    /// manifest (`./vendor/pkg`, `-e .`) therefore resolves in the environment's directory, not
    /// in the project, and fails.
    ///
    /// The manifest is code you run. The first run in a checkout installs what it declares, and
    /// the file is passed to the installer as `-r`, so it can name another index
    /// (`--index-url`), an editable or URL requirement, or a source package whose build runs code
    /// at install time. It cannot include files: a line with an `-r`/`--requirement` or
    /// `-c`/`--constraint` option, in any spelling pip or uv reads, is refused with exit 70 before
    /// anything is installed, because the stamp covers the manifest's own bytes only. Its lines
    /// are judged as each installer decodes them. A manifest that declares an encoding other than
    /// UTF-8, ASCII or Latin-1 is refused too, and so is one that is neither UTF-8 nor valid in
    /// the encoding it declares (pip would fall back to the locale's encoding). Put the
    /// lines an included file holds in the manifest itself. Read the manifest first in a
    /// checkout you do not trust.
    /// A built environment is marked by a stamp
    /// keyed with a per-user secret in the user cache directory (`codescout/py-stamp/key`).
    ///
    /// A script receives three environment variables, which the processes it starts inherit:
    /// `CODESCOUT_BIN` (the path of this binary), `CODESCOUT_PROJECT` (the project root) and
    /// `PYTHONPATH` (the helper directory first, then your own value). On Python 3.11 and later
    /// the interpreter runs with `-P`, which keeps the working directory and the script's own
    /// directory off `sys.path`, so a `codescout.py` or `json.py` there cannot shadow the helper
    /// or the standard library; `-P` is an option, not a variable, so a Python the script starts
    /// (a git hook, say) keeps its own directory on `sys.path`. Python 3.10 and older have no
    /// `-P`: the script runs without it, and there such a file does shadow them. It runs in your
    /// working directory with your stdin, stdout and stderr.
    ///
    /// Exit codes: the script's own code passes through; 70 is a failure of the runner itself
    /// (its message on stderr starts with `codescout py:`); 2 is a usage error.
    ///
    /// On unix, a SIGINT, SIGTERM or SIGHUP that a process sends to the runner (`kill`) while it
    /// waits for the script or for an installer step goes on to that process, a second one too,
    /// and the runner waits for it to end. A terminal's Ctrl-C already reaches the whole
    /// process group; on Linux the runner does not send it again (elsewhere it does, so the
    /// process gets it twice). A hangup's SIGHUP reaches the session leader alone, so when the
    /// runner leads its session (`sh -c`, `ssh -t host codescout py ...`) it sends that one on.
    /// When the signal ends the process, the runner prints
    /// `codescout py: stopped by signal <n>` on stderr and exits 128 + n; a script that handles
    /// the signal and exits gives its own code. A setup that such a signal reaches stops when the
    /// installer step ends, however it ends: it prints that line, exits 128 + n and writes no
    /// stamp, so the next run builds the environment again. The runner never sends SIGKILL: a
    /// process that ignores the signal runs on, and the runner waits. A signal the runner was
    /// started ignoring (`nohup`) stays ignored.
    ///
    /// This is not a sandbox: a script has your full rights.
    Py(codescout::cli::py::PyArgs),

    /// Scan each checkout's derived index for invariant violations: document keys, augmentation
    /// sidecars, statement validity, bug records and more. Read-only: to add a missing sidecar,
    /// author it by hand and commit it. Output is a JSON report with per-check violation
    /// counts. Manual cadence — run after large refactors. The report is the live list of
    /// checks; this text does not enumerate them.
    Doctor(codescout::cli::doctor::DoctorArgs),

    /// Move a flat tracker into a box collection, `docs/boxes/<box>/<collection>/`, one tracker
    /// at a time. `trackers
    /// inventory <path>...` reads the sources at `HEAD` and prints their records, sections,
    /// possible records, status values, index rows, and every file that names a source
    /// (`--json` for the full report). It writes nothing. `trackers apply <mapping>` writes the
    /// collection the mapping describes and deletes the sources; a second run with the same
    /// mapping writes nothing. `trackers check <mapping>` re-plans from `HEAD`, compares every
    /// entry with its source lines, writes nothing and takes no lock. The commands never commit:
    /// commit the result yourself. Exits 0 on success (for `check`, clean), 1 when `apply`
    /// refuses or `check` finds the migration not clean, 2 and prints one line with the reason
    /// when it cannot run (no git repository, a source that is not in `HEAD`).
    Trackers(codescout::cli::trackers::TrackersArgs),

    /// Record which build is the installed release, or tell this session's server to take it.
    Release(codescout::cli::release::ReleaseArgs),

    /// Read-only query: which active constitution rules apply to a given
    /// path. Used by codescout-companion's PreToolUse hook — not meant for
    /// interactive use. Always exits 0; prints `[]` on any internal error.
    ConstitutionCheck(codescout::cli::constitution_check::ConstitutionCheckArgs),

    /// Compile operator rules into each Claude Code profile's CLAUDE.md, or check for drift.
    OperatorRules {
        /// `compile` writes; `check` reports drift and exits 1 if any.
        #[arg(value_parser = ["compile", "check"])]
        mode: String,
        /// Ledger path. Defaults to docs/trackers/operator-rules.md.
        #[arg(long)]
        ledger: Option<std::path::PathBuf>,
        /// Overwrite unrecognized content between the BEGIN and END markers during `compile`.
        #[arg(long)]
        force: bool,
    },
}

/// Parse the command line after the one help grammar is applied: a final `help` on a leaf command
/// asks for that command's help (see `codescout::cli::help_grammar`).
fn cli_from(args: Vec<std::ffi::OsString>) -> Result<Cli, clap::Error> {
    let mut cmd = Cli::command();
    cmd.build();
    let args = codescout::cli::help_grammar::lift_door_client(&cmd, args);
    Cli::try_parse_from(codescout::cli::help_grammar::rewrite_trailing_help(
        &cmd, args,
    ))
}

// `--env` is only parsed by the cfg(unix) `Mux` subcommand; dead on Windows.
#[cfg_attr(not(unix), allow(dead_code))]
fn parse_env_kv(s: &str) -> Result<(String, String), String> {
    let (k, v) = s
        .split_once('=')
        .ok_or_else(|| format!("--env expects KEY=VAL, got {s:?}"))?;
    Ok((k.to_string(), v.to_string()))
}

/// Whether `args` invokes a detached daemon subcommand (`mux` or `peer-serve`) that expects only
/// stdin/stdout/stderr (0/1/2), accounting for the top-level `--client` option that may precede
/// the subcommand name.
#[cfg(unix)]
fn is_detached_daemon_invocation(args: &[std::ffi::OsString]) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let mut i = 1;
    while i < args.len() {
        let arg = args[i].as_os_str();
        if arg == "--client" {
            i += 2;
            continue;
        }
        if arg.as_bytes().starts_with(b"--client=") {
            i += 1;
            continue;
        }
        return arg == "mux" || arg == "peer-serve";
    }
    false
}

/// The process entry. The runtime is built here, and not by `#[tokio::main]`, so that its shutdown
/// can be bounded: the MCP server reads stdin on a blocking thread, which cannot be cancelled, and a
/// runtime that is dropped waits for it for ever while the client keeps the pipe open. After a
/// handled SIGTERM or SIGINT the server had finished its shutdown and then never exited, so a client
/// that waits for a graceful exit waited for ever (docs/trackers/codescout-usage-frictions.md U-63).
/// Two seconds is long enough for tasks that are about to finish and short enough not to be noticed.
fn main() -> Result<()> {
    // First of all: git reads the exit code of its merge driver, and an error of the steps below (1,
    // 2 or 101) would tell it that the merge ended in a conflict.
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if let Some(code) = codescout::cli::boxes::merge_driver(&args) {
        std::process::exit(code);
    }
    // Before the runtime: the launcher has one thread and starts children.
    #[cfg(unix)]
    if let Some(code) = codescout::launcher::run_if_needed(&args) {
        std::process::exit(code);
    }
    // Detached daemon subcommands (`mux`, `peer-serve`) use only stdio (0/1/2). Run
    // `close_inherited_fds_now` for these detached daemons only, before building the Tokio
    // runtime, so even a direct spawn cannot hold a caller's flocks (e.g. `with-slot.sh`'s
    // `GATE_TURN_FD` / `SLOT_FD`) for the daemon's idle timeout.
    #[cfg(unix)]
    if is_detached_daemon_invocation(&args) {
        // SAFETY: runs at process entry before the Tokio runtime, logger, or any owned
        // descriptor >= 3 is created; `mux` and `peer-serve` only expect stdin/stdout/stderr.
        unsafe {
            codescout::platform::close_inherited_fds_now();
        }
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("failed to build the tokio runtime")?;
    let result = runtime.block_on(run_main());
    // From here the time driver goes away; a thread that outlives the runtime and polls a timer
    // panics. The panic hook writes this flag into `crash.log`.
    codescout::logging::mark_shutdown_started();
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
    result
}

/// Make a print-and-exit subcommand end quietly when its reader goes away, as `git log | head -1`
/// does. The Rust runtime ignores SIGPIPE, so `println!` on a closed pipe panics; with
/// `panic = "abort"` the panic is SIGABRT and a core dump (`box recon lessons | head`).
/// Restoring the default action ends the process by SIGPIPE, with no message and no core.
///
/// Left as the runtime set it: the servers (`start`, `dashboard`, `mux`, `peer-serve`), where a
/// client that drops its socket must not kill the process, and `call` and `py`, which treat a
/// reader that went away as a success (`codescout call doc ... | head -0` exits 0) and own that
/// path in code.
#[cfg(unix)]
fn default_sigpipe_for_filters(command: &Commands) {
    let keeps_runtime_default = match command {
        Commands::Start { .. }
        | Commands::Mux { .. }
        | Commands::PeerServe { .. }
        | Commands::Call(_)
        | Commands::Py(_) => true,
        #[cfg(feature = "dashboard")]
        Commands::Dashboard { .. } => true,
        _ => false,
    };
    if !keeps_runtime_default {
        // SAFETY: `signal` with SIG_DFL installs no handler; it runs before any thread of ours
        // writes to a pipe.
        unsafe {
            libc::signal(libc::SIGPIPE, libc::SIG_DFL);
        }
    }
}

// The body of the process, run by `main` above inside its runtime.
async fn run_main() -> Result<()> {
    // Logging init happens before CLI parsing so startup errors are captured, so it reads the raw
    // arguments. `--debug` and `--diagnostic` are defined by `start` alone, and only its
    // arguments are read; another subcommand's free-form arguments (a script's, a JSON
    // document) never turn logging on. A subcommand that gains these flags is added to
    // `debug_requested`.
    let debug_mode = codescout::logging::debug_requested(&std::env::args().collect::<Vec<_>>());
    let log_state = codescout::logging::init(debug_mode);
    let _log_guards = log_state.guards;

    // Install rustls' ring crypto provider for all TLS connections (smaller
    // than aws-lc-rs). Must happen before any rustls config is built — idempotent.
    codescout::install_default_crypto_provider();

    // Load a startup dotenv (opt-in) so the MCP launcher needs no env injection.
    codescout::config::load_startup_env();

    let cli = cli_from(std::env::args_os().collect()).unwrap_or_else(|e| e.exit());
    codescout::cli::set_process_client_override(cli.client.clone());

    #[cfg(unix)]
    default_sigpipe_for_filters(&cli.command);

    match cli.command {
        Commands::Start {
            project,
            transport,
            host,
            port,
            auth_token,
            debug,
            only_tools,
            exclude_tools,
            locked_project,
            read_only,
            diagnostic,
            launched_by,
            swapped_at,
        } => {
            use codescout::server::{swap::Launched, McpToolSelection, StartSecurityOptions};

            if locked_project && project.is_none() {
                anyhow::bail!("--locked-project requires -p / --project <root>");
            }
            let selection = if !only_tools.is_empty() {
                McpToolSelection::Only(only_tools)
            } else if !exclude_tools.is_empty() {
                McpToolSelection::Exclude(exclude_tools)
            } else {
                McpToolSelection::All
            };
            let debug = debug || diagnostic;
            tracing::info!("Starting codescout MCP server (transport={})", transport);
            // Advisory, detached, fail-soft: probes the configured HTTP embedder's
            // effective per-request ceiling and logs one line. Returns at once.
            codescout::retrieval::ceiling::spawn_startup_report(
                project
                    .clone()
                    .or_else(|| std::env::current_dir().ok())
                    .as_deref(),
            );
            codescout::server::run_with_options(
                project,
                &transport,
                &host,
                port,
                auth_token,
                debug,
                log_state.instance_id,
                selection,
                StartSecurityOptions {
                    locked_project,
                    read_only,
                },
                launched_by.map(|client_pid| Launched {
                    client_pid,
                    swapped_at,
                }),
            )
            .await?;
        }
        Commands::Symbols(args) => {
            codescout::cli::symbols::run(args)?;
        }
        Commands::Index {
            project,
            force,
            status,
            verify,
            yes,
        } => {
            let root = project
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            if status {
                println!("{}", codescout::cli::index::index_status(&root).await?);
            } else if verify {
                println!("{}", codescout::cli::index::index_verify(&root).await?);
            } else {
                use std::io::IsTerminal;
                let gate = codescout::cli::index::scope_gate(
                    &root,
                    yes,
                    std::io::stdin().is_terminal(),
                    codescout::cli::index::ask_on_terminal,
                )
                .await;
                if let codescout::cli::index::ScopeGate::Refused(text) = gate {
                    eprintln!("{text}");
                    std::process::exit(2);
                }
                tracing::info!("Indexing project at {}", root.display());
                println!(
                    "{}",
                    codescout::cli::index::index_project(&root, force).await?
                );
            }
        }
        Commands::Onboard(args) => codescout::cli::onboard::run(args).await?,
        Commands::MigrateMemories {
            project,
            db_path,
            dry_run,
            in_place,
        } => {
            let root = project
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            let db_path = db_path.unwrap_or_else(|| root.join(".codescout/embeddings/project.db"));

            // Activate the project to resolve project_id + bring up the
            // semantic memory store via the same path the MCP server uses.
            let agent = codescout::agent::Agent::new(Some(root.clone())).await?;
            let project_id = agent
                .with_project(|p| Ok(p.project_id().to_string()))
                .await?;
            // Keyed as the server keys a member of a workspace; see `Commands::Index`.
            let project_id = codescout::agent::workspace_member_id(&root)
                .await
                .unwrap_or(project_id);
            // A linked worktree has its own key, the one its memory tool reads.
            let project_id = codescout::memory::checkout::checkout_keys(&root, project_id).own;
            let store = agent.semantic_memory_store().await?;

            // Build the embedder once — re-embedding happens per-row inside
            // migrate_memories. Uses the same env-driven config as the server.
            let client =
                codescout::retrieval::client::RetrievalClient::from_env(Some(&root)).await?;
            // The budget must describe the embedder actually being wrapped, so it comes
            // from `client.config` — the same config `client.embedder` was built from —
            // and NOT from `p.config.embeddings.model`, which is a second copy of the
            // same setting that can diverge from it. Feeding the wrong one would segment
            // on a budget the live backend does not have.
            let budget_chars = codescout::embed::chunk_size_for_model(&client.config.model);
            let embedder = codescout::migrate::memories::HttpMigrationEmbedder::new(
                client.embedder,
                budget_chars,
            );

            let report = if in_place {
                tracing::info!(
                    "migrate-memories --in-place: project_id={project_id} dry_run={dry_run}"
                );
                let disk = codescout::memory::MemoryStore::from_dir_readonly(
                    codescout::agent::project_memory_dir(&root).await,
                );
                let mut r = codescout::migrate::memories::reembed_memories_in_place(
                    Some(&disk),
                    store.as_ref(),
                    &embedder,
                    &project_id,
                    dry_run,
                )
                .await?;

                // The store-driven pass above cannot see a memory whose point was never
                // written — it enumerates from the store, and that is exactly the damage
                // a failed cross-embed leaves. Disk is the only side that sees them, so
                // --in-place runs both passes and finally does what its name claims:
                // every memory's vector re-derived from current config.
                // docs/issues/archive/2026-08-26-dense-embedder-slot-context-drops-large-embeds.md
                let missing = codescout::migrate::memories::embed_missing_memories(
                    &disk,
                    store.as_ref(),
                    &embedder,
                    &project_id,
                    dry_run,
                )
                .await?;
                tracing::info!(
                    "migrate-memories --in-place: {} re-derived ({} from a newer file), {} newly embedded from disk",
                    r.upserted,
                    r.refreshed,
                    missing.upserted
                );
                r.read += missing.read;
                r.upserted += missing.upserted;
                r.skipped += missing.skipped;
                r
            } else {
                tracing::info!(
                    "migrate-memories: src={} project_id={} dry_run={}",
                    db_path.display(),
                    project_id,
                    dry_run,
                );
                codescout::migrate::memories::migrate_memories(
                    &db_path,
                    store.as_ref(),
                    &embedder,
                    &project_id,
                    dry_run,
                )
                .await?
            };

            println!(
                "{}",
                serde_json::json!({
                    "read": report.read,
                    "upserted": report.upserted,
                    "skipped": report.skipped,
                    "anchors_attached": report.anchors_attached,
                    "refreshed": report.refreshed,
                    "dry_run": report.dry_run,
                    "mode": if in_place { "in-place-reembed" } else { "legacy-import" },
                    "next_step": match (report.dry_run, in_place) {
                        (true, _) => "Re-run without --dry-run to perform the upserts.".to_owned(),
                        (false, true) => "Review upserted and skipped: skipped rows retain their previous vectors. SQLite dimension changes require rebuild-memory-vectors on a coherent copy with a fresh backup.".to_owned(),
                        (false, false) => format!(
                            "Verify memory recall and resolve any skipped rows before removing the legacy database at {}.",
                            db_path.display()
                        ),
                    },
                })
            );
        }
        Commands::RebuildMemoryVectors {
            db,
            model,
            dimensions,
            backup,
            dry_run,
        } => {
            anyhow::ensure!(
                model.starts_with("local-dir:") && model.len() > "local-dir:".len(),
                "--model must be an explicit offline local-dir:<snapshot>"
            );
            use codescout::migrate::sqlite_memory_vectors::{
                rebuild_sqlite_memory_vectors, RebuildOptions,
            };
            let mut options = RebuildOptions {
                dimensions,
                backup,
                dry_run: true,
            };
            // Validate the explicitly chosen existing file before loading any model.
            let preview = rebuild_sqlite_memory_vectors(&db, None, &options).await?;
            let report = if dry_run {
                preview
            } else {
                let inner =
                    codescout_embed::create_embedder_with_config(&model, None, None).await?;
                let adapter = codescout::retrieval::embedder::CodeEmbedderAdapter::new(
                    inner,
                    Some(dimensions),
                )?;
                let embedder = codescout::migrate::memories::HttpMigrationEmbedder::new(
                    std::sync::Arc::new(adapter),
                    codescout::embed::chunk_size_for_model(&model),
                );
                options.dry_run = false;
                rebuild_sqlite_memory_vectors(&db, Some(&embedder), &options).await?
            };
            println!("{}", serde_json::to_string(&report)?);
        }
        Commands::Observations { verb } => codescout::cli::observations::run(verb)?,
        Commands::Transcripts { verb } => codescout::cli::transcripts::run(verb).await?,
        Commands::Version => {
            let info = serde_json::json!({
                "version": env!("CARGO_PKG_VERSION"),
                "git_sha": env!("CODESCOUT_GIT_SHA"),
                "git_sha_full": env!("CODESCOUT_GIT_SHA_FULL"),
                "git_dirty": env!("CODESCOUT_GIT_DIRTY") == "1",
            });
            println!("{info}");
        }
        #[cfg(feature = "dashboard")]
        Commands::Dashboard {
            project,
            host,
            port,
            no_open,
        } => {
            let root = project
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            tracing::info!("Launching dashboard for {}", root.display());
            codescout::dashboard::serve(root, host, port, !no_open).await?;
        }
        Commands::Doc { verb } => {
            codescout::cli::doc::dispatch(*verb).await?;
        }
        Commands::AuditDocRefs(args) => {
            codescout::cli::audit_doc_refs::run(args).await?;
        }
        Commands::KeyGate(args) => {
            codescout::cli::key_gate::run(args).await?;
        }
        Commands::Anchors(args) => {
            codescout::cli::anchors::run(args).await?;
        }
        Commands::AnchorGate(args) => {
            codescout::cli::anchor_gate::run(args).await?;
        }
        Commands::HotView(args) => {
            codescout::cli::hot_view::run(args).await?;
        }
        Commands::Guide(args) => {
            codescout::cli::guide::run(args)?;
        }
        Commands::Box(args) => {
            // `box` takes `--help` itself (it asks a verb's help), so the help of `box` is
            // printed here, from the `box` command with the notes on its variant.
            if args.help && args.key.is_none() && !args.json {
                let mut cmd = Cli::command();
                cmd.build();
                if let Some(box_cmd) = cmd.find_subcommand_mut("box") {
                    println!("{}", box_cmd.render_long_help());
                    return Ok(());
                }
            }
            codescout::cli::boxes::run(args).await?;
        }
        Commands::Call(args) => {
            codescout::cli::call::run(args).await?;
        }
        Commands::ConceptReplay(args) => {
            codescout::cli::concept_replay::run(args).await?;
        }
        Commands::SyncDerivedVectors { project } => {
            use codescout::librarian::tools::reindex_derived::{sync_checkout_from_env, WhenBusy};
            let _ = sync_checkout_from_env(&project, WhenBusy::Queue).await;
        }
        Commands::Py(args) => {
            codescout::cli::py::run(args).await?;
        }
        Commands::Doctor(args) => {
            codescout::cli::doctor::run(args).await?;
        }
        Commands::Trackers(args) => {
            codescout::cli::trackers::run(args).await?;
        }
        Commands::Release(args) => {
            codescout::cli::release::run(args)?;
        }
        Commands::ConstitutionCheck(args) => {
            codescout::cli::constitution_check::run(args).await;
        }
        Commands::OperatorRules {
            mode,
            ledger,
            force,
        } => {
            use codescout::operator_rules as ops;
            let path = ledger.unwrap_or_else(|| ops::LEDGER_PATH.into());
            let doc = std::fs::read_to_string(&path)
                .with_context(|| format!("reading ledger {}", path.display()))?;
            let profiles = ops::OperatorProfiles::from_env()?;
            match mode.as_str() {
                "compile" => {
                    let written = ops::compile_force(&doc, &profiles, force)?;
                    if written.is_empty() {
                        println!(
                            "operator-rules: already current in all {} profiles",
                            profiles.paths.len()
                        );
                    } else {
                        for p in &written {
                            println!("operator-rules: wrote {}", p.display());
                        }
                    }
                }
                "check" => {
                    if force {
                        anyhow::bail!("--force applies only to `operator-rules compile`");
                    }
                    let drift = ops::check(&doc, &profiles)?;
                    for d in &drift {
                        eprintln!("operator-rules: DRIFT {} — {}", d.path.display(), d.reason);
                    }
                    if drift.is_empty() {
                        println!(
                            "operator-rules: all {} profiles current",
                            profiles.paths.len()
                        );
                    }
                    std::process::exit(ops::exit_code(&drift));
                }
                _ => unreachable!("clap value_parser restricts mode"),
            }
        }
        #[cfg(unix)]
        Commands::Mux {
            socket,
            lock,
            cwd,
            idle_timeout,
            server_env,
            server_cmd,
        } => {
            codescout::lsp::mux::process::run(
                &socket,
                &lock,
                &cwd,
                idle_timeout,
                &server_cmd[0],
                &server_cmd[1..],
                &server_env,
            )
            .await?;
        }
        #[cfg(unix)]
        Commands::PeerServe {
            socket,
            workspace,
            read_only,
            idle_timeout,
        } => {
            let socket = match socket {
                Some(socket) => socket,
                None => codescout::socket_discovery::peer_socket_path_for_workspace(&workspace)?,
            };
            codescout::peer::server::run(&socket, &workspace, read_only, idle_timeout).await?;
        }
    }

    Ok(())
}
#[cfg(test)]
mod tests {
    use super::cli_from;
    use clap::error::ErrorKind;

    fn kind(args: &[&str]) -> Option<ErrorKind> {
        cli_from(args.iter().map(std::ffi::OsString::from).collect())
            .err()
            .map(|e| e.kind())
    }

    #[test]
    fn real_cli_rewrites_leaves_and_spares_box() {
        // A leaf command prints its help for a final `help`.
        for leaf in ["index", "hot-view", "call"] {
            assert_eq!(
                kind(&["codescout", leaf, "help"]),
                Some(ErrorKind::DisplayHelp),
                "`codescout {leaf} help` must print the help of `{leaf}`"
            );
        }
        // `box` owns its `help` word: it parses as a box call, not as clap's help.
        assert_eq!(kind(&["codescout", "box", "help"]), None);
        assert_eq!(
            kind(&["codescout", "box", "frictions", "help", "note"]),
            None
        );
        // A group is answered by clap itself, as before.
        assert_eq!(
            kind(&["codescout", "doc", "help", "find"]),
            Some(ErrorKind::DisplayHelp)
        );
    }
    #[test]
    fn call_keeps_a_help_that_names_a_tool() {
        // `call <tool> help` is the door's own help word: clap must parse it, not print `call --help`.
        for args in [
            &["codescout", "call", "doc", "help"][..],
            &["codescout", "call", "--project", ".", "doc", "help"][..],
            &["codescout", "call", "nope", "help"][..],
        ] {
            assert_eq!(kind(args), None, "{args:?} must reach the call door");
        }
    }

    /// The migration subcommands are gone (E8-6 T4):
    /// `cutover` and `derive-shadow` are not subcommands, so clap refuses them as such. `Cli`
    /// has no external-subcommand catch-all, so the kind is `InvalidSubcommand`, not a generic
    /// parse error that any malformed line also gives.
    // mutation: restore `Commands::Cutover` or `Commands::DeriveShadow`.
    #[test]
    fn the_migration_subcommands_are_gone() {
        for args in [
            &["codescout", "cutover", "plan"][..],
            &["codescout", "derive-shadow"][..],
        ] {
            assert_eq!(
                kind(args),
                Some(ErrorKind::InvalidSubcommand),
                "{args:?} must be refused as an unknown subcommand"
            );
        }
    }

    /// The help of `box` spells the repository's template folder as a literal in a doc comment.
    /// This test ties that literal to `TEMPLATES_DIR`, so a change of the folder fails here.
    // mutation: change a character of the literal `.codescout/box/templates/<name>/` in the `Box` doc comment.
    #[test]
    fn the_box_help_names_the_template_folder() {
        use clap::CommandFactory;
        let mut cmd = super::Cli::command();
        let help = cmd
            .find_subcommand_mut("box")
            .expect("box is a subcommand")
            .render_long_help()
            .to_string();
        let folder = format!(
            "{}/<name>/",
            codescout::cli::boxes::templates::TEMPLATES_DIR
        );
        assert!(
            help.contains(&folder),
            "codescout box --help does not name {folder}:\n{help}"
        );
    }

    /// `doctor` only reads, so neither its own help nor the command list offers a repair:
    /// `--fix` and `--confirm` are no flags and the text says nothing of repairing.
    // mutation: restore the old `Doctor` doc comment ("--fix=<repair>", "--confirm").
    #[test]
    fn the_doctor_help_offers_no_repair() {
        use clap::CommandFactory;
        let mut cmd = super::Cli::command();
        let top = cmd.render_long_help().to_string();
        let doctor = cmd
            .find_subcommand_mut("doctor")
            .expect("doctor is a subcommand")
            .render_long_help()
            .to_string();
        let row = top
            .lines()
            .filter(|l| l.trim_start().starts_with("doctor "))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!row.is_empty(), "no doctor row in codescout --help:\n{top}");
        for word in ["--fix", "--confirm"] {
            assert!(
                !top.contains(word),
                "codescout --help names `{word}`:\n{top}"
            );
        }
        for (what, text) in [
            ("the doctor row of codescout --help", &row),
            ("codescout doctor --help", &doctor),
        ] {
            for word in ["--fix", "--confirm", "repair"] {
                assert!(!text.contains(word), "{what} names `{word}`:\n{text}");
            }
        }
    }

    #[test]
    fn client_flag_parses_across_cli_doors_and_validates_names() {
        let parse =
            |args: &[&str]| cli_from(args.iter().map(std::ffi::OsString::from).collect()).unwrap();

        let parsed = parse(&["codescout", "--client", "poller", "box", "list"]);
        assert_eq!(parsed.client.as_deref(), Some("poller"));

        let parsed_sub = parse(&["codescout", "box", "--client", "poller-2", "list"]);
        assert_eq!(parsed_sub.client.as_deref(), Some("poller-2"));

        let parsed_call = parse(&[
            "codescout",
            "call",
            "--client",
            "ci:nightly",
            "doc",
            r#"{"action":"find"}"#,
        ]);
        assert_eq!(parsed_call.client.as_deref(), Some("ci:nightly"));

        let parsed_doc = parse(&["codescout", "doc", "find", "--client", "doc-bot"]);
        assert_eq!(parsed_doc.client.as_deref(), Some("doc-bot"));

        let parsed_py = parse(&[
            "codescout",
            "py",
            "--client",
            "py-bot",
            "script.py",
            "--arg",
        ]);
        assert_eq!(parsed_py.client.as_deref(), Some("py-bot"));
        match parsed_py.command {
            super::Commands::Py(py) => assert_eq!(py.rest, vec!["script.py", "--arg"]),
            _ => panic!("expected Py"),
        }

        // A `--client` flag AFTER the script path belongs to the script's own arguments, not clap,
        // even when an outer `--client` was also passed to `codescout`.
        let script_own_flag =
            parse(&["codescout", "py", "tool-cost.py", "--client", "claude-code"]);
        assert_eq!(script_own_flag.client, None);
        match script_own_flag.command {
            super::Commands::Py(py) => {
                assert_eq!(py.rest, vec!["tool-cost.py", "--client", "claude-code"])
            }
            _ => panic!("expected Py"),
        }
        let both_py = parse(&[
            "codescout",
            "--client",
            "outer",
            "py",
            "tool-cost.py",
            "--client",
            "inner with space",
        ]);
        assert_eq!(both_py.client.as_deref(), Some("outer"));
        match both_py.command {
            super::Commands::Py(py) => {
                assert_eq!(
                    py.rest,
                    vec!["tool-cost.py", "--client", "inner with space"]
                )
            }
            _ => panic!("expected Py"),
        }

        // A `--client` flag AFTER `<key>` on `box` belongs to the box verb/script or declared
        // `client` field, never stolen by `Cli.client`.
        let box_script_flag = parse(&["codescout", "box", "probe", "--client", "Acme Corp"]);
        assert_eq!(box_script_flag.client, None);
        match box_script_flag.command {
            super::Commands::Box(b) => {
                assert_eq!(b.key.as_deref(), Some("probe"));
                assert_eq!(b.verb.as_deref(), Some("--client"));
                assert_eq!(b.args, vec!["Acme Corp"]);
            }
            _ => panic!("expected Box"),
        }
        let both_box = parse(&[
            "codescout",
            "--client",
            "outer",
            "box",
            "sales/leads",
            "sprobe",
            "--client",
            "inner with space",
        ]);
        assert_eq!(both_box.client.as_deref(), Some("outer"));
        match both_box.command {
            super::Commands::Box(b) => {
                assert_eq!(b.key.as_deref(), Some("sales/leads"));
                assert_eq!(b.verb.as_deref(), Some("sprobe"));
                assert_eq!(b.args, vec!["--client", "inner with space"]);
            }
            _ => panic!("expected Box"),
        }

        // Invalid or duplicate `--client` values on doors are rejected by clap.
        assert_eq!(
            kind(&["codescout", "--client", "bad value", "box"]),
            Some(ErrorKind::ValueValidation)
        );
        assert_eq!(
            kind(&["codescout", "box", "--client", "bad value", "list"]),
            Some(ErrorKind::ValueValidation)
        );
        assert_eq!(
            kind(&["codescout", "--client", "", "box"]),
            Some(ErrorKind::ValueValidation)
        );
        assert_eq!(
            kind(&["codescout", "--client", "a", "box", "--client", "b", "list"]),
            Some(ErrorKind::ArgumentConflict)
        );

        // Help grammar respects `--client` values before and after door subcommands.
        assert_eq!(
            kind(&["codescout", "--client", "box", "index", "help"]),
            Some(ErrorKind::DisplayHelp)
        );
        assert_eq!(
            kind(&["codescout", "call", "--client", "ci", "help"]),
            Some(ErrorKind::DisplayHelp)
        );
        assert_eq!(
            kind(&["codescout", "call", "--client", "help"]),
            Some(ErrorKind::MissingRequiredArgument)
        );
    }

    // mutation: remove `#[command(hide = true)]` from `SyncDerivedVectors` or drop `--project`.
    #[test]
    fn sync_derived_vectors_subcommand_parses_and_stays_hidden_from_help() {
        use clap::CommandFactory;
        let parsed = cli_from(
            [
                "codescout",
                "sync-derived-vectors",
                "--project",
                "/tmp/proj",
            ]
            .into_iter()
            .map(std::ffi::OsString::from)
            .collect(),
        )
        .expect("sync-derived-vectors --project <dir> must parse");
        match parsed.command {
            super::Commands::SyncDerivedVectors { project } => {
                assert_eq!(project, std::path::PathBuf::from("/tmp/proj"));
            }
            _ => panic!("expected SyncDerivedVectors"),
        }

        let mut cmd = super::Cli::command();
        let top_help = cmd.render_long_help().to_string();
        assert!(
            !top_help.contains("sync-derived-vectors"),
            "hidden subcommand must not appear in codescout --help:\n{top_help}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn is_detached_daemon_invocation_matches_mux_and_peer_serve_only() {
        let check = |args: &[&str]| {
            super::is_detached_daemon_invocation(
                &args
                    .iter()
                    .map(std::ffi::OsString::from)
                    .collect::<Vec<_>>(),
            )
        };
        assert!(check(&["codescout", "mux", "--socket", "/tmp/s"]));
        assert!(check(&["codescout", "--client", "ci", "mux"]));
        assert!(check(&["codescout", "--client=ci", "mux"]));
        assert!(check(&["codescout", "peer-serve", "--workspace", "/tmp/w"]));
        assert!(check(&["codescout", "--client", "ci", "peer-serve"]));
        assert!(check(&["codescout", "--client=ci", "peer-serve"]));
        assert!(!check(&["codescout"]));
        assert!(!check(&["codescout", "start"]));
        assert!(!check(&["codescout", "--client", "mux", "box", "list"]));
        assert!(!check(&[
            "codescout",
            "--client",
            "peer-serve",
            "box",
            "list"
        ]));
        assert!(!check(&["codescout", "box", "find", "mux"]));
    }
}
