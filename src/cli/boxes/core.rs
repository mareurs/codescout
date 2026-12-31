//! The core of every box: the verbs the binary answers itself, before it looks for a script.
//!
//! `add`, `check`, `close`, `decisions`, `edit`, `end`, `find`, `graph`, `help`, `list`, `now`, `promote`, `reaffirm`, `show`,
//! `supersede` and `timeline` are reserved names in every box: a script
//! `docs/boxes/<box>/<collection>/scripts/<name>.py` with one of them is never run as a verb. The one exception
//! is `check.py`, which runs after the findings of the core `check`. This module holds the table
//! of the sixteen, which of them write ([`WRITES`]), the card that teaches them and the text of
//! `help`. `run_a_verb` (`src/cli/boxes/mod.rs`) asks it first.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::new::{typed_help, NEW_USAGE};
use super::{names, natural};
use crate::librarian::lifecycle::collection::resolve;
use crate::tools::guide_ledger::GuideLedger;

/// The topic the session's box ledger records once the card is printed.
const CARD_TOPIC: &str = crate::tools::guide_ledger::BOX_CARD_TOPIC;

/// One core verb: its name, its usage line and what it does in one line.
pub struct CoreVerb {
    pub name: &'static str,
    pub usage: &'static str,
    pub summary: &'static str,
}

