//! The rig set and the profiles those rigs point at.
//!
//! A rig is a file and a profile is a file, and once the install has written
//! them they only live in the state directory (`~/.keelson`). Nothing inside
//! the window can create them. So a state directory somebody emptied — or a
//! rig deleted while the rest of the app is fine — left the app with no rig to
//! build an engine from, and the failure page offered three buttons that each
//! retried the same failing call. That is the "Keelson will not open" state
//! (ADR 0086).
//!
//! The files ship with the app: bundled resources in a packaged install, the
//! repository itself when the app runs from the source tree. They are written
//! back only where a file is missing, so a rig somebody edited, or deleted on
//! purpose, stays as they left it.

use std::fs;
use std::path::{Path, PathBuf};

/// The two directories of the state directory this module keeps.
pub const RIGS: &str = "rigs";
pub const PROFILES: &str = "profiles";

/// Where an install's own copy may live, in the order that wins: the bundled
/// resources, then the repository a source run was built in.
pub fn roots(resource_dir: Option<PathBuf>) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = resource_dir.into_iter().collect();
    // A packaged install has no source tree; this path simply does not exist
    // there and is skipped.
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if source.is_dir() && !roots.iter().any(|root| root == &source) {
        roots.push(source);
    }
    roots
}

/// Writes the rig set and the profiles into `state`. Returns how many files it
/// had to write; zero means the state directory already held everything.
pub fn install(state: &Path, roots: &[PathBuf]) -> usize {
    let rigs = install_dir(RIGS, state, roots);
    let profiles = install_dir(PROFILES, state, roots);
    rigs + profiles
}

/// Writes only the profiles into `state`. A rig that is still listed can lose
/// the profile it points at, and then the engine cannot be built from a rig
/// the window shows.
pub fn install_profiles(state: &Path, roots: &[PathBuf]) -> usize {
    install_dir(PROFILES, state, roots)
}

/// The first root that supplies any file wins, so two versions of the rig set
/// never mix inside one state directory.
fn install_dir(name: &str, state: &Path, roots: &[PathBuf]) -> usize {
    for root in roots {
        let written = copy_missing(&root.join(name), &state.join(name));
        if written > 0 {
            return written;
        }
    }
    0
}

/// Copies every file under `from` into `into`, keeping the tree. A file that is
/// already there is left alone, a missing directory is created, and a single
/// failure does not stop the rest. Returns the number of files written.
fn copy_missing(from: &Path, into: &Path) -> usize {
    let Ok(entries) = fs::read_dir(from) else {
        return 0;
    };
    let mut written = 0;
    for entry in entries.flatten() {
        let source = entry.path();
        let destination = into.join(entry.file_name());
        if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            written += copy_missing(&source, &destination);
            continue;
        }
        if destination.exists() {
            continue;
        }
        if let Some(parent) = destination.parent() {
            if fs::create_dir_all(parent).is_err() {
                continue;
            }
        }
        if fs::copy(&source, &destination).is_ok() {
            written += 1;
        }
    }
    written
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::{copy_missing, install};

    fn root_with_rig(dir: &Path) {
        let rigs = dir.join("rigs");
        let profiles = dir.join("profiles");
        fs::create_dir_all(&rigs).expect("a rigs directory");
        fs::create_dir_all(profiles.join("prompts")).expect("a prompts directory");
        fs::write(
            rigs.join("coding-live.toml"),
            "name = \"coding-live\"\ntitle = \"Coding\"\nprofile = \"../profiles/coding-live.toml\"\n",
        )
        .expect("a rig");
        fs::write(
            profiles.join("coding-live.toml"),
            "[profile]\nname = \"x\"\n",
        )
        .expect("a profile");
        fs::write(profiles.join("prompts").join("coding.md"), "you code").expect("a prompt");
    }

    #[test]
    fn an_empty_state_directory_gets_the_rig_set_and_the_prompts() {
        let source = tempfile::TempDir::new().expect("a temp dir");
        let state = tempfile::TempDir::new().expect("a temp dir");
        root_with_rig(source.path());

        let written = install(state.path(), &[source.path().to_path_buf()]);

        assert_eq!(written, 3);
        assert!(state.path().join("rigs").join("coding-live.toml").is_file());
        assert!(state
            .path()
            .join("profiles")
            .join("prompts")
            .join("coding.md")
            .is_file());
    }

    #[test]
    fn a_rig_somebody_edited_is_not_overwritten() {
        let source = tempfile::TempDir::new().expect("a temp dir");
        let state = tempfile::TempDir::new().expect("a temp dir");
        root_with_rig(source.path());
        let kept = state.path().join("rigs").join("coding-live.toml");
        fs::create_dir_all(kept.parent().expect("a parent")).expect("a rigs directory");
        fs::write(&kept, "mine").expect("an edited rig");

        let written = install(state.path(), &[source.path().to_path_buf()]);

        // The profile and its prompt are still missing; the rig is untouched.
        assert_eq!(written, 2);
        assert_eq!(fs::read_to_string(&kept).expect("the rig"), "mine");
    }

    #[test]
    fn a_root_without_a_rig_set_writes_nothing() {
        let source = tempfile::TempDir::new().expect("a temp dir");
        let state = tempfile::TempDir::new().expect("a temp dir");

        assert_eq!(install(state.path(), &[source.path().to_path_buf()]), 0);
        assert!(!state.path().join("rigs").exists());
    }

    #[test]
    fn the_first_root_that_supplies_files_wins() {
        let first = tempfile::TempDir::new().expect("a temp dir");
        let second = tempfile::TempDir::new().expect("a temp dir");
        let state = tempfile::TempDir::new().expect("a temp dir");
        fs::create_dir_all(first.path().join("rigs")).expect("a rigs directory");
        fs::write(first.path().join("rigs").join("one.toml"), "rig").expect("a rig");
        fs::create_dir_all(second.path().join("rigs")).expect("a rigs directory");
        fs::write(second.path().join("rigs").join("two.toml"), "rig").expect("a rig");

        install(
            state.path(),
            &[first.path().to_path_buf(), second.path().to_path_buf()],
        );

        assert!(state.path().join("rigs").join("one.toml").is_file());
        assert!(!state.path().join("rigs").join("two.toml").exists());
    }

    #[test]
    fn a_source_that_is_gone_is_skipped() {
        let state = tempfile::TempDir::new().expect("a temp dir");

        assert_eq!(copy_missing(Path::new("no-such-dir"), state.path()), 0);
    }
}
