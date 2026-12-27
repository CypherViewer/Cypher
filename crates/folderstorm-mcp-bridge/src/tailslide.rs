//! A real offline LSL compiler shared by the sidecar and demo viewer.
//! The compiler is the separately built, pinned Second Life Tailslide CLI.
//! It only receives local source bytes and cannot run a compiled script.

use crate::{ErrorCode, ToolError};
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const REVISION: &str = "f950e066863f215c2d22c66fc9498b12d4387b7f";
pub const MAX_SOURCE_BYTES: usize = 256 * 1024;
const MAX_DIAGNOSTICS: usize = 128 * 1024;
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    Mono,
    Lso,
}

impl Target {
    pub fn name(self) -> &'static str {
        match self {
            Self::Mono => "mono",
            Self::Lso => "lso",
        }
    }

    fn flag(self) -> &'static str {
        match self {
            Self::Mono => "--mono-compile",
            Self::Lso => "--lso-compile",
        }
    }
}

#[derive(Debug)]
pub struct CompileResult {
    pub compiled: bool,
    pub errors: usize,
    pub warnings: usize,
    pub diagnostics: Vec<String>,
    pub artifact_bytes: Option<u64>,
}

fn failure(message: impl Into<String>) -> ToolError {
    ToolError::new(ErrorCode::Failed, message)
}

/// Installed releases carry the compiler beside the viewer and the sidecar.
/// Cargo's target/debug and target/release can also use target/tailslide.
fn compiler_path() -> Result<PathBuf, ToolError> {
    let exe = std::env::current_exe().map_err(|_| failure("cannot locate Cypher's executable"))?;
    let parent = exe.parent().ok_or_else(|| failure("cannot locate Cypher's installation"))?;
    let name = if cfg!(windows) { "tailslide.exe" } else { "tailslide" };
    let installed = parent.join(name);
    if installed.is_file() {
        return Ok(installed);
    }
    if matches!(parent.file_name().and_then(|name| name.to_str()), Some("debug" | "release"))
        && let Some(root) = parent.parent()
    {
        let built = root.join("tailslide").join(name);
        if built.is_file() {
            return Ok(built);
        }
    }
    Err(ToolError::new(
        ErrorCode::Unavailable,
        "Tailslide is missing from this Cypher installation. Reinstall Cypher or build it with scripts/build-tailslide.ps1.",
    ))
}

/// A build without the external compiler is possible for developers, but is
/// never reported as a successful local compile.
pub fn available() -> bool {
    compiler_path().is_ok()
}

pub fn compile(source: &str, target: Target) -> Result<CompileResult, ToolError> {
    validate_source(source)?;
    compile_with(&compiler_path()?, source, target)
}

fn validate_source(source: &str) -> Result<(), ToolError> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(ToolError::new(ErrorCode::TooLarge, "LSL source exceeds 256 KiB"));
    }
    if source.contains('\0') {
        return Err(ToolError::new(ErrorCode::InvalidArguments, "LSL source contains a NUL byte"));
    }
    Ok(())
}

fn compile_with(compiler: &Path, source: &str, target: Target) -> Result<CompileResult, ToolError> {
    let scratch = tempfile::tempdir().map_err(|e| failure(format!("cannot create compiler workspace: {e}")))?;
    let src = scratch.path().join("source.lsl");
    let artifact = scratch.path().join("compiled.bin");
    let diagnostics = scratch.path().join("diagnostics.txt");
    fs::write(&src, source.as_bytes()).map_err(|e| failure(format!("cannot write compiler source: {e}")))?;
    let stderr = File::create(&diagnostics).map_err(|e| failure(format!("cannot prepare compiler diagnostics: {e}")))?;
    let mut command = Command::new(compiler);
    // Relative ASCII paths work even on Windows installations whose temporary
    // directory contains Unicode. No argument is interpreted by a shell.
    command
        .current_dir(scratch.path())
        .args(["--lint", target.flag(), "compiled.bin", "source.lsl"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(stderr));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(|e| failure(format!("cannot launch Tailslide: {e}")))?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < TIMEOUT => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ToolError::new(ErrorCode::Timeout, "Tailslide compilation exceeded 10 seconds"));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failure(format!("cannot wait for Tailslide: {e}")));
            }
        }
    };
    let mut report = Vec::new();
    File::open(&diagnostics)
        .and_then(|file| file.take(MAX_DIAGNOSTICS as u64 + 1).read_to_end(&mut report))
        .map_err(|e| failure(format!("cannot read Tailslide diagnostics: {e}")))?;
    if report.len() > MAX_DIAGNOSTICS {
        return Err(ToolError::new(ErrorCode::TooLarge, "Tailslide diagnostics exceeded 128 KiB"));
    }
    let report = String::from_utf8_lossy(&report);
    let (errors, warnings, diagnostics) = parse_report(&report)?;
    let artifact_bytes = if errors == 0 && status.success() {
        let metadata = fs::metadata(&artifact).map_err(|e| failure(format!("Tailslide emitted no artifact: {e}")))?;
        if metadata.len() == 0 {
            return Err(failure("Tailslide emitted an empty artifact"));
        }
        Some(metadata.len())
    } else if errors > 0 && status.code().is_some() {
        None
    } else {
        return Err(failure(format!("Tailslide failed unexpectedly: {status}")));
    };
    Ok(CompileResult {
        compiled: artifact_bytes.is_some(),
        errors,
        warnings,
        diagnostics,
        artifact_bytes,
    })
}

