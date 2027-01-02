//! Pinned Tailslide and Luau compilers shared by the sidecar and demo viewer.
//! Only the compiler receives source. The bytecode is checked, never executed.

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
    Luau,
}

impl Target {
    pub fn name(self) -> &'static str {
        match self {
            Self::Mono => "mono",
            Self::Lso => "lso",
            Self::Luau => "luau",
        }
    }

    fn flag(self) -> &'static str {
        match self {
            Self::Mono => "--mono-compile",
            Self::Lso => "--lso-compile",
            Self::Luau => "--binary",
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

/// The desktop updater replaces assets as a unit. Prefer its Luau compiler
/// over the legacy adjacent binary, which the 0.2.0 updater leaves untouched.
/// Hosted and macOS installations can still use adjacent compilers, and
/// Cargo's debug/release directories can use target/luau or target/tailslide.
fn compiler_in(parent: &Path, target: Target) -> Option<PathBuf> {
    let lua = target == Target::Luau;
    let name = match (lua, cfg!(windows)) {
        (true, true) => "luau-compile.exe",
        (true, false) => "luau-compile",
        (false, true) => "tailslide.exe",
        (false, false) => "tailslide",
    };
    if lua {
        let packaged = parent.join("assets").join("luau").join(name);
        if packaged.is_file() {
            return Some(packaged);
        }
    }
    let installed = parent.join(name);
    if installed.is_file() {
        return Some(installed);
    }
    if matches!(parent.file_name().and_then(|name| name.to_str()), Some("debug" | "release"))
        && let Some(root) = parent.parent()
    {
        let built = root.join(if lua { "luau" } else { "tailslide" }).join(name);
        if built.is_file() {
            return Some(built);
        }
    }
    None
}

fn compiler_path(target: Target) -> Result<PathBuf, ToolError> {
    let exe = std::env::current_exe().map_err(|_| failure("cannot locate Cypher's executable"))?;
    let parent = exe.parent().ok_or_else(|| failure("cannot locate Cypher's installation"))?;
    if let Some(compiler) = compiler_in(parent, target) {
        return Ok(compiler);
    }
    if target == Target::Luau {
        return Err(ToolError::new(
            ErrorCode::Unavailable,
            "The Luau compiler is missing. Reinstall Cypher with MCP or run scripts/prepare-luau.py.",
        ));
    }
    Err(ToolError::new(
        ErrorCode::Unavailable,
        "Tailslide is missing from this Cypher installation. Reinstall Cypher or build it with scripts/build-tailslide.ps1.",
    ))
}

/// A build without the external compiler is possible for developers, but is
/// never reported as a successful local compile.
pub fn available() -> bool {
    compiler_path(Target::Mono).is_ok()
}

pub fn compile(source: &str, target: Target) -> Result<CompileResult, ToolError> {
    validate_source(source)?;
    compile_with(&compiler_path(target)?, source, target)
}

fn validate_source(source: &str) -> Result<(), ToolError> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(ToolError::new(ErrorCode::TooLarge, "Script source exceeds 256 KiB"));
    }
    if source.contains('\0') {
        return Err(ToolError::new(ErrorCode::InvalidArguments, "Script source contains a NUL byte"));
    }
    Ok(())
}

