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

        /// Deprecated alias for --debug.
        #[arg(long, hide = true)]
        diagnostic: bool,
    },

    /// Index the current project for semantic search
    Index {
        /// Project root path (defaults to CWD)
        #[arg(short, long)]
        project: Option<std::path::PathBuf>,

        /// Force full reindex (skip incremental)
        #[arg(long)]
        force: bool,
    },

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
    /// prints each anchor as `fresh`, `changed` or `gone`; `--anchor <target>` replaces the list;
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
    /// `<box>/<collection>` or its bare name when one box holds it: the binary answers the fifteen core verbs itself, in
    /// every box, with no Python: `add`, `check`, `close`, `decisions`, `edit`, `end`, `find`,
    /// `help`, `list`, `now`, `promote`, `reaffirm`, `show`, `supersede` and `timeline`, except that
    /// `check` then runs the `check.py` of the collection's `scripts/` folder (or the root's) when it has one. A script named after one of the
    /// other fourteen
    /// (`add.py`, `close.py`, ...) never runs. `add` files one entry through the `doc` door and
    /// prints its key, and commits it when the readme says `commit: new-entries`; `now`, `edit`,
    /// `close`, `supersede` and `reaffirm` change entries, commit nothing and print the one
    /// `git commit` line to run. In a box whose readme says `commit: batched`, all of these
    /// record the write instead and print `pending: committed at the end of the turn`;
    /// `codescout box flush` commits it. `decisions` and `timeline` also run with no key, over every box.
    /// A box write in a linked git worktree writes the worktree's own files.
    /// `codescout box help` prints the card; `codescout box <key> help check` adds the first
    /// docstring line of `check.py`. A verb that is not a core verb runs the script
    /// `docs/boxes/<box>/<collection>/scripts/<verb>.py` through `codescout py`; its exit code passes through,
    /// 70 is the runner's failure. `codescout box <key> check` prints the findings, then runs
    /// `check.py` (exit 1 findings). A script verb's new files are committed when the readme says
    /// `commit: new-entries`; `git config codescout.boxCommit false` forbids it in a checkout. Exit
    /// 1 when the commit step failed.
    ///
    /// `codescout box new` lists the templates (built in, or a folder `.codescout/box/templates/<name>/`
    /// of the repository); `codescout box new <template> <box>/<collection> --title "<title>"` makes
    /// the collection, and the box readme when the box has none, and prints the commit line (a
    /// bare `<name>` is the box and the collection both); `<template>` is a name, or the path of a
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
    /// `codescout box migrate [--mapping <file>] [--apply] [--json]` moves the old tracker layout
    /// `docs/trackers/<lifecycle>/<key>/` to `docs/boxes/<box>/<key>/` and rewrites its citations.
    /// Without `--apply` it is a dry run that writes nothing; `--apply` commits nothing and prints
    /// the commit line. `codescout box help migrate` prints its usage.
    ///
    /// A verb runs with your full rights. A permission rule that allows every `codescout box` call
    /// allows every script in the repository.
    #[command(name = "box")]
    Box(codescout::cli::boxes::BoxArgs),

    /// Run one MCP librarian tool's own `call` from a shell or a script. Callable tools: `doc`
    /// (every `doc` action). The input is the MCP tool's argument object, for example
    /// `codescout call doc '{"action":"find","kind":"spec"}'`. Give it as a JSON object, as
    /// `@<file>` to read it from a file, or as `-` to read it from stdin. Output is one JSON
    /// value on stdout: exit 0 and the tool's result, or exit 1 and
    /// `{"ok":false,"error":…}` (with `"hint"` when the error carries one). A write takes the
    /// project write lock, as the MCP server does. A `workspace` key in the input is refused:
    /// `--project <dir>` names the project (default: the current directory). `--schema` prints
    /// the tool's input schema and needs no project.
    Call(codescout::cli::call::CallArgs),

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

    /// Scan the librarian catalog for invariant violations — path form, ADS
    /// colons, `..` segments, missing files, worktree-scoped rows, entry
    /// validity, claim liveness and more. Read-only by default; `--fix=<repair>`
    /// runs one of six opt-in repairs, each a dry run until `--confirm`. Output
    /// is a JSON report with per-check violation counts. Manual cadence — run
    /// after large refactors or when downstream LIKE queries return unexpected
    /// empty sets.
    ///
    /// Deliberately does NOT enumerate every check: this text named four of
    /// them, which read as the whole set, and the drift is tracked as
    /// `docs/issues/archive/2026-09-02-doctor-doc-surfaces-describe-six-of-its-twenty-three-checks.md`.
    /// Run the command for the live list rather than trusting a count here.
    Doctor(codescout::cli::doctor::DoctorArgs),

    /// Give every artifact with no chunk rows a chunked, embedded
    /// representation, WITHOUT going through the indexer's walk.
    ///
    /// The artifacts this reaches are the ones an ordinary reindex declines to
    /// process: their content is stamped as seen while unembedded, so
    /// `content_unchanged` is true and the embed is skipped forever. Resumable;
    /// safe to interrupt. Run it from a shell, never from the MCP server — it
    /// holds the catalog lock for the whole run.
    BackfillChunks(codescout::cli::backfill_chunks::BackfillChunksArgs),

    /// Measure how far a derived index of one commit is from the machine's old catalog.
    /// Builds the derived index of `--rev` into a scratch file in a temporary directory, opens
    /// the old catalog read-only (it is never created or migrated, and nothing is written to it
    /// or its `-wal`) and prints counts and the first rows of each cause (`--json`: every row).
    /// The old catalog is `--old-db`, else `LIBRARIAN_DB`, else `librarian/catalog.db` in the
    /// local data directory. Give `--old-root <path>` (repeatable, absolute) for each other
    /// spelling of this repository's root that old rows carry, such as a symlink. A root above
    /// the repository is refused.
    /// Reads git objects, not the working tree. Exits 0 whenever it compared, 2 and prints
    /// `NOT COMPARED — <reason>` when it could not: no old catalog, one it cannot read, a
    /// `-wal` or `-shm` file, or a `-journal` file with bytes, beside it that no running server
    /// explains (stop every codescout process and checkpoint it, or run this while a server
    /// holds it), none of whose
    /// rows lies under this repository or an `--old-root`, no git repository, a `--project` that
    /// cannot be resolved, a `--rev` that names no commit, a commit whose `.codescout/repo.toml`,
    /// `librarian.toml` or `key-space.toml` does not parse or is a symlink, or a scratch
    /// directory that cannot be created or would lie inside the repository (point TMPDIR
    /// elsewhere).
    DeriveShadow(codescout::cli::derive_shadow::DeriveShadowArgs),

    /// Move the facts that only the old catalog holds into committed files, then build the new
    /// derived catalog. Three subcommands: `cutover plan` is the dry run (it prints what would
    /// move and what could not, and writes nothing); `cutover export` writes the plan into the
    /// working tree and keeps the report beside the old catalog; `cutover build` builds the new
    /// catalog from `HEAD` in the file `.codescout/derived.db` in the git root of this checkout,
    /// and refuses while a plan of `HEAD` would still change a file, so run it after the commit.
    /// Each checkout has its own file. A second `build` rebuilds the same file. Git must ignore
    /// the file: add the line `/.codescout/derived.db*` to `.gitignore` or to the repository's
    /// `info/exclude`. The tool never commits, stages or moves anything in git: commit the
    /// exported files yourself.
    /// The old catalog is `--old-db`, else `LIBRARIAN_DB`, else `librarian/catalog.db` in the
    /// local data directory. It is opened read-only and never changed. While a codescout server
    /// holds it open (its `-wal` and `-shm` beside it), the run reads a snapshot of it, written
    /// with `VACUUM INTO` into a temporary directory beside it and removed at the end; the
    /// snapshot is as large as the catalog. A `derived.db` beside the
    /// old catalog is unused: delete it. Give `--old-root <path>` (repeatable, absolute) for each
    /// other spelling of this repository's root that old rows carry. The plan reads `HEAD`, not
    /// the working tree: commit or stash first. `export` refuses a file that changed since
    /// `HEAD`, and refuses the whole run while another process holds the project write lock, or
    /// once `.codescout/derived.db` exists, because export runs before the build. Exits 0 when
    /// the run did what it was asked, 1 when `export` refused some files or could not write its
    /// report files, 2 and prints the reason when it did not run: no old catalog, a lone `-wal`
    /// or `-shm` file or a non-empty `-journal` file beside it (stop every codescout process and
    /// checkpoint it), a snapshot that cannot be written, a catalog that a process opened or
    /// wrote while it was read without a snapshot, no git repository, a `HEAD`
    /// whose `.codescout/repo.toml` or `key-space.toml` does not parse, or, for `export`, a new
    /// catalog that already exists or a project write lock that is held (or whose file cannot be
    /// opened); or, for `build`, an export that is not committed yet, a `HEAD` that moved after
    /// the plan, a repository that does not ignore `.codescout/derived.db` and its side files, a
    /// link at `.codescout` or at one of those files, a directory at one of those files, on Unix
    /// a file with more than one hard link, a file that git tracks (run `git rm --cached` on it,
    /// then commit), a `.codescout`
    /// that is not a directory of this checkout, a `.codescout/derived.db` that is not a new
    /// catalog or was made by a newer codescout, a checkout whose `.codescout` directory cannot
    /// be written, or a state in which the tool cannot inspect `.codescout` or one of the files,
    /// cannot read the git index, or cannot tell whether git ignores the file.
    Cutover(codescout::cli::cutover::CutoverArgs),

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
    },
}