fn parse_report(report: &str) -> Result<(usize, usize, Vec<String>), ToolError> {
    let mut diagnostics = Vec::new();
    let mut totals = None;
    for line in report.lines().map(str::trim) {
        if let Some(summary) = line.strip_prefix("TOTAL:: Errors: ") {
            totals = summary
                .split_once("Warnings: ")
                .and_then(|(errors, warnings)| Some((errors.trim().parse().ok()?, warnings.trim().parse().ok()?)));
        } else if !line.is_empty() {
            diagnostics.push(line.to_owned());
        }
    }
    let (errors, warnings) = totals.ok_or_else(|| failure("Tailslide returned no diagnostic summary"))?;
    Ok((errors, warnings, diagnostics))
}

/// MCP input schema, kept here beside actual validation.
pub fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "source": {"type": "string", "description": "Complete raw Linden Scripting Language source, at most 256 KiB."},
            "target": {"type": "string", "enum": ["mono", "lso"], "default": "mono", "description": "Mono CIL or legacy LSO bytecode compilation."}
        },
        "required": ["source"],
        "additionalProperties": false
    })
}

pub fn check(arguments: Value) -> Result<Value, ToolError> {
    let args = arguments
        .as_object()
        .ok_or_else(|| ToolError::new(ErrorCode::InvalidArguments, "arguments must be an object"))?;
    if args.keys().any(|key| key != "source" && key != "target") {
        return Err(ToolError::new(ErrorCode::InvalidArguments, "unknown lsl_compile argument"));
    }
    let source = args
        .get("source")
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::new(ErrorCode::InvalidArguments, "source must be a string"))?;
    let target = match args.get("target").map(Value::as_str) {
        None | Some(Some("mono")) => Target::Mono,
        Some(Some("lso")) => Target::Lso,
        _ => return Err(ToolError::new(ErrorCode::InvalidArguments, "target must be mono or lso")),
    };
    let result = compile(source, target)?;
    Ok(json!({
        "compiler": "tailslide",
        "revision": REVISION,
        "target": target.name(),
        "compiled": result.compiled,
        "errors": result.errors,
        "warnings": result.warnings,
        "diagnostics": result.diagnostics,
        "artifact_bytes": result.artifact_bytes,
        "grid_verified": false,
        "runtime_tested": false
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_upstream_report() {
        let (errors, warnings, diagnostics) =
            parse_report("ERROR:: (  1, 51): [E10020] syntax error\r\nTOTAL:: Errors: 1  Warnings: 0\r\n").unwrap();
        assert_eq!((errors, warnings), (1, 0));
        assert_eq!(diagnostics.len(), 1);
        assert!(parse_report("compiler crashed").is_err());
    }

    #[test]
    fn malformed_input_is_rejected_even_without_compiler() {
        assert!(check(json!({"source": "x", "extra": "y"})).is_err());
        assert!(check(json!({"source": "x", "target": "luau"})).is_err());
        assert!(validate_source("x\0").is_err());
        assert!(validate_source(&"x".repeat(MAX_SOURCE_BYTES + 1)).is_err());
    }
}
