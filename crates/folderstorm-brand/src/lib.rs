//! Cypher's MCP identity, adapted from Folderstorm2's product identity crate.

pub const PROFILE_RAISE_REQUEST: &str = "cypher:raise-profile";
pub const SESSION_HOST_FILE: &str = "session-host.json";
pub const SESSION_HOST_LOCK: &str = "session-host.lock";
pub const PRODUCT: &str = "Cypher";
pub const SLUG: &str = "cypher";
pub const PROFILES_FOLDER: &str = "profiles";
pub const SESSION_PIPE_PREFIX: &str = "cypher-session-";

pub fn project_dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("org", "Cypher", "CypherViewer")
}