/// The core verbs, sorted by name.
pub const CORE: &[CoreVerb] = &[
    CoreVerb {
        name: "add",
        usage: "codescout box <key> add [--title T] [--kind K] [--status S] [--tag T]... [--<field> V]... [--rel R=K]... [--distinct-from K]... [--text FIELD SOURCE] [--anchor TARGET]... [--attach F]... [--hidden] [--encoded] [JSON|-]",
        summary: "file one entry and print its key; a live entry with the same title refuses it, and a readme with commit: new-entries commits it; --<field> V sets a declared readme field (`--severity high`; repeat it for a list field); --rel R=K (repeatable; also `--rel R K`, shorthands `--depends-on`, `--blocks`, `--rests-on`, `--conflicts-with`, `--implements`, `--verified-by`, `--part-of`, `--relates-to`, `--duplicates`, or JSON `{\"relations\": {\"depends_on\": [\"<key>\"]}}`) splices typed `## Relations` edges and checks target existence and readme `relations:` shapes; --tag T (repeatable) sets tags alongside JSON {\"tags\": [\"system\"]} (a readme that lists `entry_tags` refuses any other tag and names the list); --encoded - (or a lone -) reads the JSON object from stdin even with --title; --text FIELD SOURCE sets a field from raw text (SOURCE is a file path or - for stdin); --anchor TARGET (path, path#symbol, doc.md#heading or doc.md#@segment, a committed file) hashes what a decision rests on, for a kind the box anchors only (`anchored_kinds` in its readme, else decision); a live in-force entry that holds an overlapping anchor refuses the add, naming it, unless replaced via `supersede`, filed as `--status proposed --conflicts-with <key>`, listed in same-collection `shared_anchor_kinds`, or declared orthogonal via `--distinct-from <key>` (or {\"distinct_from\": [\"<key>\"]} in JSON); the add prints `related:` for the live entries that hold an anchor of this add (the new entry is filed beside them) and for live entries that share words with its title; --attach F (repeats) copies a file into files/<entry-key>/ of the box, committed with the entry, and with --hidden into .hidden/<entry-key>/, never committed (not in a linked worktree); the answer names each file `committed` or `hidden`; a status the readme's `files:` contract covers refuses the add while a required file is missing (it names each; --hidden applies to every --attach of a call)",
    },
    CoreVerb {
        name: "check",
        usage: "codescout box <key> check [--garden [--limit N|--all]]",
        summary: "the findings of the box, then the box's check.py when it has one; exit 1 on findings; --garden runs a read-only Knowledge Graph gardening sweep proposing typed edge upgrades, verified missing anchors, and latent conflicts (exit 0, writes nothing)",
    },
    CoreVerb {
        name: "close",
        usage: "codescout box <key> close <entry> <status> [WORDS|-] [--text FIELD SOURCE] [JSON]",
        summary: "move the entry to a terminal status of the box, with the reason (WORDS, or `-` or --text reason - for raw text on stdin) as its Closed section; a status the readme does not declare terminal, or an entry closed already, refuses; commits nothing and prints the git commit line to run",
    },
    CoreVerb {
        name: "decisions",
        usage: "codescout box [<key>] decisions [--at YYYY-MM-DD] [--judged] [--json]",
        summary: "decisions in force (separating proposed entries and surfacing active conflicts and multi-hop suspect reasons); --judged: include every collection's judged kinds at root; --at: in force on that date",
    },
    CoreVerb {
        name: "edit",
        usage: "codescout box <key> edit <entry> [--old T --new T]... [--tag T] [--untag T] [--rel R=K]... [--unrel R=K]... [--distinct-from K]... [--status S] [--force] [--title T] [--text FIELD SOURCE] [--attach F]... [--hidden] [JSON|-]",
        summary: "replace the one occurrence of old with new in the entry (none, or two or more, refuse and say how many); a repeated --old T --new T pair applies after the one before it, and all apply or none is written; `--text body SOURCE` (or JSON {\"body\": …}) replaces the whole body; or, with the JSON {\"title\": …, \"fields\": {…}, \"relations\": {…}, \"unrelations\": {…}}, set the title, the declared fields (a field set to null is deleted; a blocked status takes revisit_when, the event, or revisit_by, a date; an event given without a date replaces the stored date), structural `## Relations` edges (--rel R=K, --unrel R=K, or shorthands --depends-on/--blocks/--rests-on/--conflicts-with/--implements/--verified-by/--part-of/--relates-to/--duplicates), and a status that is not terminal ({\"status\": …} or --status S; a terminal one is `close`) in one atomic write (moving to `taken` refuses when another live session claims the entry unless `--force` or `{\"force\": true}` reclaims it); the readme decides what is accepted; title, fields, status and tags go with a body change (--old/--new or body) in one write, `relations` and `unrelations` do not; --title T sets the title, as the JSON title does; --tag T adds a tag and --untag T removes one (both repeat), alone or with any other change; a tag outside the readme's `entry_tags` refuses; a refusal writes nothing; the entry keeps its file name; --text FIELD SOURCE reads raw text from a file path or - for stdin; --attach F (repeats) copies a file into files/<entry-key>/ of the box, and with --hidden into .hidden/<entry-key>/, never committed (not in a linked worktree); --attach alone changes no entry file; the answer names each file `committed` or `hidden`; commits nothing and prints the git commit line to run, naming the committed files; --status S into a status the readme's `files:` contract covers refuses while a required file is missing (it names each), so file the entry outside the contract, then `edit --status S --attach ...`; a lone `-` reads the JSON on stdin and merges it with the flags; without it, a change given by flags or an argument leaves stdin unread, and the answer says so when bytes wait there",
    },
    CoreVerb {
        name: "end",
        usage: "codescout box <box>/<collection> end",
        summary: "write `ended: <today>` into the readme of a stream whose work is done; no file moves, so every path and entry key stays; refuses a ledger, a stream that has ended, an entry that is not closed, a file that cannot be read as an entry, a fixed or mitigated bug entry with no fix pair, and a box of several collections (it names each), and names the file; an empty stream ends; an ended stream leaves the root view, and list --all still lists its entries; moves no file of the box folder, so its verbs stay in its scripts/ folder; removes the state folder of the collection (.codescout/box/state/<box>/<collection>/) and names it on a released: line; commits nothing and prints the git commit line of the readme",
    },
    CoreVerb {
        name: "find",
        usage: "codescout box <key> find [<text>] [--all] [--tag T] [--kind K] [--status S], or codescout box [<key>] find --meaning \"<query>\" [--limit N]",
        summary: "entries whose title or body holds the text, ranked by lexical relevance, optional local sqlite-vec proximity, in-force normative standing and 1-hop Knowledge Graph citation authority (no text: every entry that matches the filters; hyphen/space compounds match directly, and several words that no entry holds as one text return the entries that hold every word, with a note); --tag T searches only the entries that carry the tag T; --kind K (a comma list or a repeated flag, case ignored) and --status S filter too, and with --kind each line names the kind; with no box key it searches every live box under one global rank; --meaning ranks the entries by semantic meaning combined with normative standing and 1-hop citation authority (closed ones included, archived ones not), over one box or, with no key or the key of a box of several collections, over all of them; when no index answers it searches the longest word as text and says so",
    },
    CoreVerb {
        name: "graph",
        usage: "codescout box [<key>] graph [<entry>] [--in|--out|--both] [--rel R]... [--depth N] [--to <dst>] [--json]",
        summary: "traverse the Knowledge Graph: with no <entry>, summarize typed out-edges of live entries, top hubs and active conflicts; with <entry>, walk --both (default), --in or --out up to --depth 1..5 (default 1); with <entry> --to <dst>, find the shortest chain up to --depth 1..10 (default 6); --rel filters relations (any includes prose citations, anchors includes file/symbol anchors)",
    },
    CoreVerb {
        name: "help",
        usage: "codescout box <key> help [verb]",
        summary: "the core card, or one verb: a core verb's usage, a script verb's module docstring",
    },
    CoreVerb {
        name: "list",
        usage: "codescout box <key> list [--ready] [--status S] [--all] [--full] [--tag T] [--kind K] [--<field> V]",
        summary: "live entries: key, status, title; on a box that declares `rank`, `sink` or `hints` the rows carry rank values and ` — hint`; `rank` and `sink` order them (`rank` lists enum, number or date fields, unblocks, and created, status_since, revisit_by, closed; ascending is oldest, smallest or an enum's declared order, and a `-` prefix reverses it; a missing value sorts last); --ready keeps actionable open items whose depends_on / incoming blocks edges are all satisfied and breaks ties by transitive downstream unblocks count (with no box key, sweeps every live box); --full adds each entry's markdown `body` to `--json` output; --tag T keeps the entries that carry the tag T in their frontmatter `tags`; --kind K keeps the entries of that kind (a comma list or a repeated flag, case ignored); --<field> V keeps the entries whose declared readme field holds V (`--severity high`; a list field holds it as an element, case ignored); `list` with a filter and no box key reads every live box, as `find` does; `box add` JSON, a box's own verb or `codescout doc update` sets tags",
    },
    CoreVerb {
        name: "now",
        usage: "codescout box <key> now <entry> [WORDS|-] [--text body -] [JSON]",
        summary: "replace the Now section of the entry with raw text (WORDS, or `-` or --text body - for stdin; not JSON), or add one; commits nothing and prints the git commit line to run",
    },
    CoreVerb {
        name: "promote",
        usage: "codescout box <key> promote <entry> (--to <box>/<collection> | --to-file <path>) [--kind K] [--title T] [--anchor TARGET]... [--distinct-from KEY]... [--<field> V]... [--text body -]",
        summary: "file the entry in another collection through that collection's add (the source title and body unless given, plus the destination's default kind when available; --to takes an address, or a collection's bare name when one box holds it; --<field> V sets a field declared by the destination, and --anchor and --distinct-from work, as in add; the anchors of the source that the destination takes go too), or name a file that exists, then move the entry to its terminal status promoted (the new entry keeps the tags of the source) with a **Promoted to:** line (the new entry ends with **Promoted from:**); a source whose key already exists (e.g. filed today) keeps its full title and is filed under a `-2` (`-3`, …) key suffix; the readme of the box must declare promoted: terminal; the files of the entry (files/<key>/, .hidden/<key>/) move to the new entry, each keeping its state, and the links of its body follow (--to-file leaves them); a target kind with a files: contract must hold its files at the add, and its hidden.sha256 is written from that contract; commits nothing and prints the one git commit line for both files and the committed files",
    },
    CoreVerb {
        name: "reaffirm",
        usage: "codescout box <key> reaffirm <entry> [--anchor TARGET]... [--distinct-from K]... [--text reason -]",
        summary: "record that the entry still holds, after you committed the files it is anchored at (a file that differs from HEAD refuses the call): re-confirm its status and re-hash its anchors (--anchor replaces them, and repairs a list that does not read; --distinct-from K declares an overlapping anchor orthogonal); --text reason - adds a dated paragraph under Reaffirmed; takes an entry of a kind the box anchors (`anchored_kinds`, else `decision`); an entry that left force refuses; commits nothing and prints the git commit line to run",
    },
    CoreVerb {
        name: "show",
        usage: "codescout box <key> show <entry> [--full] [--section H]",
        summary: "status and the Now section of one entry, or the short body if Now is absent, plus a compact 1-hop Knowledge Graph Edges: block when non-empty (typed outgoing and incoming relations, work-DAG readiness or blockers, active conflicts and SUSPECT reasons; omitted when empty or with --section H, and emitted as `edges` in --json); <entry> is a key, or a fragment of a key or a title that fits one entry",
    },
    CoreVerb {
        name: "supersede",
        usage: "codescout box <key> supersede <old>... [--title T] [--text body -] [--anchor TARGET]... [--distinct-from K]... [JSON]",
        summary: "file an entry of the same kind that replaces each <old> (an entry key in any box, an archived stream included) and close each as superseded, citing the new one (--distinct-from K declares an overlapping cross-box anchor orthogonal); every check runs before the first write; the new entry meets the files: contract of its kind, but the close of each <old> does not (it moves no files, and `check` reports an <old> that breaks its contract); commits nothing and prints one git commit line that names every file written",
    },
    CoreVerb {
        name: "timeline",
        usage: "codescout box [<key>] timeline [--since YYYY-MM-DD] [--entry <entry>] [--json]",
        summary: "decision history, oldest first; --entry follows one chain across boxes; an entry whose log has no creation item shows one `created <status>` line, with the first status its log shows, or its current status when the log shows none",
    },
];

