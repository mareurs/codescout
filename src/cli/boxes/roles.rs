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
/// project names it here instead of leaving it to `origin/HEAD`. A missing file, a missing table
/// `[branch]` and a missing `target` hold none. A file that exists but cannot be read or does not
/// parse, and a `[branch]` or `target` that is not a table or a non-empty string, are an error that
/// names [`ROLES_FILE`]: the project said something, and the answer must not fall through to
/// `origin/HEAD` as if it had not.
pub fn target_override(root: &Path) -> anyhow::Result<Option<String>> {
    let text = match std::fs::read_to_string(root.join(ROLES_FILE)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => anyhow::bail!("{ROLES_FILE} cannot be read: {e}"),
    };
    let table = toml::from_str::<toml::Table>(&text)
        .map_err(|e| anyhow::anyhow!("{ROLES_FILE} does not parse: {}", e.message()))?;
    let Some(branch) = table.get("branch") else {
        return Ok(None);
    };
    let toml::Value::Table(branch) = branch else {
        anyhow::bail!("{ROLES_FILE}: [branch] is not a table");
    };
    let Some(target) = branch.get("target") else {
        return Ok(None);
    };
    match target.as_str().map(str::trim) {
        Some(name) if !name.is_empty() => Ok(Some(name.to_string())),
        _ => {
            anyhow::bail!("{ROLES_FILE}: [branch] target is not a branch name (a non-empty string)")
        }
    }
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
    // mutation: `target_override` reads table `[roles]`, or returns a value that is not a string.
    #[test]
    fn the_target_override_is_the_string_of_table_branch() {
        let dir = repo("[branch]\ntarget = \" dev \"\n[roles]\ntarget = \"a/b\"\n");
        assert_eq!(target_override(dir.path()).unwrap().as_deref(), Some("dev"));
        for none in [
            "[roles]\ntarget = \"a/b\"\n",
            "[branch]\nother = \"dev\"\n",
            "",
        ] {
            assert_eq!(target_override(repo(none).path()).unwrap(), None, "{none}");
        }
        assert_eq!(
            target_override(tempfile::tempdir().unwrap().path()).unwrap(),
            None
        );
    }

    // mutation: `target_override` turns a file that does not parse, or a value that is no branch
    // name, into "no override", so the resolver falls through to `origin/HEAD` and says so.
    #[test]
    fn a_roles_file_that_says_something_unreadable_is_an_error_naming_the_file() {
        for bad in [
            "not toml at all [",
            "[branch]\ntarget = 3\n",
            "[branch]\ntarget = \"\"\n",
            "branch = \"dev\"\n",
        ] {
            let err = target_override(repo(bad).path()).unwrap_err().to_string();
            assert!(err.contains(ROLES_FILE), "{bad}: {err}");
        }
        let err = target_override(repo("not toml at all [").path())
            .unwrap_err()
            .to_string();
        assert!(err.contains("does not parse"), "{err}");
        // A roles file that is a folder cannot be read: that is not "no file".
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(ROLES_FILE)).unwrap();
        let err = target_override(dir.path()).unwrap_err().to_string();
        assert!(
            err.contains(ROLES_FILE) && err.contains("cannot be read"),
            "{err}"
        );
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
