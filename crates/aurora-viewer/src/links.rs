//! Project links used by the viewer. Unconfigured links are omitted and no
//! news is fetched.

/// Source code repository (GitHub page).
pub const GITHUB: &str = "https://github.com/CypherViewer/Cypher";
/// Issue template chooser, opened in the browser by "Report a bug" (login
/// screen, top bar, Help menu) and by the crash window.
pub const NEW_ISSUE: &str = "https://github.com/CypherViewer/Cypher/issues/new/choose";
/// The initial release quick-start, linked from Help and available in the packaged docs.
pub const WIKI: &str = "https://github.com/CypherViewer/Cypher/blob/main/docs/QUICKSTART.md";
/// The privacy policy on the website (Preferences › Privacy › Your data).
pub const PRIVACY_POLICY: &str = "";
/// News feed: this folder of `main`, hand-edited Markdown files, one
/// `<language>.md` per UI language (`news/` at the repository root). The
/// viewer keeps what it read in its cache as a JSON array of
/// `{"date", "title", "summary", "url"}`.
pub const NEWS_FEED: &str = "";
/// Files of the source repository as GitHub serves them unrendered; a branch
/// name and a path follow.
pub const RAW_FILES: &str = "https://raw.githubusercontent.com/CypherViewer/Cypher/";
