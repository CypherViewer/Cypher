//! Start the companion viewer installed beside this sidecar.
use folderstorm_mcp::connect::{Scope, Viewer};
use folderstorm_mcp_bridge::{ErrorCode, ToolError, discovery};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

#[derive(Default)]
pub struct Launcher {
    child: Option<Child>,
}

fn options(arguments: &Value) -> Result<(bool, bool), ToolError> {
    let invalid = || {
        ToolError::new(
            ErrorCode::InvalidArguments,
            "viewer_launch accepts demo and login_saved booleans (mutually exclusive)",
        )
    };
    let fields = arguments.as_object().ok_or_else(invalid)?;
    if fields.keys().any(|key| key != "demo" && key != "login_saved") {
        return Err(invalid());
    }
    let flag = |name: &str| fields.get(name).map_or(Ok(false), |value| value.as_bool().ok_or_else(invalid));
    let (demo, login_saved) = (flag("demo")?, flag("login_saved")?);
    if demo && login_saved {
        return Err(invalid());
    }
    Ok((demo, login_saved))
}

fn companion(directory: &Path) -> Option<PathBuf> {
    let names = if cfg!(windows) {
        ["cypher-viewer.exe", "aurora-viewer.exe"]
    } else {
        ["cypher-viewer", "aurora-viewer"]
    };
    names.into_iter().map(|name| directory.join(name)).find(|file| file.is_file())
}

impl Launcher {
    pub fn launch(&mut self, viewer: &Viewer, scope: &Scope, dir: Option<&Path>, arguments: &Value) -> Result<Value, ToolError> {
        let (demo, login_saved) = options(arguments)?;
        if !matches!(scope, Scope::Any) && !matches!(scope, Scope::Profile(name) if name.eq_ignore_ascii_case("main")) {
            return Err(ToolError::new(
                ErrorCode::NotAllowed,
                "viewer_launch starts the main viewer; use an unscoped connector",
            ));
        }
        let list = viewer.list()?;
        if list["count"].as_u64().unwrap_or_default() > 0 {
            return Ok(json!({"started": false, "state": "already_running", "viewers": list["viewers"]}));
        }
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return Ok(json!({"started": false, "state": "starting", "pid": child.id()})),
                Ok(Some(_)) => self.child = None,
                Err(error) => {
                    return Err(ToolError::new(
                        ErrorCode::Failed,
                        format!("Could not check the launched viewer: {error}"),
                    ));
                }
            }
        }
        let own_exe = std::env::current_exe()
            .map_err(|error| ToolError::new(ErrorCode::Unavailable, format!("Cannot locate Cypher installation: {error}")))?;
        let directory = own_exe
            .parent()
            .ok_or_else(|| ToolError::new(ErrorCode::Unavailable, "Cannot locate Cypher installation"))?;
        let executable = companion(directory).ok_or_else(|| {
            ToolError::new(
                ErrorCode::Unavailable,
                "Cypher viewer executable is missing from the sidecar's installation",
            )
        })?;
        let mut command = Command::new(executable);
        command
            .current_dir(directory)
            .arg("--mcp-api")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(dir) = dir {
            command.env(discovery::ENV, dir);
        }
        if demo {
            command.env("AURORA_DEMO", "1").args(["--title", "Cypher MCP demo"]);
        } else {
            command.env_remove("AURORA_DEMO");
            if login_saved {
                command.arg("--login-saved");
            }
        }
        let child = command
            .spawn()
            .map_err(|error| ToolError::new(ErrorCode::Failed, format!("Cannot start Cypher: {error}")))?;
        let pid = child.id();
        self.child = Some(child);
        Ok(json!({"started": true, "state": "starting", "pid": pid, "demo": demo, "login_saved": login_saved}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_requires_explicit_valid_options() {
        assert_eq!(options(&json!({})).unwrap(), (false, false));
        assert_eq!(options(&json!({"demo": true})).unwrap(), (true, false));
        assert!(options(&json!({"demo": true, "login_saved": true})).is_err());
        assert!(options(&json!({"path": "anything"})).is_err());
        assert!(options(&json!({"login_saved": "true"})).is_err());
    }
}
