//! Read the web supervisor's saved waypoint snapshots. Owner and location
//! always come from this login and the host, never from the MCP arguments.
//! No operation here can start a walk or change the stored routes.
use super::{App, Screen};
use crossbeam_channel::{Receiver, TryRecvError};
use folderstorm_mcp_bridge::{ErrorCode, ToolError, server::Pending};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::PathBuf;
use uuid::Uuid;

const LIMIT: u64 = 524288;

type Reply = Result<Value, ToolError>;

pub(super) struct Query {
    login: Uuid,
    call: Pending,
    answer: Receiver<Reply>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Library {
    version: u8,
    routes: Vec<Route>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Route {
    name: String,
    points: Vec<Point>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Point {
    region: String,
    label: String,
    position: [f64; 3],
    #[serde(default, deserialize_with = "grid", skip_serializing_if = "Option::is_none")]
    grid: Option<[u16; 2]>,
}

// A missing grid is valid until map lookup. A supplied grid must be a pair.
fn grid<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Option<[u16; 2]>, D::Error> {
    <[u16; 2]>::deserialize(input).map(Some)
}

fn text(value: &str, limit: usize) -> bool {
    value.encode_utf16().count() <= limit && !value.bytes().any(|b| b < 32 || b == 127)
}

fn named(value: &str) -> bool {
    !value.trim().is_empty() && text(value, 64)
}

fn unavailable() -> ToolError {
    ToolError::new(ErrorCode::Unavailable, "Saved waypoint sets are unavailable")
}

fn requested(args: &Value) -> Result<Option<String>, ToolError> {
    if let Some(args) = args.as_object() {
        if args.is_empty() {
            return Ok(None);
        }
        if args.len() == 1
            && let Some(name) = args.get("name").and_then(Value::as_str).filter(|s| named(s))
        {
            return Ok(Some(name.to_owned()));
        }
    }
    Err(ToolError::new(
        ErrorCode::InvalidArguments,
        "Supply one exact waypoint set name or omit name",
    ))
}

fn project(bytes: &[u8], name: Option<&str>) -> Reply {
    let library: Library = serde_json::from_slice(bytes).map_err(|_| unavailable())?;
    if library.version != 1 || library.routes.len() > 32 {
        return Err(unavailable());
    }
    let mut names = HashSet::new();
    let mut summaries = Vec::new();
    let mut selected = None;
    for route in library.routes {
        if !named(&route.name)
            || !names.insert(route.name.trim().to_lowercase())
            || !(1..=32).contains(&route.points.len())
            || !route.points.iter().all(|p| {
                let [x, y, z] = p.position;
                named(&p.region)
                    && text(&p.label, 48)
                    && (0.0..256.0).contains(&x)
                    && (0.0..256.0).contains(&y)
                    && (0.0..=4096.0).contains(&z)
            })
        {
            return Err(unavailable());
        }
        if name.is_none() {
            summaries.push(json!({"name":route.name,"count":route.points.len()}));
        } else if name == Some(route.name.as_str()) {
            selected = Some(route);
        }
    }
    if name.is_none() {
        return Ok(json!({"routes":summaries}));
    }
    selected
        .map(|route| json!({"route":route}))
        .ok_or_else(|| ToolError::new(ErrorCode::NotFound, "Waypoint set not found"))
}

fn filename(profile: &str, owner: &str) -> Result<String, ToolError> {
    if !(1..=32).contains(&profile.len())
        || profile.starts_with('-')
        || !profile.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(unavailable());
    }
    let hash: String = Sha256::digest(owner.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("routes-{profile}-{hash}.json"))
}

fn read(owner: &str, name: Option<&str>) -> Reply {
    let home = std::env::var_os("CYPHER_ROUTE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(unavailable)?;
    let profile = std::env::var("CYPHER_DESKTOP_PROFILE").map_err(|_| unavailable())?;
    let path = home.join(filename(&profile, owner)?);
    let directory = home.symlink_metadata().map_err(|_| unavailable())?;
    if !directory.is_dir() || directory.mode() & 0o077 != 0 {
        return Err(unavailable());
    }
    // The supervisor atomically replaces owner-only files. Keep one inode
    // throughout this read, refuse links and never wait on a pipe.
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return project(br#"{"version":1,"routes":[]}"#, name),
        Err(_) => return Err(unavailable()),
    };
    let info = file.metadata().map_err(|_| unavailable())?;
    if !info.is_file() || info.uid() != directory.uid() || info.mode() & 0o077 != 0 || info.len() > LIMIT {
        return Err(unavailable());
    }
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes).map_err(|_| unavailable())?;
    if bytes.len() as u64 > LIMIT {
        return Err(unavailable());
    }
    project(&bytes, name)
}

impl App {
    fn assistant_route_login(&self) -> Result<Uuid, ToolError> {
        if !crate::mcp_bridge::assistant_read_enabled() || self.settings.rlva_enabled {
            return Err(ToolError::new(ErrorCode::PermissionDenied, "Waypoint access disabled"));
        }
        if self.hosted.is_none() || !matches!(self.screen, Screen::World) || (!self.demo && (!self.agni() || self.world.agent_id.is_nil()))
        {
            return Err(ToolError::new(ErrorCode::NotReady, "A hosted world session is required"));
        }
        self.hosted_scope()
            .ok_or_else(|| ToolError::new(ErrorCode::NotReady, "No active login"))
    }

    pub(super) fn assistant_routes(&mut self, call: Pending) {
        if call.ask {
            return call.answer(Err(ToolError::new(ErrorCode::PermissionDenied, "Waypoint read approval required")));
        }
        if self.route_query.is_some() {
            return call.answer(Err(ToolError::new(ErrorCode::Busy, "Another waypoint query is pending")));
        }
        let login = match self.assistant_route_login() {
            Ok(id) => id,
            Err(e) => return call.answer(Err(e)),
        };
        let name = match requested(&call.arguments) {
            Ok(name) => name,
            Err(e) => return call.answer(Err(e)),
        };
        let owner = if self.demo {
            "demo".to_owned()
        } else {
            format!("agni:{}", self.world.agent_id)
        };
        let (send, answer) = crossbeam_channel::bounded(1);
        let job = std::thread::Builder::new().name("cypher-route-reader".into()).spawn(move || {
            let _ = send.send(read(&owner, name.as_deref()));
        });
        if job.is_err() {
            return call.answer(Err(unavailable()));
        }
        self.route_query = Some(Query { login, call, answer });
    }

    pub(super) fn poll_assistant_routes(&mut self) {
        let Some(query) = self.route_query.take() else { return };
        let result = match query.answer.try_recv() {
            Ok(data) => data,
            Err(TryRecvError::Empty) => {
                self.route_query = Some(query);
                return;
            }
            Err(TryRecvError::Disconnected) => Err(unavailable()),
        };
        query.call.answer(match self.assistant_route_login() {
            Ok(login) if login == query.login => result,
            Ok(_) => Err(ToolError::new(ErrorCode::SessionChanged, "The active login changed")),
            Err(e) => Err(e),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosted_route_summaries_exclude_positions_and_use_exact_names() {
        let bytes = br#"{"version":1,"routes":[{"name":"Walk","points":[{"position":[0,255.99,4096],"region":"Demo","label":"Start"}]}]}"#;
        assert_eq!(
            project(bytes, None).expect("summary"),
            json!({"routes":[{"name":"Walk","count":1}]})
        );
        let detail = project(bytes, Some("Walk")).expect("detail");
        assert_eq!(detail["route"]["points"][0]["label"], "Start");
        assert!(detail["route"]["points"][0].get("grid").is_none());
        assert!(project(bytes, Some("walk")).is_err());
        assert_eq!(
            filename("test", "demo").expect("file"),
            "routes-test-2a97516c354b68848cdbd8f54a226a0a55b21ed138e207ad6c5cbb9c00aa5aea.json"
        );
    }

    #[test]
    fn hosted_routes_refuse_unknown_fields_and_invalid_snapshots() {
        assert!(requested(&json!({"profile":"other"})).is_err());
        assert!(requested(&json!({"name":"Walk","run":true})).is_err());
        assert!(filename("../another", "demo").is_err());
        let p = json!({"position":[2,3,4],"region":"Demo","grid":[1,2],"label":""});
        let mut route = json!({"name":"Test","points":[p.clone()]});
        let document = |r: &Value| json!({"version":1,"routes":[r]}).to_string();
        assert!(project(document(&route).as_bytes(), Some("Test")).is_ok());
        for (key, v) in [
            ("grid", Value::Null),
            ("position", json!([256, 0, 42])),
            ("unknown", json!("secret")),
            ("label", json!("x".repeat(49))),
        ] {
            route["points"][0] = p.clone();
            route["points"][0][key] = v;
            assert!(project(document(&route).as_bytes(), None).is_err());
        }
    }
}
