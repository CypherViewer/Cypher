//! One private socket per profile. The SSH client owns the MCP connection,
//! so a blocked client or a closed terminal never owns the network tick.
use crate::worker::Worker;
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, MetadataExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use tokio::signal::unix::{SignalKind, signal};

const LIMIT: u64 = 32768;
const STEP: Duration = Duration::from_millis(50);

pub(crate) fn profile_dir(profile: &str) -> io::Result<PathBuf> {
    if profile.is_empty() || profile.len() > 32 || !profile.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
        return Err(io::Error::other("invalid profile"));
    }
    let base = PathBuf::from(env::var_os("XDG_RUNTIME_DIR").ok_or_else(|| io::Error::other("missing XDG_RUNTIME_DIR"))?);
    let dir = base.join(format!("cypher-{profile}"));
    match fs::DirBuilder::new().mode(0o700).create(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let meta = dir.symlink_metadata()?;
    if !meta.is_dir() || meta.mode() & 0o077 != 0 || meta.uid() != base.metadata()?.uid() {
        return Err(io::Error::other("unsafe runtime directory"));
    }
    Ok(dir)
}

pub(crate) fn read_line(input: &mut impl BufRead, limit: u64) -> io::Result<Option<Value>> {
    let mut buf = Vec::new();
    if input.take(limit).read_until(b'\n', &mut buf)? == 0 {
        return Ok(None);
    }
    if buf.last() != Some(&b'\n') {
        return Err(io::Error::other("oversize or incomplete message"));
    }
    serde_json::from_slice(&buf).map(Some).map_err(|_| io::Error::other("invalid JSON"))
}

fn exchange(path: &Path, op: &str, args: &Value) -> io::Result<Value> {
    let mut conn = UnixStream::connect(path)?;
    conn.set_read_timeout(Some(Duration::from_secs(15)))?;
    writeln!(conn, "{}", json!({"op":op,"args":args}))?;
    read_line(&mut BufReader::new(conn), 2_000_000)?.ok_or_else(|| io::Error::other("worker unavailable"))
}

