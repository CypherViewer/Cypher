//! A separate mutable state root for an explicitly launched offline demo.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const ENV: &str = "CYPHER_TEST_ROOT";

fn validated(demo: bool, path: PathBuf) -> Option<PathBuf> {
    if !demo || !path.is_absolute() || !path.is_dir() {
        return None;
    }
    path.canonicalize().ok()
}

pub fn get() -> Option<&'static Path> {
    if cfg!(test) {
        return None;
    }
    static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
    ROOT.get_or_init(|| validated(std::env::var_os("AURORA_DEMO").is_some(), PathBuf::from(std::env::var_os(ENV)?)))
        .as_deref()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_requires_an_absolute_existing_demo_directory() {
        let existing = std::env::temp_dir();
        assert!(validated(true, existing.clone()).is_some());
        assert!(validated(false, existing.clone()).is_none());
        assert!(validated(true, std::env::current_exe().unwrap()).is_none());
        assert!(validated(true, PathBuf::from("relative")).is_none());
    }
}
