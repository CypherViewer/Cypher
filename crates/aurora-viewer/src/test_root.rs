//! Separate mutable state for an explicitly launched demo or dedicated live test.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const ENV: &str = "CYPHER_TEST_ROOT";
pub const LIVE_ACCOUNT_ENV: &str = "CYPHER_TEST_ACCOUNT";
const LIVE_MARKER: &str = ".cypher-live-test";

struct TestRoot {
    path: PathBuf,
    account: Option<String>,
}
fn valid_account(account: &str) -> bool {
    !account.is_empty()
        && account.len() <= 64
        && account.trim() == account
        && account
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b' ' || b == b'.' || b == b'_' || b == b'-')
}
fn validated(demo: bool, account: Option<String>, path: PathBuf) -> Option<TestRoot> {
    if !path.is_absolute() || !path.is_dir() {
        return None;
    }
    let path = path.canonicalize().ok()?;
    let account = match (demo, account) {
        (true, None) => None,
        (false, Some(name))
            if valid_account(&name)
                && std::fs::read_to_string(path.join(LIVE_MARKER))
                    .ok()?
                    .trim()
                    .eq_ignore_ascii_case(&name) =>
        {
            Some(name.to_ascii_lowercase())
        }
        _ => return None,
    };
    Some(TestRoot { path, account })
}
fn current() -> Option<&'static TestRoot> {
    if cfg!(test) {
        return None;
    }
    static ROOT: OnceLock<Option<TestRoot>> = OnceLock::new();
    ROOT.get_or_init(|| {
        validated(
            std::env::var_os("AURORA_DEMO").is_some(),
            std::env::var(LIVE_ACCOUNT_ENV).ok(),
            PathBuf::from(std::env::var_os(ENV)?),
        )
    })
    .as_ref()
}
pub fn get() -> Option<&'static Path> {
    current().map(|root| root.path.as_path())
}
pub fn live_account() -> Option<&'static str> {
    current()?.account.as_deref()
}
/// Only the explicitly authorized saved account on the main grid may be read.
/// Writes and removal remain disabled in all isolated test roots.
pub fn saved_account_read_allowed(grid: &str, username: &str) -> bool {
    live_account().is_some_and(|account| grid == aurora_net::login::SL_MAIN_GRID && username.trim().eq_ignore_ascii_case(account))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn root_requires_an_absolute_existing_demo_directory() {
        let existing = std::env::temp_dir();
        assert!(validated(true, None, existing.clone()).is_some());
        assert!(validated(false, None, existing.clone()).is_none());
        assert!(validated(true, None, std::env::current_exe().unwrap()).is_none());
        assert!(validated(true, None, PathBuf::from("relative")).is_none());
        assert!(validated(true, Some("account".into()), existing).is_none());
    }
    #[test]
    fn live_root_requires_matching_explicit_account_marker() {
        let root = std::env::temp_dir().join(format!("cypher-isolated-live-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root).expect("test root");
        assert!(validated(false, Some("Fixture Resident".into()), root.clone()).is_none());
        std::fs::write(root.join(LIVE_MARKER), "Fixture Resident").expect("test marker");
        let result = validated(false, Some("fixture resident".into()), root.clone()).expect("matching root");
        assert_eq!(result.account.as_deref(), Some("fixture resident"));
        assert!(validated(false, Some("other".into()), root.clone()).is_none());
        std::fs::remove_file(root.join(LIVE_MARKER)).expect("remove marker");
        std::fs::remove_dir(root).expect("remove test root");
    }
}