/// The core verbs that write. A write goes through the `doc` door, which is async, so it runs in
/// the async path of `run` (`src/cli/boxes/mod.rs`), never in the sync `evaluate`.
pub const WRITES: &[&str] = &[
    "add",
    "close",
    "edit",
    "end",
    "now",
    "promote",
    "reaffirm",
    "supersede",
];

/// Whether `name` is a core verb that writes ([`WRITES`]).
pub fn is_write(name: &str) -> bool {
    WRITES.contains(&name)
}

/// Whether `name` is a core verb, and so never a script.
pub fn is_core(name: &str) -> bool {
    CORE.iter().any(|v| v.name == name)
}

/// Whether a script named `name` never runs: a core verb has its name. `check` is the exception:
/// the core `check` reports its findings and then runs the box's `check.py`.
pub fn never_runs_a_script(name: &str) -> bool {
    is_core(name) && name != "check"
}

/// The card that teaches the core. At most 1150 bytes (a test holds the number), and the text is
/// within a few bytes of it: a line added needs another line shortened.
pub const CARD: &str = concat!(
    "box core: the verbs every box has\n",
    "codescout box <key> <verb>:\n",
    "  (no verb)     open: verbs, hot view, memories, rules\n",
    "  list          live entries [--ready|--status S|--all]\n",
    "  show <entry>  status, text, edges [--full]\n",
    "  find <text>   title/body [--all|--meaning Q]\n",
    "  add           file an entry [--title T] [--kind K]\n",
    "  now <entry>   replace its Now [--text body -]\n",
    "  edit <entry>  old->new, title, fields, status, tags\n",
    "  close <entry> <status>  terminal status [--text reason -]\n",
    "  promote <entry>  to collection [--to BOX/COLL|--to-file F]\n",
    "  end           end a finished stream\n",
    "  check         findings [--garden]\n",
    "  help [verb]   card or verb\n",
    "  decisions timeline graph supersede reaffirm (codescout box help <verb>)\n",
    "<entry>: key or fragment of key/title.\n",
    "Tags: --tag T --kind K on list/find (no key: all boxes); edit --tag/--untag T; promote keeps tags.\n",
    "Input: JSON (arg, @file, stdin); --text FIELD PATH (- stdin); --encoded (program JSON).\n",
    "now, edit, close, promote, end print git line, commit nothing. A linked worktree writes its own files.\n",
    "Exit 2: refused, 0 written (NOT DONE/NOT SHOWN). Exit 1: failed after write. --json: one object.\n",
);

/// What `codescout box help` adds to the card at the root: the commands that need no box key.
pub const ROOT_HELP: &str = concat!(
    "Without a key:\n",
    "  codescout box new    make a collection, and its box, from a template (codescout box help new)\n",
    "  making a box, adding a verb of your own (scripts/<verb>.py)  the rules: .codescout/harness.md\n",
    "  codescout box decisions | timeline | graph   the same views over every box (codescout box help <verb>)\n",
    "  codescout box changes  entries added, edited, moved or removed since this session last asked (codescout box help changes)\n",
    "  codescout box target  the branch finished work merges into (codescout box help target)\n",
    "  codescout box flush  commit this session's batched entries (codescout box flush --help)\n",
    "  codescout box scratch add|list|edit|promote  this session's notes, outside git\n",
    "  codescout box migrate  move the old docs/trackers layout to docs/boxes (codescout box help migrate)\n",
    "  codescout box mv <from> <to>  move a collection to another box, citations repointed (codescout box help mv)\n",
    "  codescout box relayout [--to <ref>]  replay the moves <ref> recorded, so this branch merges into it (codescout box help relayout)\n",
    "  codescout box merge-entry  a git merge driver for box entries (codescout box help merge-entry)\n",
    "  codescout box at <path>  what rests on a file, once per principal (for harness hooks)\n",
    "  codescout box add|list|show|now|close|edit ...  act on the root ledger runtime/runtime\n",
    "  codescout box runtime/runtime ...  the same ledger, as a normal collection view\n",
    "  codescout box find <text>  search every live box\n",
    "  codescout box list --ready  ready open work items across every live box\n",
    "  codescout box check [--garden]  the ledger's findings and the box candidates, or propose-only KG gardening\n",
    typed_help!(),
    "Note: flags of `box` itself (`--project`, `--json`, `--help`) go before the verb.\n",
);

/// The names of the core verbs, space separated, in table order.
fn core_names() -> String {
    CORE.iter().map(|v| v.name).collect::<Vec<_>>().join(" ")
}

/// The lists an unknown verb is answered with, one construction for the refusal of a verb
/// ([`super::run_verb::run_verb`]) and the help of one ([`help_text`]): `its verbs: <own>; verbs of
/// its type: <typed>; core verbs: <core>`, each list comma-joined and `none` when empty. The part of
/// the type is left out when `typed` is empty, which is a collection that names no type.
pub(super) fn verb_lists(own: &[String], typed: &[String]) -> String {
    let listed = |names: &[String]| {
        if names.is_empty() {
            "none".to_string()
        } else {
            names.join(", ")
        }
    };
    let typed = if typed.is_empty() {
        String::new()
    } else {
        format!("; verbs of its type: {}", listed(typed))
    };
    let core: Vec<String> = CORE.iter().map(|v| v.name.to_string()).collect();
    format!(
        "its verbs: {}{typed}; core verbs: {}",
        listed(own),
        listed(&core)
    )
}

/// The one line that stands in for the card once a session has seen it.
pub fn core_line() -> String {
    format!("core: {} (codescout box help)\n", core_names())
}