fn compile_with(compiler: &Path, source: &str, target: Target) -> Result<CompileResult, ToolError> {
    let scratch = tempfile::tempdir().map_err(|e| failure(format!("cannot create compiler workspace: {e}")))?;
    let lua = target == Target::Luau;
    let src = scratch.path().join(if lua { "source.luau" } else { "source.lsl" });
    let artifact = scratch.path().join("compiled.bin");
    let diagnostics = scratch.path().join("diagnostics.txt");
    fs::write(&src, source.as_bytes()).map_err(|e| failure(format!("cannot write compiler source: {e}")))?;
    let stderr = File::create(&diagnostics).map_err(|e| failure(format!("cannot prepare compiler diagnostics: {e}")))?;
    let mut command = Command::new(compiler);
    // Relative ASCII paths work even on Windows installations whose temporary
    // directory contains Unicode. No argument is interpreted by a shell.
    command.current_dir(scratch.path()).stdin(Stdio::null()).stderr(Stdio::from(stderr));
    if lua {
        let output = File::create(&artifact).map_err(|_| failure("cannot prepare Luau bytecode"))?;
        command.args([target.flag(), "source.luau"]).stdout(Stdio::from(output));
    } else {
        command
            .args(["--lint", target.flag(), "compiled.bin", "source.lsl"])
            .stdout(Stdio::null());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(|e| failure(format!("cannot launch compiler: {e}")))?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < TIMEOUT => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ToolError::new(ErrorCode::Timeout, "Script compilation exceeded 10 seconds"));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failure(format!("cannot wait for compiler: {e}")));
            }
        }
    };
    let mut report = Vec::new();
    File::open(&diagnostics)
        .and_then(|file| file.take(MAX_DIAGNOSTICS as u64 + 1).read_to_end(&mut report))
        .map_err(|e| failure(format!("cannot read compiler diagnostics: {e}")))?;
    if report.len() > MAX_DIAGNOSTICS {
        return Err(ToolError::new(ErrorCode::TooLarge, "Compiler diagnostics exceeded 128 KiB"));
    }
    let report = String::from_utf8_lossy(&report);
    let (errors, warnings, diagnostics) = if lua {
        let lines = luau_diagnostics(&report)?;
        if !(status.success() && lines.is_empty() || status.code() == Some(1) && !lines.is_empty()) {
            return Err(failure("Unexpected Luau compiler result"));
        }
        (lines.len(), 0, lines)
    } else {
        parse_report(&report)?
    };
    let artifact_bytes = if errors == 0 && status.success() {
        let metadata = fs::metadata(&artifact).map_err(|e| failure(format!("Compiler emitted no artifact: {e}")))?;
        if metadata.len() == 0 {
            return Err(failure("Compiler emitted an empty artifact"));
        }
        Some(metadata.len())
    } else if errors > 0 && status.code().is_some() {
        None
    } else {
        return Err(failure(format!("Compiler failed unexpectedly: {status}")));
    };
    Ok(CompileResult {
        compiled: artifact_bytes.is_some(),
        errors,
        warnings,
        diagnostics,
        artifact_bytes,
    })
}

// Preserve the compiler’s one-based locations in the same form that the
// demo editor and its script-save receipts already translate to grid errors.
fn luau_diagnostics(report: &str) -> Result<Vec<String>, ToolError> {
    report
        .lines()
        .filter(|s| !s.trim().is_empty())
        .map(|s| {
            let line = s.strip_prefix("./").unwrap_or(s);
            let detail = line
                .strip_prefix("source.luau(")
                .filter(|s| s.contains("): "))
                .ok_or_else(|| failure("Unexpected Luau diagnostics"))?;
            Ok(format!("ERROR:: ({detail}"))
        })
        .collect()
}

pub fn lua_schema() -> Value {
    json!({"type":"object","properties":{"source":{"type":"string","maxLength":MAX_SOURCE_BYTES,"description":"Complete SLua/Luau source, at most 256 KiB of UTF-8."}},"required":["source"],"additionalProperties":false})
}

pub fn lua_check(arguments: Value) -> Result<Value, ToolError> {
    let source = arguments
        .as_object()
        .filter(|v| v.len() == 1)
        .and_then(|v| v.get("source"))
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::new(ErrorCode::InvalidArguments, "lua_compile requires only a source string"))?;
    let result = compile(source, Target::Luau)?;
    Ok(
        json!({"compiler":"luau-compile","target":"luau","compiled":result.compiled,"errors":result.errors,
        "warnings":result.warnings,"diagnostics":result.diagnostics,"artifact_bytes":result.artifact_bytes,
        "grid_verified":false,"runtime_tested":false}),
    )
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
    fn luau_prefers_updater_managed_assets_then_legacy_and_development_compilers() {
        let temp = tempfile::tempdir().unwrap();
        let name = if cfg!(windows) { "luau-compile.exe" } else { "luau-compile" };
        let install = temp.path().join("install");
        let legacy = install.join(name);
        let packaged = install.join("assets/luau").join(name);
        fs::create_dir_all(packaged.parent().unwrap()).unwrap();
        assert!(compiler_in(&install, Target::Luau).is_none());
        fs::write(&legacy, b"old").unwrap();
        assert_eq!(compiler_in(&install, Target::Luau), Some(legacy));
        fs::write(&packaged, b"new").unwrap();
        assert_eq!(compiler_in(&install, Target::Luau), Some(packaged));

        let debug = temp.path().join("target/debug");
        let built = temp.path().join("target/luau").join(name);
        fs::create_dir_all(&debug).unwrap();
        fs::create_dir_all(built.parent().unwrap()).unwrap();
        fs::write(&built, b"development").unwrap();
        assert_eq!(compiler_in(&debug, Target::Luau), Some(built));
    }

    #[test]
    fn lua_compiler_rejects_options_and_keeps_positions() {
        assert!(lua_check(json!({"source":"return 1","path":"a"})).is_err());
        assert!(lua_check(json!({"source":"a\0b"})).is_err());
        assert!(luau_diagnostics("compiler crashed").is_err());
        assert_eq!(
            luau_diagnostics("./source.luau(2,9): SyntaxError: missing end\r\n").unwrap(),
            ["ERROR:: (2,9): SyntaxError: missing end"]
        );
    }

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