/// Parse the command line after the one help grammar is applied: a final `help` on a leaf command
/// asks for that command's help (see `codescout::cli::help_grammar`).
fn cli_from(args: Vec<std::ffi::OsString>) -> Result<Cli, clap::Error> {
    Cli::try_parse_from(codescout::cli::help_grammar::rewrite_trailing_help(
        &Cli::command(),
        args,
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

/// The process entry. The runtime is built here, and not by `#[tokio::main]`, so that its shutdown
/// can be bounded: the MCP server reads stdin on a blocking thread, which cannot be cancelled, and a
/// runtime that is dropped waits for it for ever while the client keeps the pipe open. After a
/// handled SIGTERM or SIGINT the server had finished its shutdown and then never exited, so a client
/// that waits for a graceful exit waited for ever (docs/trackers/codescout-usage-frictions.md U-63).
/// Two seconds is long enough for tasks that are about to finish and short enough not to be noticed.
fn main() -> Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("failed to build the tokio runtime")?;
    let result = runtime.block_on(run_main());
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
    result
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
            diagnostic,
        } => {
            use codescout::server::McpToolSelection;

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
            codescout::server::run_with_tool_selection(
                project,
                &transport,
                &host,
                port,
                auth_token,
                debug,
                log_state.instance_id,
                selection,
            )
            .await?;
        }
        Commands::Index { project, force } => {
            let root = project
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            tracing::info!("Indexing project at {}", root.display());

            // Resolve project_id via Agent activation, then drive the
            // retrieval-stack sync directly. Mirrors the MCP `index(action='build')`
            // path (src/tools/semantic/index.rs), minus the background spawn.
            let agent = codescout::agent::Agent::new(Some(root.clone())).await?;
            let project_id = agent
                .with_project(|p| Ok(p.project_id().to_string()))
                .await?;
            // A member opened by its directory is keyed by the id the workspace above gives it,
            // as the server keys it; `Agent::new` saw only the name on disk.
            let project_id = codescout::agent::workspace_member_id(&root)
                .await
                .unwrap_or(project_id);
            let client =
                codescout::retrieval::client::RetrievalClient::from_env(Some(&root)).await?;
            let opts = codescout::retrieval::sync::SyncOpts {
                force_reindex: force,
                record_index_state: true,
                ignore_patterns: codescout::config::project::ProjectConfig::load_or_default(&root)
                    .map(|c| c.ignored_paths.patterns)
                    .unwrap_or_default(),
                ..Default::default()
            };
            let report = client.sync_project(&project_id, &root, opts).await?;
            println!("{report}");
        }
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
                let mut r = codescout::migrate::memories::reembed_memories_in_place(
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
                let disk = codescout::memory::MemoryStore::open(&root)?;
                let missing = codescout::migrate::memories::embed_missing_memories(
                    &disk,
                    store.as_ref(),
                    &embedder,
                    &project_id,
                    dry_run,
                )
                .await?;
                tracing::info!(
                    "migrate-memories --in-place: {} re-derived, {} newly embedded from disk",
                    r.upserted,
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
                    "dry_run": report.dry_run,
                    "mode": if in_place { "in-place-reembed" } else { "legacy-import" },
                    "next_step": match (report.dry_run, in_place) {
                        (true, _) => "Re-run without --dry-run to perform the upserts.",
                        (false, true) => "Review upserted and skipped: skipped rows retain their previous vectors. SQLite dimension changes require rebuild-memory-vectors on a coherent copy with a fresh backup.",
                        (false, false) => "Verify recall works against the new store, then delete .codescout/embeddings.db when satisfied.",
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
        Commands::Py(args) => {
            codescout::cli::py::run(args).await?;
        }
        Commands::Doctor(args) => {
            codescout::cli::doctor::run(args).await?;
        }
        Commands::BackfillChunks(args) => {
            codescout::cli::backfill_chunks::run(args).await?;
        }
        Commands::DeriveShadow(args) => {
            codescout::cli::derive_shadow::run(args).await?;
        }
        Commands::Cutover(args) => {
            codescout::cli::cutover::run(args).await?;
        }
        Commands::Trackers(args) => {
            codescout::cli::trackers::run(args).await?;
        }
        Commands::ConstitutionCheck(args) => {
            codescout::cli::constitution_check::run(args).await;
        }
        Commands::OperatorRules { mode, ledger } => {
            use codescout::operator_rules as ops;
            let path = ledger.unwrap_or_else(|| ops::LEDGER_PATH.into());
            let doc = std::fs::read_to_string(&path)
                .with_context(|| format!("reading ledger {}", path.display()))?;
            let profiles = ops::OperatorProfiles::from_env()?;
            match mode.as_str() {
                "compile" => {
                    let written = ops::compile(&doc, &profiles)?;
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
}