/// What the agy variables say about the session of this shell.
///
/// agy exports `ANTIGRAVITY_AGENT=1` and `ANTIGRAVITY_CONVERSATION_ID` to the shell of its agent,
/// and it leaves a `CLAUDE_CODE_SESSION_ID` inherited from the shell that started it. The flag
/// is what lets the agy id win over that inherited value: a leftover conversation id without it
/// says nothing. The shell of an agy subagent has its own conversation id and names the root in
/// the JSON of `ANTIGRAVITY_SOURCE_METADATA` (`rootConversationId`), so the subagent shares the
/// box of its root, as a Claude Code subagent does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Agy {
    /// Not an agy shell: the Claude and Codex ids decide.
    Absent,
    /// The root conversation of this agy shell.
    Root(String),
    /// An agy shell whose root cannot be read; a subagent read as its own root would write into a
    /// box that its root does not own, so there is no session.
    Unreadable,
}

impl Agy {
    pub(crate) fn from_vars(
        agent: Option<String>,
        conversation: Option<String>,
        metadata: Option<String>,
    ) -> Agy {
        if agent.as_deref() != Some("1") {
            return Agy::Absent;
        }
        let Some(conversation) = conversation.filter(|id| !id.is_empty()) else {
            return Agy::Absent;
        };
        let Some(metadata) = metadata.filter(|raw| !raw.is_empty()) else {
            return Agy::Root(conversation);
        };
        let root = serde_json::from_str::<serde_json::Value>(&metadata)
            .ok()
            .and_then(|meta| {
                meta.get("rootConversationId")?
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .map(str::to_string)
            });
        root.map_or(Agy::Unreadable, Agy::Root)
    }
}

/// The native session a `codescout box` call runs in, and where its ledgers live.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Session {
    /// The session id; `None` outside a session.
    pub id: Option<String>,
    /// The directory of the guide ledgers; `None` when there is none.
    pub hints_dir: Option<PathBuf>,
}

impl Session {
    /// A session with `id` (an empty one is no session) and its ledgers under `hints_dir`.
    pub fn new(id: Option<String>, hints_dir: Option<PathBuf>) -> Session {
        Session {
            id: id.filter(|s| !s.is_empty()),
            hints_dir,
        }
    }

    /// No session: the card is never printed unasked, and nothing is recorded.
    pub fn none() -> Session {
        Session::default()
    }

    /// Resolve the native root once. A Codex child uses its root session, and two
    /// simultaneous native roots leave no unambiguous owner. A shell that agy runs
    /// (`ANTIGRAVITY_AGENT=1`) belongs to its agy conversation, even when it inherited a Claude
    /// or Codex id from the shell that started agy (see [`Agy`]).
    pub fn from_env() -> Session {
        let native = |name| std::env::var(name).ok();
        Session::from_native(
            native("CLAUDE_CODE_SESSION_ID"),
            native("CODEX_SESSION_ID"),
            Agy::from_vars(
                native("ANTIGRAVITY_AGENT"),
                native("ANTIGRAVITY_CONVERSATION_ID"),
                native("ANTIGRAVITY_SOURCE_METADATA"),
            ),
            crate::cli::call::guide_hints_dir(),
        )
    }

    /// [`Session::from_ids`] plus what the agy variables say. An agy answer decides alone: a
    /// readable root is the session, an unreadable one is no session, and the Claude and Codex
    /// ids are not consulted either way.
    pub(crate) fn from_native(
        claude: Option<String>,
        codex: Option<String>,
        agy: Agy,
        hints_dir: Option<PathBuf>,
    ) -> Session {
        match agy {
            Agy::Absent => Session::from_ids(claude, codex, hints_dir),
            Agy::Root(id) => Session::new(Self::valid_owner_id(&id).then_some(id), hints_dir),
            Agy::Unreadable => Session::new(None, hints_dir),
        }
    }

    /// [`Session::from_env`] with the values of `CLAUDE_CODE_SESSION_ID` and `CODEX_SESSION_ID`
    /// given; an empty value counts as unset.
    pub(super) fn from_ids(
        claude: Option<String>,
        codex: Option<String>,
        hints_dir: Option<PathBuf>,
    ) -> Session {
        let set = |id: Option<String>| id.filter(|id| !id.is_empty());
        let id = match (set(claude), set(codex)) {
            (Some(id), None) if Self::codex_root(&id).is_none() => Some(id),
            (None, Some(id)) if Self::valid_owner_id(&id) => {
                Some(format!("{}{id}", Self::CODEX_BATCH_PREFIX))
            }
            _ => None,
        };
        Session::new(id, hints_dir)
    }

    // The prefix is outside the legacy owner grammar and safe as a filename on Windows.
    const CODEX_BATCH_PREFIX: &str = crate::librarian::lifecycle::resident::CODEX_BATCH_PREFIX;

    pub(super) fn codex_root(owner: &str) -> Option<&str> {
        crate::librarian::lifecycle::resident::codex_session_root(owner)
    }

    pub(crate) fn valid_owner_id(id: &str) -> bool {
        !id.is_empty()
            && !id.starts_with('-')
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    }

    /// The usage database stores the native root without a harness qualifier.
    pub(crate) fn native_id(&self) -> Option<&str> {
        self.id
            .as_deref()
            .map(|owner| Self::codex_root(owner).unwrap_or(owner))
    }

    /// A short owner label for CLI views.
    pub(super) fn short_label(owner: &str) -> String {
        crate::librarian::lifecycle::resident::short_session_label(owner)
    }
}

/// Record the first `codescout box` call that earns the Claude Code guide card.
/// Codex batch ownership does not change the stdout of its box commands.
/// The ledger `box-<session id>` refreshes its stamp on each call for idle cleanup.
pub fn first_box_call(session: &Session) -> bool {
    let Some(id) = session
        .id
        .as_deref()
        .filter(|id| Session::codex_root(id).is_none())
    else {
        return false;
    };
    GuideLedger::load(&format!("box-{id}"), session.hints_dir.clone()).insert(CARD_TOPIC.into())
}

