//! Start the companion viewer installed beside this sidecar.
use folderstorm_mcp::connect::{Scope, Viewer};
use folderstorm_mcp_bridge::{ErrorCode, ToolError, discovery};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

#[derive(Default)]
pub struct Launcher {
    children: std::collections::HashMap<String, Child>,
}

fn options(arguments: &Value) -> Result<(bool, bool, Option<String>), ToolError> {
    let invalid = || {
        ToolError::new(
            ErrorCode::InvalidArguments,
            "Use demo or login_saved. Optional account requires login_saved and an exact saved username.",
        )
    };
    let fields = arguments.as_object().ok_or_else(invalid)?;
    if fields.keys().any(|key| key != "demo" && key != "login_saved" && key != "account") {
        return Err(invalid());
    }
    let flag = |name: &str| fields.get(name).map_or(Ok(false), |value| value.as_bool().ok_or_else(invalid));
    let (demo, login_saved) = (flag("demo")?, flag("login_saved")?);
    if demo && login_saved {
        return Err(invalid());
    }
    let account = fields
        .get("account")
        .map(|value| {
            value
                .as_str()
                .filter(|name| login_saved && valid_account(name))
                .map(str::to_ascii_lowercase)
                .ok_or_else(invalid)
        })
        .transpose()?;
    Ok((demo, login_saved, account))
}

fn valid_account(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.trim() == name
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'.' | b'_'))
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
        let (demo, login_saved, account) = options(arguments)?;
        if !matches!(scope, Scope::Any) && !matches!(scope, Scope::Profile(name) if name.eq_ignore_ascii_case("main")) {
            return Err(ToolError::new(
                ErrorCode::NotAllowed,
                "viewer_launch starts the main viewer; use an unscoped connector",
            ));
        }
        let list = viewer.list()?;
        let key = account.clone().unwrap_or_default();
        self.children.retain(|_, child| !matches!(child.try_wait(), Ok(Some(_))));
        let matches = list["viewers"].as_array().is_some_and(|rows| {
            rows.iter().any(|row| {
                account
                    .as_ref()
                    .is_none_or(|name| row["character"].as_str().is_some_and(|c| c.eq_ignore_ascii_case(name)))
            })
        });
        if matches {
            return Ok(json!({"started": false, "state": "already_running", "viewers": list["viewers"]}));
        }
        if let Some(child) = self.children.get_mut(&key) {
            match child.try_wait() {
                Ok(None) => return Ok(json!({"started": false, "state": "starting", "pid": child.id()})),
                Ok(Some(_)) => {}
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
                if let Some(name) = account {
                    command.arg(format!("--login-saved-account={name}"));
                } else {
                    command.arg("--login-saved");
                }
            }
        }
        let child = command
            .spawn()
            .map_err(|error| ToolError::new(ErrorCode::Failed, format!("Cannot start Cypher: {error}")))?;
        let pid = child.id();
        self.children.insert(key, child);
        Ok(json!({"started": true, "state": "starting", "pid": pid, "demo": demo, "login_saved": login_saved}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_requires_explicit_valid_options() {
        assert_eq!(options(&json!({})).unwrap(), (false, false, None));
        assert_eq!(options(&json!({"demo": true})).unwrap(), (true, false, None));
        assert!(options(&json!({"account":"Test Resident"})).is_err());
        assert!(options(&json!({"login_saved":true,"account":"--grid"})).is_err());
        assert_eq!(
            options(&json!({"login_saved":true,"account":"Test Resident"}))
                .unwrap()
                .2
                .as_deref(),
            Some("test resident")
        );
        assert!(options(&json!({"demo": true, "login_saved": true})).is_err());
        assert!(options(&json!({"path": "anything"})).is_err());
        assert!(options(&json!({"login_saved": "true"})).is_err());
    }
}