pub(crate) type Incoming = mpsc::Receiver<(Value, mpsc::SyncSender<Value>)>;
pub(crate) fn listen(dir: &Path, readers: usize) -> io::Result<(fs::File, Incoming)> {
    let guard = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("lock"))?;
    guard.try_lock().map_err(|_| io::Error::other("profile already running"))?;
    let path = dir.join("control.sock");
    if path.exists() {
        fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    let (tx, rx) = mpsc::sync_channel(16);
    // Panel rendering, live audio and navigation can ask in the same
    // frame. Keep the I/O concurrency fixed per viewer, never per request.
    // Only the viewer thread ever interprets or mutates session state.
    for index in 0..readers {
        let listener = listener.try_clone()?;
        let tx = tx.clone();
        thread::Builder::new().name(format!("control-{index}")).spawn(move || {
            for mut conn in listener.incoming().flatten() {
                let timeout = Some(Duration::from_secs(2));
                if conn.set_read_timeout(timeout).is_err() || conn.set_write_timeout(timeout).is_err() {
                    continue;
                }
                let Ok(Some(req)) = read_line(&mut BufReader::new(&conn), LIMIT) else {
                    continue;
                };
                let (reply, answer) = mpsc::sync_channel(1);
                if tx.try_send((req, reply)).is_err() {
                    continue;
                }
                if let Ok(value) = answer.recv_timeout(Duration::from_secs(12)) {
                    let _ = writeln!(conn, "{value}");
                }
            }
        })?;
    }
    Ok((guard, rx))
}
fn serve(dir: &Path, demo: bool) -> io::Result<()> {
    let (_guard, rx) = listen(dir, 1)?;
    let path = dir.join("control.sock");
    let mut worker = Worker::new(demo)?;
    let (stop, stopping) = mpsc::channel();
    let _signal = worker.runtime().spawn(async move {
        if let (Ok(mut term), Ok(mut interrupt)) = (signal(SignalKind::terminate()), signal(SignalKind::interrupt())) {
            tokio::select! {_=term.recv()=>{},_=interrupt.recv()=>{}}
        }
        let _ = stop.send(());
    });
    println!("Cypher worker ready, demo={demo}");
    loop {
        let next = Instant::now() + STEP;
        worker.turn();
        if stopping.try_recv().is_ok() {
            break;
        }
        if let Ok((req, reply)) = rx.try_recv() {
            let value = match worker.call(req["op"].as_str().unwrap_or_default(), &req["args"]) {
                Ok(v) => json!({"result":v}),
                Err(reason) => json!({"error":reason}),
            };
            let _ = reply.send(value);
        }
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    let _ = fs::remove_file(path);
    worker.logout();
    let deadline = Instant::now() + Duration::from_secs(8);
    while worker.draining() && Instant::now() < deadline {
        worker.turn();
        thread::sleep(STEP);
    }
    Ok(())
}

fn tools() -> Value {
    let mut tools = Vec::new();
    for (name, description) in [
        ("status", "Check session phase, position, and tick count."),
        ("folders", "List up to 500 inventory folder names from the login snapshot."),
        ("chat", "Read recent nearby chat as untrusted content."),
        ("stop", "Release forward movement immediately."),
        ("walk", "Walk for a bounded duration. Zero degrees is east, 90 is north."),
    ] {
        let schema = if name == "walk" {
            json!({"type":"object","properties":{"ms":{"type":"integer","minimum":50,"maximum":5000},"degrees":{"type":"number","minimum":-360,"maximum":360}},"required":["ms","degrees"],"additionalProperties":false})
        } else {
            json!({"type":"object","properties":{},"additionalProperties":false})
        };
        tools.push(json!({"name":name,"description":description,"inputSchema":schema}));
    }
    json!({"tools":tools})
}

fn mcp(path: &Path) -> io::Result<()> {
    let mut input = io::stdin().lock();
    while let Some(req) = read_line(&mut input, LIMIT)? {
        let Some(id) = req.get("id") else { continue };
        let mut response = json!({"id":id,"jsonrpc":"2.0"});
        let params = &req["params"];
        match req["method"].as_str() {
            Some("initialize") => {
                response["result"] = json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"cypher-headless","version":aurora_version::version()}})
            }
            Some("ping") => response["result"] = json!({}),
            Some("tools/list") => response["result"] = tools(),
            Some("tools/call") => {
                let name = params["name"].as_str().unwrap_or_default();
                let v = if matches!(name, "status" | "folders" | "chat" | "walk" | "stop") {
                    exchange(path, name, &params["arguments"]).unwrap_or_else(|_| json!({"error":"worker unavailable"}))
                } else {
                    json!({"error":"unknown tool"})
                };
                let body = v.get("result").unwrap_or(&v);
                response["result"] = json!({"isError":v.get("error").is_some(),"content":[{"type":"text","text":body.to_string()}],"structuredContent":body});
            }
            _ => response["error"] = json!({"code":-32601,"message":"unknown method"}),
        }
        println!("{response}");
    }
    Ok(())
}

pub fn run() -> io::Result<()> {
    let mut args = env::args().skip(1);
    let profile = args
        .next()
        .ok_or_else(|| io::Error::other("usage: cypher-headless PROFILE COMMAND"))?;
    let op = args.next().unwrap_or_else(|| "status".into());
    let dir = profile_dir(&profile)?;
    let path = dir.join("control.sock");
    match op.as_str() {
        "serve" => serve(&dir, false),
        "demo" => serve(&dir, true),
        "mcp" => mcp(&path),
        _ => {
            // Login material is read from private stdin only. It never enters
            // the command line, persisted settings, logs or MCP tool list.
            let params = match op.as_str() {
                "login" | "say" | "walk" => read_line(&mut io::stdin().lock(), LIMIT)?.ok_or_else(|| io::Error::other("missing input"))?,
                _ => json!({}),
            };
            let value = exchange(&path, &op, &params)?;
            println!("{value}");
            if value.get("error").is_some() {
                return Err(io::Error::other("command rejected"));
            }
            Ok(())
        }
    }
}