/// The text of `help`. Without `verb` it is the [`CARD`], and at the root (no `key`) the card and
/// [`ROOT_HELP`]; `new` and `migrate` at the root are the usages of `codescout box new` and
/// `codescout box migrate`; a core verb gives its
/// usage and summary; a natural verb of the types of `key` gives its usage ([`natural::usage`]); a
/// script verb of `key` (`None`: the root box) gives its module docstring.
/// Any other verb is a [`NotDone`] naming the verbs the box has. `new` is reserved at the key
/// position only, so `box <key> help new` looks `new` up as a script verb of the box.
pub fn help_text(root: &Path, key: Option<&str>, verb: Option<&str>) -> Result<String> {
    let Some(verb) = verb else {
        return Ok(if key.is_none() {
            format!("{CARD}{ROOT_HELP}")
        } else {
            CARD.to_string()
        });
    };
    if key.is_none() && verb == "new" {
        return Ok(NEW_USAGE.to_string());
    }
    if key.is_none() && verb == "migrate" {
        return Ok(super::migrate::MIGRATE_USAGE.to_string());
    }
    if key.is_none() && verb == "mv" {
        return Ok(super::mv::MV_USAGE.to_string());
    }
    if key.is_none() && verb == "relayout" {
        return Ok(super::replay::RELAYOUT_USAGE.to_string());
    }
    if key.is_none() && verb == "merge-entry" {
        return Ok(super::merge_entry::MERGE_ENTRY_USAGE.to_string());
    }
    if key.is_none() && verb == "changes" {
        return Ok(super::changes::USAGE.to_string());
    }
    if key.is_none() && verb == "target" {
        return Ok(super::target::USAGE.to_string());
    }
    if key.is_none() && verb == "at" {
        return Ok(super::at::AT_USAGE.to_string());
    }
    // The collection `key` names; a key that names none has no script verbs.
    let address = key.and_then(|k| resolve(root, k).ok());
    if let Some(core) = CORE.iter().find(|v| v.name == verb) {
        let mut text = format!("{}\n  {}\n", core.usage, core.summary);
        // `check` runs the box's `check.py` after its findings, so its first docstring line is
        // part of what `check` does in a box. With no key the line is left out, although the
        // key-less `check` and `codescout box runtime check` both run `docs/boxes/scripts/check.py`
        // after their findings.
        if verb == "check" {
            if let Some(check) = address
                .as_ref()
                .and_then(|a| names::script(root, Some(a), "check"))
            {
                let said = if check.description.is_empty() {
                    "no description (the script has no module docstring)"
                } else {
                    check.description.as_str()
                };
                text.push_str(&format!("  check.py of this box: {said}\n"));
            }
        }
        return Ok(text);
    }
    // A natural verb of the types is no script: its help is its usage.
    if let Some(a) = &address {
        if let Some((status, class)) = names::natural_verbs(root, a).remove(verb) {
            return Ok(format!(
                "{}\n",
                natural::usage(&a.to_string(), verb, &status, class)
            ));
        }
    }
    // `verbs` leaves out every script named like a core verb: `list.py`, `show.py`, `find.py` and
    // `help.py` never run, and `check.py` runs only after the core `check`, so `help check` (above)
    // is where it shows. The open view does list `check.py` among the own verbs, marked "(runs
    // after the core check)".
    let scripts = match (key, &address) {
        (None, _) => names::verbs(root, None),
        (Some(_), Some(a)) => names::verbs(root, Some(a)),
        (Some(_), None) => Vec::new(),
    };
    if let Some(script) = scripts.iter().find(|v| v.name == verb) {
        return script_help(script);
    }
    let scope = key.map_or("the root box".to_string(), |k| format!("box {k:?}"));
    let own: Vec<String> = scripts.iter().map(|v| v.name.clone()).collect();
    let typed: Vec<String> = address
        .as_ref()
        .map(|a| names::natural_verbs(root, a).into_keys().collect())
        .unwrap_or_default();
    // A help for a verb that does not exist is a read that finds nothing: it answers with what
    // the box has, as an answer and not a refusal.
    Ok(format!(
        "no verb {verb:?} in {scope}; {}\n",
        verb_lists(&own, &typed)
    ))
}

