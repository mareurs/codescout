//! Roles: a project places a tool's box where it wants without changing the tool.
//!
//! A skill files into a bare key such as `recon` (`codescout box recon add`, `codescout box new
//! <template> recon`). `.codescout/box/roles.toml` maps such a key to the address a project
//! chose:
//!
//! ```toml
//! [roles]
//! recon = "codescout/recon"
//! hygiene = "codescout/hygiene"
//! ```
//!
//! [`apply`] rewrites the key of a call once, before the dispatch reads it, as
//! [`super::root::root_form`] does. A live box of the key wins over its role, so a project that
//! has not moved the box yet keeps working; a value that is not an address of two plain names is
//! left out.

use std::collections::BTreeMap;
use std::path::Path;

use super::BoxArgs;
use crate::librarian::lifecycle::address::{parse_target, Target};
use crate::librarian::lifecycle::box_folder::box_keys;

/// The file that holds the roles, repo-relative.
pub const ROLES_FILE: &str = ".codescout/box/roles.toml";

/// The role name and its address for each valid line of `[roles]`. A missing or unreadable file, or
/// one that is not TOML, holds none.
pub fn load(root: &Path) -> BTreeMap<String, String> {
    let Ok(text) = std::fs::read_to_string(root.join(ROLES_FILE)) else {
        return BTreeMap::new();
    };
    let Ok(table) = toml::from_str::<toml::Table>(&text) else {
        return BTreeMap::new();
    };
    let Some(toml::Value::Table(roles)) = table.get("roles") else {
        return BTreeMap::new();
    };
    roles
        .iter()
        .filter_map(|(name, value)| {
            let address = value.as_str()?;
            let plain = matches!(parse_target(name), Ok(Target::Bare(_)));
            let target = matches!(parse_target(address), Ok(Target::Address(_)));
            (plain && target).then(|| (name.clone(), address.to_string()))
        })
        .collect()
}

/// The override `target` of table `[branch]`: the branch finished work merges into, when the
/// project names it here instead of leaving it to `origin/HEAD`. A missing or unreadable file, a
/// file that is not TOML, and a value that is not a non-empty string hold none.
pub fn target_override(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join(ROLES_FILE)).ok()?;
    let table = toml::from_str::<toml::Table>(&text).ok()?;
    let toml::Value::Table(branch) = table.get("branch")? else {
        return None;
    };
    let name = branch.get("target")?.as_str()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// `args` with a role in the key slot replaced by its address; for `new`, the role in the target
/// slot. A call with no role, or whose key a live box holds, is returned as it came.
pub fn apply(mut args: BoxArgs, root: &Path) -> BoxArgs {
    let roles = load(root);
    if roles.is_empty() {
        return args;
    }
    let live = |name: &str| box_keys(root).iter().any(|k| k.as_str() == name);
    let Some(key) = args.key.clone() else {
        return args;
    };
    if key == "new" {
        if let Some(target) = args.args.first_mut() {
            if let Some(address) = roles.get(target.as_str()).filter(|_| !live(target)) {
                *target = address.clone();
            }
        }
    } else if let Some(address) = roles.get(&key).filter(|_| !live(&key)) {
        args.key = Some(address.clone());
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(key: &str, verb: &str, rest: &[&str]) -> BoxArgs {
        BoxArgs {
            key: Some(key.into()),
            verb: Some(verb.into()),
            args: rest.iter().map(|s| s.to_string()).collect(),
            project: None,
            json: false,
            help: false,
            root_form: false,
        }
    }

    fn repo(roles: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(ROLES_FILE);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, roles).unwrap();
        dir
    }

    const RECON: &str = "[roles]\nrecon = \"codescout/recon\"\n";

    // mutation: `apply` returns `args` unchanged.
    #[test]
    fn a_role_in_the_key_slot_becomes_its_address() {
        let dir = repo(RECON);
        let out = apply(call("recon", "add", &["--title", "t"]), dir.path());
        assert_eq!(out.key.as_deref(), Some("codescout/recon"));
        assert_eq!(out.verb.as_deref(), Some("add"));
        assert_eq!(out.args, ["--title", "t"]);
    }

    // mutation: `apply` leaves the target of `new` alone.
    #[test]
    fn a_role_in_the_target_of_new_becomes_its_address() {
        let dir = repo(RECON);
        let out = apply(
            call("new", "recon-box", &["recon", "--title", "T"]),
            dir.path(),
        );
        assert_eq!(out.key.as_deref(), Some("new"));
        assert_eq!(out.args, ["codescout/recon", "--title", "T"]);
    }

    // mutation: `apply` does not ask whether a live box holds the key.
    #[test]
    fn a_live_box_of_the_key_wins_over_its_role() {
        let dir = repo(RECON);
        let readme = dir.path().join("docs/boxes/recon/readme.md");
        std::fs::create_dir_all(readme.parent().unwrap()).unwrap();
        std::fs::write(readme, "---\nkind: box\ntitle: Recon\n---\n").unwrap();
        let out = apply(call("recon", "add", &[]), dir.path());
        assert_eq!(out.key.as_deref(), Some("recon"));
    }

    #[test]
    fn a_key_that_is_no_role_and_a_repository_with_no_file_are_left_alone() {
        let dir = repo(RECON);
        assert_eq!(
            apply(call("bugs", "list", &[]), dir.path()).key.as_deref(),
            Some("bugs")
        );
        let none = tempfile::tempdir().unwrap();
        assert_eq!(
            apply(call("recon", "add", &[]), none.path()).key.as_deref(),
            Some("recon")
        );
    }

    // mutation: `target_override` reads table `[roles]`, or returns a value that is not a string.
    #[test]
    fn the_target_override_is_the_string_of_table_branch() {
        let dir = repo("[branch]\ntarget = \" dev \"\n[roles]\ntarget = \"a/b\"\n");
        assert_eq!(target_override(dir.path()).as_deref(), Some("dev"));
        for none in [
            "[roles]\ntarget = \"a/b\"\n",
            "[branch]\ntarget = 3\n",
            "[branch]\ntarget = \"\"\n",
            "[branch]\nother = \"dev\"\n",
            "not toml at all [",
        ] {
            assert_eq!(target_override(repo(none).path()), None, "{none}");
        }
        assert_eq!(target_override(tempfile::tempdir().unwrap().path()), None);
    }

    #[test]
    fn a_line_that_is_not_an_address_is_left_out() {
        let dir = repo(
            "[roles]\nrecon = \"codescout\"\nhygiene = 3\n\"a/b\" = \"c/d\"\npika = \"x/y/\"\nkept = \"a/b\"\n",
        );
        let loaded: Vec<_> = load(dir.path()).into_iter().collect();
        assert_eq!(loaded, [("kept".to_string(), "a/b".to_string())]);
        let dir = repo("not toml at all [");
        assert!(load(dir.path()).is_empty());
    }
}