/// The help of the script verb `script`: its whole module docstring, or that it has none.
pub(super) fn script_help(script: &names::Verb) -> Result<String> {
    let bytes = std::fs::read(&script.path)
        .with_context(|| format!("cannot read {}", script.path.display()))?;
    let doc = names::docstring(&String::from_utf8_lossy(&bytes));
    Ok(if doc.is_empty() {
        format!(
            "{}: no description (the script has no module docstring)\n",
            script.name
        )
    } else {
        format!("{doc}\n")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A checkout with the collection `<key>/<key>` and its verb `verb` holding `text`.
    fn repo_with_script(key: &str, verb: &str, text: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let collection = dir.path().join(format!("docs/boxes/{key}/{key}"));
        std::fs::create_dir_all(&collection).unwrap();
        std::fs::write(
            collection.join("readme.md"),
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open}\ninitial_status: open\n---\n",
        )
        .unwrap();
        let scripts = collection.join("scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(scripts.join(format!("{verb}.py")), text).unwrap();
        dir
    }

    #[test]
    fn the_harness_names_every_core_verb_and_the_count() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let harness = std::fs::read_to_string(root.join(".codescout/harness.md")).unwrap();
        let names: Vec<&str> = CORE.iter().map(|v| v.name).collect();
        assert_eq!(
            names.len(),
            16,
            "harness.md says `sixteen`: update it with CORE"
        );
        let section = harness
            .split("## The core verbs")
            .nth(1)
            .and_then(|s| s.split("\n## ").next())
            .expect("harness.md has a section `The core verbs`");
        assert!(section.contains("sixteen verbs"), "{section}");
        let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
        let (last, rest) = quoted.split_last().unwrap();
        let list = format!("{} and {last}", rest.join(", "));
        assert!(
            section.contains(&format!(
                "sixteen verbs that the binary answers itself: {list}."
            )),
            "harness.md § The core verbs does not list the verbs of CORE as `{list}`"
        );
        assert!(
            section.contains("The sixteen names are reserved"),
            "{section}"
        );
        for name in &names {
            assert!(
                section.contains(&format!("`{name}`")),
                "harness.md § The core verbs does not name `{name}`"
            );
        }
        let add_a_verb = harness
            .split("\n## Add a verb")
            .nth(1)
            .and_then(|s| s.split("\n## ").next())
            .expect("harness.md has a section `Add a verb`");
        assert!(
            add_a_verb.contains("(the sixteen of the card)"),
            "harness.md § Add a verb does not say `(the sixteen of the card)`"
        );
    }

    #[test]
    fn the_card_advertises_entry_tags_without_naming_a_box() {
        assert!(
            CARD.contains("Tags: --tag T --kind K on list/find"),
            "{CARD}"
        );
        assert!(!CARD.contains("frictions"), "{CARD}");
    }

    #[test]
    fn the_card_says_a_linked_worktree_writes_its_own_files() {
        assert!(
            CARD.contains("A linked worktree writes its own files."),
            "{CARD}"
        );
        assert!(!CARD.contains("refuses writes"), "{CARD}");
    }

    // mutation: drop the Codex prefix, or take a Claude id beside a Codex one.
    #[test]
    fn from_ids_maps_a_codex_id_to_its_root_and_two_ids_to_no_session() {
        let codex = Session::from_ids(None, Some("abc-123".into()), None);
        assert_eq!(codex.id.as_deref(), Some("_codex-abc-123"));
        let claude = Session::from_ids(Some("c-1".into()), Some(String::new()), None);
        assert_eq!(claude.id.as_deref(), Some("c-1"));
        assert_eq!(
            Session::from_ids(Some("c-1".into()), Some("abc".into()), None).id,
            None
        );
        assert_eq!(Session::from_ids(None, Some("-bad".into()), None).id, None);
        assert_eq!(Session::from_ids(None, None, None).id, None);
    }

    fn agy(agent: &str, conversation: &str, metadata: Option<&str>) -> Agy {
        Agy::from_vars(
            Some(agent.into()),
            Some(conversation.into()),
            metadata.map(Into::into),
        )
    }

    // mutation: read only the Claude and Codex variables, as before.
    #[test]
    fn an_agy_conversation_is_the_session_when_nothing_else_is_set() {
        let s = Session::from_native(None, None, agy("1", "a0672dc2-1cbe", None), None);
        assert_eq!(s.id.as_deref(), Some("a0672dc2-1cbe"));
    }

    // mutation: let the inherited Claude id win, or count the pair as a conflict. The bug: agy
    // started from a Claude Code shell inherits `CLAUDE_CODE_SESSION_ID`, and its start hook
    // seeded the scratch box under the agy conversation id.
    #[test]
    fn an_agy_session_outranks_an_inherited_claude_or_codex_id() {
        let claude = Session::from_native(Some("c-1".into()), None, agy("1", "agy-1", None), None);
        assert_eq!(claude.id.as_deref(), Some("agy-1"));
        let both = Session::from_native(
            Some("c-1".into()),
            Some("x-2".into()),
            agy("1", "agy-1", None),
            None,
        );
        assert_eq!(both.id.as_deref(), Some("agy-1"));
    }

    // mutation: treat `ANTIGRAVITY_CONVERSATION_ID` alone as an agy session. Without
    // `ANTIGRAVITY_AGENT=1` the variable can be a leftover in a Claude Code shell.
    #[test]
    fn an_agy_conversation_without_the_agent_flag_is_ignored() {
        for agent in ["", "0", "true"] {
            let s = Session::from_native(Some("c-1".into()), None, agy(agent, "agy-1", None), None);
            assert_eq!(s.id.as_deref(), Some("c-1"), "ANTIGRAVITY_AGENT={agent:?}");
        }
        let missing = Agy::from_vars(None, Some("agy-1".into()), None);
        assert_eq!(Session::from_native(None, None, missing, None).id, None);
        let no_conversation = Agy::from_vars(Some("1".into()), None, None);
        let s = Session::from_native(Some("c-1".into()), None, no_conversation, None);
        assert_eq!(s.id.as_deref(), Some("c-1"));
    }

    // mutation: use the subagent's own conversation id. A subagent shares its root's box, as a
    // Claude Code subagent does.
    #[test]
    fn an_agy_subagent_uses_the_root_conversation() {
        let meta = r#"{"rootConversationId":"root-1","other":2}"#;
        let s = Session::from_native(None, None, agy("1", "sub-9", Some(meta)), None);
        assert_eq!(s.id.as_deref(), Some("root-1"));
        // Empty metadata is no metadata: the conversation is the root.
        let s = Session::from_native(None, None, agy("1", "agy-1", Some("")), None);
        assert_eq!(s.id.as_deref(), Some("agy-1"));
    }

    // mutation: fall back to the conversation id, or to the Claude id, when the root is unreadable.
    // A subagent read as its own root would write into a box its root does not own.
    #[test]
    fn unreadable_agy_metadata_gives_no_session_and_never_falls_back() {
        for meta in [
            "not json",
            "[]",
            "{}",
            r#"{"rootConversationId":""}"#,
            r#"{"rootConversationId":7}"#,
        ] {
            let s = Session::from_native(
                Some("c-1".into()),
                None,
                agy("1", "sub-9", Some(meta)),
                None,
            );
            assert_eq!(s.id, None, "{meta}");
        }
    }

    // mutation: accept an id that is not one path component; the id names a directory.
    #[test]
    fn an_agy_id_that_is_not_a_valid_owner_gives_no_session() {
        for id in ["../x", "-bad", "a/b", "a b"] {
            let s = Session::from_native(None, None, agy("1", id, None), None);
            assert_eq!(s.id, None, "{id:?}");
        }
        let meta = r#"{"rootConversationId":"../x"}"#;
        assert_eq!(
            Session::from_native(None, None, agy("1", "sub-9", Some(meta)), None).id,
            None
        );
    }

    #[test]
    fn edit_teaches_status_in_its_usage_summary_and_card_line() {
        let edit = CORE.iter().find(|v| v.name == "edit").unwrap();
        assert!(edit.usage.contains("[--status S]"), "{}", edit.usage);
        assert!(edit.summary.contains("--status S"), "{}", edit.summary);
        assert!(
            edit.summary
                .contains("a status that is not terminal ({\"status\": …} or --status S; a terminal one is `close`)"),
            "{}",
            edit.summary
        );
        assert!(
            CARD.contains("old->new, title, fields, status, tags"),
            "{CARD}"
        );
    }

    #[test]
    fn the_add_and_edit_summaries_name_the_file_contract() {
        for name in ["add", "edit"] {
            let verb = CORE.iter().find(|v| v.name == name).unwrap();
            assert!(
                verb.summary.contains("`files:` contract"),
                "{name}: {}",
                verb.summary
            );
        }
    }

    #[test]
    fn list_help_says_rank_and_sink_order_and_rows_carry_hints() {
        let list = CORE.iter().find(|v| v.name == "list").unwrap();
        assert!(
            list.summary
                .contains("rows carry rank values and ` — hint`; `rank` and `sink` order them"),
            "{}",
            list.summary
        );
    }

    #[test]
    fn the_card_is_at_most_1150_bytes_and_names_every_core_verb() {
        assert!(CARD.len() <= 1150, "the card is {} bytes", CARD.len());
        // A verb is named in the head of an indented card line: the words before the first double
        // space or before ` (`. The read verbs that take an optional key (`decisions`,
        // `timeline`) share one line, and a name that only occurs in the help text of a line
        // (`(codescout box help <verb>)`, a description) does not count.
        for v in CORE {
            let on_a_line = CARD.lines().filter(|l| l.starts_with("  ")).any(|l| {
                let head = l.trim_start().split("  ").next().unwrap_or_default();
                let head = head.split(" (").next().unwrap_or_default();
                head.split_whitespace().any(|w| w == v.name)
            });
            assert!(on_a_line, "the card has no line for {}", v.name);
        }
    }

    // mutation: one line names four verbs and sends all of them to the help of the first.
    #[test]
    fn a_card_line_with_several_verbs_does_not_send_them_all_to_the_help_of_one() {
        for line in CARD.lines().filter(|l| l.starts_with("  ")) {
            let Some(pointed) = line
                .split("(codescout box help ")
                .nth(1)
                .and_then(|rest| rest.split(')').next())
            else {
                continue;
            };
            let head = line.trim_start().split("  ").next().unwrap_or_default();
            let head = head.split(" (").next().unwrap_or_default();
            let verbs: Vec<&str> = head
                .split_whitespace()
                .filter(|w| CORE.iter().any(|v| v.name == *w))
                .collect();
            if verbs.len() > 1 {
                assert_eq!(pointed, "<verb>", "{line:?} names {verbs:?}");
            }
        }
    }

    #[test]
    fn the_core_is_sixteen_verbs_sorted_and_eight_of_them_write() {
        let names: Vec<&str> = CORE.iter().map(|v| v.name).collect();
        assert_eq!(
            names,
            [
                "add",
                "check",
                "close",
                "decisions",
                "edit",
                "end",
                "find",
                "graph",
                "help",
                "list",
                "now",
                "promote",
                "reaffirm",
                "show",
                "supersede",
                "timeline"
            ]
        );
        assert!(is_core("list") && is_core("add") && is_core("close") && !is_core("note"));
        assert_eq!(
            WRITES,
            [
                "add",
                "close",
                "edit",
                "end",
                "now",
                "promote",
                "reaffirm",
                "supersede"
            ]
        );
        assert!(
            WRITES.iter().all(|w| is_core(w)),
            "every write is a core verb"
        );
        assert!(
            is_write("add")
                && is_write("now")
                && is_write("edit")
                && is_write("close")
                && is_write("supersede")
                && is_write("reaffirm")
                && is_write("promote")
                && is_write("end")
                && !is_write("list")
                && !is_write("decisions")
                && !is_write("timeline")
                && !is_write("graph")
        );
    }

    #[test]
    fn the_one_line_core_is_built_from_the_table() {
        assert_eq!(
            core_line(),
            "core: add check close decisions edit end find graph help list now promote reaffirm show supersede timeline (codescout box help)\n"
        );
    }

    #[test]
    fn help_of_a_core_verb_is_its_usage_and_summary() {
        let dir = tempfile::tempdir().unwrap();
        let text = help_text(dir.path(), Some("k"), Some("list")).unwrap();
        assert!(text.contains("codescout box <key> list"), "{text}");
        assert!(text.contains("--status S"), "{text}");
    }
    #[test]
    fn help_of_list_and_find_names_the_tag_flag_and_where_a_tag_comes_from() {
        let dir = tempfile::tempdir().unwrap();
        for verb in ["list", "find"] {
            let text = help_text(dir.path(), Some("k"), Some(verb)).unwrap();
            assert!(text.contains("[--tag T]"), "{verb}: {text}");
            assert!(text.contains("carry the tag T"), "{verb}: {text}");
        }
        let text = help_text(dir.path(), Some("k"), Some("list")).unwrap();
        assert!(text.contains("frontmatter `tags`"), "{text}");
        assert!(text.contains("`codescout doc update`"), "{text}");
        assert!(!text.contains("giving it to an entry"), "{text}");
    }

    #[test]
    fn help_without_a_verb_is_the_card() {
        let dir = tempfile::tempdir().unwrap();
        // In a box: the card alone. At the root: the card and the commands that need no key.
        assert_eq!(help_text(dir.path(), Some("k"), None).unwrap(), CARD);
        assert_eq!(
            help_text(dir.path(), None, None).unwrap(),
            format!("{CARD}{ROOT_HELP}")
        );
        assert!(ROOT_HELP.contains("codescout box new"));
    }
    // mutation: rename, add or drop a verb or a type in a type file or in the typed lines of the
    // help, or give a built-in template another type.
    #[test]
    fn the_typed_help_names_every_core_type_its_verbs_and_the_typed_templates() {
        use std::collections::{BTreeMap, BTreeSet};

        let held: BTreeMap<&str, BTreeSet<&str>> = crate::librarian::lifecycle::types::core_types()
            .iter()
            .map(|t| {
                (
                    t.name.as_str(),
                    t.verbs.keys().map(String::as_str).collect(),
                )
            })
            .collect();
        let typed: BTreeMap<String, String> = crate::cli::boxes::templates::builtin()
            .into_iter()
            .filter_map(|t| Some((t.name, t.extra.get("type")?.as_str()?.to_string())))
            .collect();
        for text in [ROOT_HELP, NEW_USAGE] {
            let after = |head: &str| {
                text.split_once(head)
                    .unwrap_or_else(|| panic!("no {head:?} in {text}"))
                    .1
            };
            let line = after("Their verbs, codescout box <key> <verb> <entry>: ");
            let said: BTreeMap<&str, BTreeSet<&str>> = line
                .split_once(".\n")
                .unwrap()
                .0
                .split("; ")
                .map(|part| {
                    let mut words = part.split(' ');
                    (words.next().unwrap(), words.collect())
                })
                .collect();
            assert_eq!(said, held, "{text}");

            let made = after("Typed collections: codescout box new ");
            let names = made.split_once(' ').unwrap().0.split('|');
            let types = made.split_once("types ").unwrap().1;
            let types = types.split_once(')').unwrap().0.split(", ");
            let said: BTreeMap<String, String> = names
                .zip(types)
                .map(|(name, kind)| (name.to_string(), kind.to_string()))
                .collect();
            assert_eq!(said, typed, "{text}");
        }
    }

    #[test]
    fn root_help_teaches_the_keyless_form() {
        assert!(ROOT_HELP.contains("codescout box add"), "{ROOT_HELP}");
        // Every key-less core verb that acts on the ledger is named, as harness.md and main.rs do.
        assert!(
            ROOT_HELP.contains("codescout box add|list|show|now|close|edit ..."),
            "{ROOT_HELP}"
        );
        assert!(ROOT_HELP.contains("codescout box runtime"), "{ROOT_HELP}");
        assert!(ROOT_HELP.contains("codescout box check"), "{ROOT_HELP}");
        assert!(ROOT_HELP.contains("codescout box new"), "{ROOT_HELP}");
        assert!(
            ROOT_HELP.contains(
                "flags of `box` itself (`--project`, `--json`, `--help`) go before the verb."
            ),
            "{ROOT_HELP}"
        );
        // Only one argument position hands a flag to `box`; the text does not claim it for the rest.
        assert!(!ROOT_HELP.contains("first argument"), "{ROOT_HELP}");
        assert!(!ROOT_HELP.contains("belong to `box`"), "{ROOT_HELP}");
        // The ledger the lines act on is the root ledger the code names.
        assert!(
            ROOT_HELP.contains(super::super::root::ROOT_LEDGER),
            "{ROOT_HELP}"
        );
    }

    // mutation: drop the scratch line from the root help, or put it in the card.
    #[test]
    fn the_root_help_names_the_scratch_verbs_and_the_card_does_not_grow() {
        let dir = tempfile::tempdir().unwrap();
        let line =
            "  codescout box scratch add|list|edit|promote  this session's notes, outside git\n";
        let root = help_text(dir.path(), None, None).unwrap();
        assert!(root.contains(line), "{root}");
        let card = help_text(dir.path(), Some("k"), None).unwrap();
        assert_eq!(card, CARD, "the help of a box is the card alone");
        assert!(!card.contains("box scratch"), "{card}");
    }

    #[test]
    fn help_of_new_is_its_usage_at_the_root_only() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(help_text(dir.path(), None, Some("new")).unwrap(), NEW_USAGE);
        // `new` is reserved at the key position: in a box it is a script verb to look up, and a box
        // that has none answers with the verbs it has.
        let text = help_text(dir.path(), Some("k"), Some("new")).unwrap();
        assert!(text.starts_with("no verb \"new\" in box \"k\""), "{text}");
    }

    #[test]
    fn help_of_a_script_verb_is_its_module_docstring() {
        let dir = repo_with_script(
            "k",
            "note",
            "\"\"\"Files a note.\n\nTakes a title.\nPrints the key.\n\"\"\"\nprint(1)\n",
        );
        let text = help_text(dir.path(), Some("k"), Some("note")).unwrap();
        for line in ["Files a note.", "Takes a title.", "Prints the key."] {
            assert!(text.contains(line), "missing {line:?} in {text:?}");
        }
    }

    #[test]
    fn help_of_a_script_verb_without_a_docstring_says_so() {
        let dir = repo_with_script("k", "note", "print(1)\n");
        let text = help_text(dir.path(), Some("k"), Some("note")).unwrap();
        assert!(
            text.contains("note") && text.contains("no module docstring"),
            "{text}"
        );
    }

    #[test]
    fn help_of_an_unknown_verb_names_the_verbs_of_the_box() {
        let dir = repo_with_script("k", "note", "\"\"\"N.\"\"\"\n");
        // A read that finds nothing answers with what there is: the text, not an error.
        let text = help_text(dir.path(), Some("k"), Some("nope")).unwrap();
        assert!(text.contains("list") && text.contains("note"), "{text}");
        assert!(text.starts_with("no verb \"nope\" in box \"k\""), "{text}");
    }

    // mutation: the help of an unknown verb lists the verbs of the box and leaves out those of its type.
    #[test]
    fn help_of_an_unknown_verb_lists_the_verbs_of_the_type_when_the_box_has_one() {
        let dir = tempfile::tempdir().unwrap();
        let collection = dir.path().join("docs/boxes/bugs/bugs");
        std::fs::create_dir_all(&collection).unwrap();
        std::fs::write(
            collection.join("readme.md"),
            "---\ntitle: Bugs\nlifetime: ledger\ntype: bug\n---\n",
        )
        .unwrap();
        let text = help_text(dir.path(), Some("bugs/bugs"), Some("nope")).unwrap();
        assert!(
            text.starts_with(
                "no verb \"nope\" in box \"bugs/bugs\"; its verbs: none; verbs of its type: fix, \
                 mitigate, take, wontfix; core verbs: add, check, close, "
            ),
            "{text}"
        );
        // A box that names no type has no such part.
        let dir = repo_with_script("k", "note", "\"\"\"N.\"\"\"\n");
        let text = help_text(dir.path(), Some("k"), Some("nope")).unwrap();
        assert!(
            text.starts_with("no verb \"nope\" in box \"k\"; its verbs: note; core verbs: add, "),
            "{text}"
        );
    }

    #[test]
    fn a_script_with_a_core_name_is_not_a_script_verb_for_help() {
        // `list.py` never runs, so its docstring is not the help of `list`.
        let dir = repo_with_script("k", "list", "\"\"\"Shadow text.\"\"\"\n");
        let text = help_text(dir.path(), Some("k"), Some("list")).unwrap();
        assert!(!text.contains("Shadow text."), "{text}");
    }

    #[test]
    fn help_of_check_adds_the_first_line_of_the_box_check_script() {
        let dir = repo_with_script(
            "k",
            "check",
            "\"\"\"Checks the notes.\n\nLong text.\n\"\"\"\nprint(1)\n",
        );
        let text = help_text(dir.path(), Some("k"), Some("check")).unwrap();
        assert!(text.contains("codescout box <key> check"), "{text}");
        assert!(text.contains("Checks the notes."), "{text}");
        assert!(text.contains("check.py"), "{text}");
        assert!(!text.contains("Long text."), "{text}");
    }

    #[test]
    fn help_of_check_without_a_check_script_is_the_core_usage_only() {
        let dir = repo_with_script("k", "note", "\"\"\"N.\"\"\"\n");
        let text = help_text(dir.path(), Some("k"), Some("check")).unwrap();
        let core = CORE.iter().find(|v| v.name == "check").unwrap();
        assert_eq!(text, format!("{}\n  {}\n", core.usage, core.summary));
    }

    #[test]
    fn help_of_check_says_when_check_py_has_no_docstring() {
        let dir = repo_with_script("k", "check", "print(1)\n");
        let text = help_text(dir.path(), Some("k"), Some("check")).unwrap();
        assert!(text.contains("check.py"), "{text}");
        assert!(text.contains("no module docstring"), "{text}");
    }

    #[test]
    fn help_of_check_at_the_root_box_is_the_core_usage_only() {
        // With no key the help is the core usage only, although the key-less `check` runs a
        // `check.py` in `docs/boxes/scripts/` after its findings.
        let dir = tempfile::tempdir().unwrap();
        let scripts = dir.path().join("docs/boxes/scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(scripts.join("check.py"), "\"\"\"Root check.\"\"\"\n").unwrap();
        let text = help_text(dir.path(), None, Some("check")).unwrap();
        let core = CORE.iter().find(|v| v.name == "check").unwrap();
        assert_eq!(text, format!("{}\n  {}\n", core.usage, core.summary));
    }
}
