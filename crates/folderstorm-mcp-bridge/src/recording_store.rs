//! Local recording journal, written on a bounded background thread. No file
//! opening, serialization, sync or deletion is required on the frame thread.
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::recording::{CameraFrame, Config, ControlEvent, Marker, Sample, ScriptDiagnosticEvent, VERSION};

pub const QUEUE_CAPACITY: usize = 64;
pub const MAX_JOURNAL_BYTES: u64 = 128 * 1024 * 1024;
pub const MAX_EVENT_BYTES: usize = 256 * 1024;
const BUDGET_ERROR: &str = "recording journal budget exceeded";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema_version: u32,
    pub recording_id: String,
    pub viewer_session: String,
    pub created_at_unix_ms: u64,
    pub clock_anchor_unix_ms: u64,
    pub config: Config,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JournalEvent {
    Start { start_unix_ms: u64, configuration_revision: u64 },
    Configuration { revision: u64, elapsed_us: u64, config: Config },
    Sample { sample: Sample },
    Marker { marker: Marker },
    Control { event: ControlEvent },
    Camera { frame: CameraFrame },
    ScriptDiagnostic { event: ScriptDiagnosticEvent },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexEntry {
    pub journal_offset: u64,
    pub length: u64,
    pub sequence: Option<u64>,
    pub elapsed_us: u64,
    pub track_id: Option<String>,
    pub keyframe: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WriterStatus {
    pub ready: bool,
    pub events_written: u64,
    pub samples_written: u64,
    #[serde(default)]
    pub markers_written: u64,
    #[serde(default)]
    pub control_events_written: u64,
    #[serde(default)]
    pub camera_frames_written: u64,
    #[serde(default)]
    pub script_diagnostics_written: u64,
    pub samples_by_track: BTreeMap<String, u64>,
    pub bytes_written: u64,
    pub queue_depth: usize,
    #[serde(default)]
    pub peak_queue_depth: usize,
    #[serde(default)]
    pub total_enqueue_to_index_us: u64,
    #[serde(default)]
    pub peak_enqueue_to_index_us: u64,
    pub finalized: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Terminal {
    pub end_us: u64,
    pub reason: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enqueue {
    Queued,
    Full,
    Closed,
}

struct Shared {
    status: Mutex<WriterStatus>,
    queued: AtomicUsize,
    peak_queued: AtomicUsize,
    terminal: Mutex<Option<Terminal>>,
}

struct QueuedEvent {
    event: JournalEvent,
    enqueued: Instant,
}

pub struct Writer {
    sender: Option<SyncSender<QueuedEvent>>,
    shared: Arc<Shared>,
}

fn decrement_queue(shared: &Shared) {
    let _ = shared
        .queued
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |count| Some(count.saturating_sub(1)));
}

fn recording_id(id: &str) -> bool {
    id.starts_with("rec-") && id.len() <= 80 && id.len() > 4 && id[4..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn local_error(error: &io::Error) -> String {
    // Paths and OS error messages can reveal profile or account data.
    if error.get_ref().is_some_and(|inner| inner.to_string() == BUDGET_ERROR) {
        return "journal_budget_exceeded".to_owned();
    }
    match error.kind() {
        io::ErrorKind::StorageFull => "disk_full",
        io::ErrorKind::PermissionDenied => "storage_permission_denied",
        io::ErrorKind::AlreadyExists => "recording_already_exists",
        _ => "storage_error",
    }
    .to_owned()
}

impl Writer {
    pub fn open(root: PathBuf, manifest: Manifest) -> Result<Self, &'static str> {
        Self::open_bounded(root, manifest, MAX_JOURNAL_BYTES)
    }

    fn open_bounded(root: PathBuf, manifest: Manifest, journal_budget: u64) -> Result<Self, &'static str> {
        if !recording_id(&manifest.recording_id) || manifest.schema_version != VERSION || manifest.config.validate().is_err() {
            return Err("invalid recording manifest");
        }
        let (sender, receiver) = mpsc::sync_channel(QUEUE_CAPACITY);
        let shared = Arc::new(Shared {
            status: Mutex::new(WriterStatus::default()),
            queued: AtomicUsize::new(0),
            peak_queued: AtomicUsize::new(0),
            terminal: Mutex::new(None),
        });
        let worker = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("cypher-recording-writer".into())
            .spawn(move || {
                if let Err(err) = write_journal(&root, &manifest, receiver, &worker, journal_budget) {
                    if let Ok(mut state) = worker.status.lock() {
                        state.error = Some(local_error(&err));
                        state.finalized = true;
                    }
                    worker.queued.store(0, Ordering::Relaxed);
                }
            })
            .map_err(|_| "could not start recording writer")?;
        Ok(Self {
            sender: Some(sender),
            shared,
        })
    }

    pub fn enqueue(&self, event: JournalEvent) -> Enqueue {
        let Some(sender) = &self.sender else { return Enqueue::Closed };
        let depth = self.shared.queued.fetch_add(1, Ordering::Relaxed).saturating_add(1);
        match sender.try_send(QueuedEvent {
            event,
            enqueued: Instant::now(),
        }) {
            Ok(()) => {
                self.shared.peak_queued.fetch_max(depth.min(QUEUE_CAPACITY), Ordering::Relaxed);
                Enqueue::Queued
            }
            Err(TrySendError::Full(_)) => {
                decrement_queue(&self.shared);
                Enqueue::Full
            }
            Err(TrySendError::Disconnected(_)) => {
                decrement_queue(&self.shared);
                Enqueue::Closed
            }
        }
    }

    pub fn status(&self) -> WriterStatus {
        let mut out = self
            .shared
            .status
            .lock()
            .map(|status| status.clone())
            .unwrap_or_else(|_| WriterStatus {
                error: Some("writer_state_error".into()),
                finalized: true,
                ..WriterStatus::default()
            });
        out.queue_depth = self.shared.queued.load(Ordering::Relaxed).min(QUEUE_CAPACITY);
        out.peak_queue_depth = self.shared.peak_queued.load(Ordering::Relaxed);
        out
    }

    /// The sender closes immediately. The worker drains queued events and
    /// writes the terminal marker, so stopping never blocks viewer input.
    pub fn finish(&mut self, terminal: Terminal) {
        if self.sender.is_none() {
            return;
        }
        if let Ok(mut reason) = self.shared.terminal.lock() {
            *reason = Some(terminal);
        }
        self.sender.take();
    }
}

fn new_file(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

fn json_file(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let mut out = new_file(path)?;
    serde_json::to_writer(&mut out, value).map_err(io::Error::other)?;
    out.write_all(b"\n")?;
    out.sync_all()
}

fn write_journal(
    root: &Path,
    manifest: &Manifest,
    receiver: mpsc::Receiver<QueuedEvent>,
    shared: &Shared,
    journal_budget: u64,
) -> io::Result<()> {
    fs::create_dir_all(root)?;
    let folder = root.join(&manifest.recording_id);
    fs::create_dir(&folder)?;
    // Held by the writer until its committed prefix is quiescent. A restart
    // cannot mistake an old login's still-draining worker for an interruption.
    let lease = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(folder.join("writer.lock"))?;
    lease.lock()?;
    json_file(&folder.join("manifest.json"), manifest)?;
    let mut journal = new_file(&folder.join("journal.jsonl"))?;
    let mut index = new_file(&folder.join("index.jsonl"))?;
    if let Ok(mut state) = shared.status.lock() {
        state.ready = true;
    }
    let mut offset = 0_u64;
    let mut total = 0_u64;
    for QueuedEvent { event, enqueued } in receiver {
        decrement_queue(shared);
        let mut data = serde_json::to_vec(&event).map_err(io::Error::other)?;
        data.push(b'\n');
        if data.len() > MAX_EVENT_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "record event too large"));
        }
        let (sequence, elapsed_us, track_id, keyframe) = match &event {
            JournalEvent::Start { .. } => (None, 0, None, false),
            JournalEvent::Configuration { elapsed_us, .. } => (None, *elapsed_us, None, false),
            JournalEvent::Marker { marker } => (None, marker.elapsed_us, None, false),
            JournalEvent::Control { event } => (None, event.elapsed_us, None, false),
            JournalEvent::Camera { frame } => (None, frame.requested_us, None, false),
            JournalEvent::ScriptDiagnostic { event } => (None, event.elapsed_us, None, false),
            JournalEvent::Sample { sample } => (
                Some(sample.timing.sequence),
                sample.timing.elapsed_us,
                Some(sample.timing.track_id.clone()),
                matches!(sample.payload, crate::recording::Payload::Keyframe { .. }),
            ),
        };
        let length = data.len() as u64;
        let entry = IndexEntry {
            journal_offset: offset,
            length,
            sequence,
            elapsed_us,
            track_id,
            keyframe,
        };
        let mut indexed = serde_json::to_vec(&entry).map_err(io::Error::other)?;
        indexed.push(b'\n');
        total = total.saturating_add(length).saturating_add(indexed.len() as u64);
        if total > journal_budget {
            return Err(io::Error::new(io::ErrorKind::StorageFull, BUDGET_ERROR));
        }
        journal.write_all(&data)?;
        index.write_all(&indexed)?;
        offset = offset.saturating_add(length);
        if let Ok(mut state) = shared.status.lock() {
            state.events_written += 1;
            let latency = u64::try_from(enqueued.elapsed().as_micros()).unwrap_or(u64::MAX);
            state.total_enqueue_to_index_us = state.total_enqueue_to_index_us.saturating_add(latency);
            state.peak_enqueue_to_index_us = state.peak_enqueue_to_index_us.max(latency);
            state.markers_written += u64::from(matches!(event, JournalEvent::Marker { .. }));
            state.control_events_written += u64::from(matches!(event, JournalEvent::Control { .. }));
            state.camera_frames_written += u64::from(matches!(event, JournalEvent::Camera { .. }));
            state.script_diagnostics_written += u64::from(matches!(event, JournalEvent::ScriptDiagnostic { .. }));
            state.samples_written += u64::from(sequence.is_some());
            if let Some(track) = entry.track_id {
                *state.samples_by_track.entry(track).or_default() += 1;
            }
            state.bytes_written = total;
        }
    }
    journal.sync_all()?;
    index.sync_all()?;
    // Missing terminal marker is intentionally recoverable as interrupted.
    if let Ok(reason) = shared.terminal.lock()
        && let Some(terminal) = reason.as_ref()
    {
        json_file(&folder.join("terminal.json"), terminal)?;
    }
    drop(lease);
    if let Ok(mut state) = shared.status.lock() {
        state.finalized = true;
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoredRecording {
    pub manifest: Manifest,
    pub terminal: Option<Terminal>,
    pub interrupted: bool,
}

const MAX_RECOVERY_SESSIONS: usize = 64;
const MAX_RECOVERY_RECORDINGS: usize = 128;
const MAX_MANIFEST_BYTES: u64 = 512 * 1024;

fn recovery_file<T: serde::de::DeserializeOwned>(path: &Path, maximum: u64) -> Option<T> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() > maximum {
        return None;
    }
    serde_json::from_reader(File::open(path).ok()?).ok()
}

/// Scoped to a trusted per-viewer recording root. Invalid names or incomplete
/// manifests are ignored; a missing terminal marker signals interruption.
pub fn recover(root: &Path) -> io::Result<Vec<StoredRecording>> {
    Ok(recover_bounded(root)?.0)
}

fn recover_bounded(root: &Path) -> io::Result<(Vec<StoredRecording>, bool)> {
    let mut out = Vec::new();
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok((out, false)),
        Err(err) => return Err(err),
    };
    let root = root.canonicalize()?;
    let mut truncated = false;
    for (index, entry) in entries.enumerate() {
        if index >= MAX_RECOVERY_RECORDINGS {
            truncated = true;
            break;
        }
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|id| recording_id(id)) else {
            continue;
        };
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let path = entry.path();
        let Ok(resolved) = path.canonicalize() else { continue };
        if resolved.parent() != Some(root.as_path()) {
            continue;
        }
        let Some(manifest): Option<Manifest> = recovery_file(&path.join("manifest.json"), MAX_MANIFEST_BYTES) else {
            continue;
        };
        if manifest.recording_id != name || manifest.schema_version != VERSION || manifest.config.validate().is_err() {
            continue;
        }
        let terminal = recovery_file(&path.join("terminal.json"), 4096);
        out.push(StoredRecording {
            interrupted: terminal.is_none(),
            manifest,
            terminal,
        });
    }
    out.sort_by(|a, b| a.manifest.recording_id.cmp(&b.manifest.recording_id));
    Ok((out, truncated))
}

/// A recovered recording's exact prior session directory. Never serialize
/// the local path to a client; callers independently authorize that account.
#[derive(Debug)]
pub struct RecoveredRecording {
    pub root: PathBuf,
    pub stored: StoredRecording,
}

fn writer_quiescent(folder: &Path) -> bool {
    let path = folder.join("writer.lock");
    let Ok(meta) = fs::symlink_metadata(&path) else { return false };
    if !meta.file_type().is_file() {
        return false;
    }
    let Ok(lease) = OpenOptions::new().read(true).write(true).open(&path) else {
        return false;
    };
    lease.try_lock().is_ok()
}

/// Discover prior sessions under an already account/profile-scoped directory.
/// An active viewer session is excluded, and arbitrary or symlinked paths
/// cannot become recording roots. All I/O belongs on a worker thread.
pub fn recover_prior_sessions(account_root: &Path, active_session: &str) -> io::Result<(Vec<RecoveredRecording>, bool)> {
    match fs::symlink_metadata(account_root) {
        Ok(meta) if meta.file_type().is_dir() => {}
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "recording account root is not a directory",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok((Vec::new(), false)),
        Err(error) => return Err(error),
    }
    let entries = match fs::read_dir(account_root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok((Vec::new(), false)),
        Err(error) => return Err(error),
    };
    let account_root = account_root.canonicalize()?;
    let mut recordings = Vec::new();
    let mut truncated = false;
    for (index, entry) in entries.enumerate() {
        if index >= MAX_RECOVERY_SESSIONS {
            truncated = true;
            break;
        }
        let entry = entry?;
        let name = entry.file_name();
        let Some(session) = name
            .to_str()
            .filter(|name| crate::binding::is_viewer_session(name) && *name != active_session)
        else {
            continue;
        };
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let root = entry.path().canonicalize()?;
        if root.parent() != Some(account_root.as_path()) {
            continue;
        }
        let (stored, partial) = recover_bounded(&root)?;
        truncated |= partial;
        for recording in stored {
            if recording.manifest.viewer_session != session {
                continue;
            }
            if !writer_quiescent(&root.join(&recording.manifest.recording_id)) {
                truncated = true;
                continue;
            }
            if recordings.len() >= MAX_RECOVERY_RECORDINGS {
                truncated = true;
                break;
            }
            recordings.push(RecoveredRecording {
                root: root.clone(),
                stored: recording,
            });
        }
        if recordings.len() >= MAX_RECOVERY_RECORDINGS {
            truncated = true;
            break;
        }
    }
    recordings.sort_by(|a, b| {
        b.stored
            .manifest
            .created_at_unix_ms
            .cmp(&a.stored.manifest.created_at_unix_ms)
            .then_with(|| a.stored.manifest.recording_id.cmp(&b.stored.manifest.recording_id))
    });
    Ok((recordings, truncated))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReconstructedSample {
    pub timing: crate::recording::Due,
    pub snapshot: Option<crate::object_properties::Snapshot>,
    pub unavailable: Option<crate::object_properties::Availability>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub samples: Vec<ReconstructedSample>,
    pub truncated: bool,
}

fn invalid_data() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid recording journal index")
}

/// Reconstruct a bounded interval by seeking to the nearest preceding
/// keyframe and then applying indexed deltas. This local storage helper does
/// not grant permission to export the returned observations: MCP retrieval
/// must reauthorize the selected object and filter every field before reply.
pub fn read_track_interval(root: &Path, id: &str, track: &str, start_us: u64, end_us: u64, limit: usize) -> io::Result<Window> {
    read_track_window(
        root,
        id,
        track,
        WindowRequest {
            start_us,
            end_us,
            limit,
            after_sequence: None,
        },
    )
}

/// A sequence cursor avoids dropping two observations with the same timestamp.
#[derive(Clone, Copy, Debug)]
pub struct WindowRequest {
    pub start_us: u64,
    pub end_us: u64,
    pub limit: usize,
    pub after_sequence: Option<u64>,
}

pub fn read_track_window(root: &Path, id: &str, track: &str, request: WindowRequest) -> io::Result<Window> {
    if !(1..=1024).contains(&request.limit) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid recording page limit"));
    }
    let mut samples = Vec::new();
    let truncated = visit_track_window(root, id, track, request, |timing, snapshot, unavailable| {
        samples.push(ReconstructedSample {
            timing: timing.clone(),
            snapshot: snapshot.cloned(),
            unavailable,
        });
        Ok(())
    })?;
    Ok(Window { samples, truncated })
}

/// Maximum observations of a single track at 20 Hz over the longest capture.
pub const MAX_SUMMARY_SAMPLES: usize = 36_001;

/// Visit reconstructed observations without accumulating full snapshots in memory.
/// The callback receives only the committed index prefix visible at open time.
pub fn visit_track_window(
    root: &Path,
    id: &str,
    track: &str,
    request: WindowRequest,
    mut visit: impl FnMut(
        &crate::recording::Due,
        Option<&crate::object_properties::Snapshot>,
        Option<crate::object_properties::Availability>,
    ) -> io::Result<()>,
) -> io::Result<bool> {
    let WindowRequest {
        start_us,
        end_us,
        limit,
        after_sequence,
    } = request;
    if !recording_id(id) || track.is_empty() || start_us > end_us || !(1..=MAX_SUMMARY_SAMPLES).contains(&limit) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid recording window"));
    }
    let root = root.canonicalize()?;
    let folder = root.join(id);
    if !fs::symlink_metadata(&folder)?.file_type().is_dir() {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "invalid recording directory"));
    }
    let folder = folder.canonicalize()?;
    if folder.parent() != Some(root.as_path()) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "recording outside session root"));
    }
    let open_recording_file = |name: &str| {
        let path = folder.join(name);
        if !fs::symlink_metadata(&path)?.file_type().is_file() || path.canonicalize()?.parent() != Some(folder.as_path()) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "recording file outside its directory",
            ));
        }
        File::open(path)
    };
    let index_file = open_recording_file("index.jsonl")?;
    let mut journal = open_recording_file("journal.jsonl")?;
    // A live query reads only a prefix of the index that existed when
    // the worker opened it. A concurrently appended partial row is ignored.
    let index_end = index_file.metadata()?.len();
    if index_end > MAX_JOURNAL_BYTES || journal.metadata()?.len() > MAX_JOURNAL_BYTES {
        return Err(invalid_data());
    }
    let mut index = BufReader::new(index_file);
    let mut line = String::new();
    let mut keyframe_offset = 0;
    loop {
        line.clear();
        let offset = index.stream_position()?;
        if offset >= index_end || index.read_line(&mut line)? == 0 || index.stream_position()? > index_end || !line.ends_with('\n') {
            break;
        }
        let entry: IndexEntry = serde_json::from_str(&line).map_err(|_| invalid_data())?;
        if entry.track_id.as_deref() != Some(track) {
            continue;
        }
        if entry.elapsed_us >= start_us
            && entry
                .sequence
                .is_some_and(|sequence| after_sequence.is_none_or(|after| sequence > after))
        {
            break;
        }
        if entry.keyframe {
            keyframe_offset = offset;
        }
    }
    index.seek(SeekFrom::Start(keyframe_offset))?;
    let mut previous = None;
    let mut visited = 0usize;
    let mut truncated = false;
    loop {
        line.clear();
        if index.stream_position()? >= index_end
            || index.read_line(&mut line)? == 0
            || index.stream_position()? > index_end
            || !line.ends_with('\n')
        {
            break;
        }
        let entry: IndexEntry = serde_json::from_str(&line).map_err(|_| invalid_data())?;
        if entry.track_id.as_deref() != Some(track) {
            continue;
        }
        if entry.elapsed_us > end_us {
            break;
        }
        let length = usize::try_from(entry.length)
            .ok()
            .filter(|n| (1..=MAX_EVENT_BYTES).contains(n))
            .ok_or_else(invalid_data)?;
        journal.seek(SeekFrom::Start(entry.journal_offset))?;
        let mut data = vec![0; length];
        journal.read_exact(&mut data)?;
        let JournalEvent::Sample { sample } = serde_json::from_slice(&data).map_err(|_| invalid_data())? else {
            return Err(invalid_data());
        };
        if sample.timing.track_id != track || Some(sample.timing.sequence) != entry.sequence || sample.timing.elapsed_us != entry.elapsed_us
        {
            return Err(invalid_data());
        }
        let mut unavailable = None;
        previous = match sample.payload {
            crate::recording::Payload::Keyframe { snapshot } => Some(snapshot),
            crate::recording::Payload::Delta { delta } => Some(delta.apply(previous.as_ref().ok_or_else(invalid_data)?)),
            crate::recording::Payload::Unavailable { availability } => {
                unavailable = Some(availability);
                None
            }
        };
        if entry.elapsed_us >= start_us && after_sequence.is_none_or(|after| sample.timing.sequence > after) {
            if visited >= limit {
                truncated = true;
                break;
            }
            visit(&sample.timing, previous.as_ref(), unavailable)?;
            visited += 1;
        }
    }
    Ok(truncated)
}

/// A caller must first establish that the recording is terminal and belongs
/// to its session. Validate the name and the resolved parent before deletion.
pub fn delete(root: &Path, id: &str) -> io::Result<()> {
    if !recording_id(id) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid recording id"));
    }
    let root = root.canonicalize()?;
    let folder = root.join(id);
    let metadata = match fs::symlink_metadata(&folder) {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err),
    };
    if !metadata.file_type().is_dir() || folder.canonicalize()?.parent() != Some(root.as_path()) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "recording is outside its root"));
    }
    if folder.join("writer.lock").exists() && !writer_quiescent(&folder) {
        return Err(io::Error::new(io::ErrorKind::WouldBlock, "recording writer is still active"));
    }
    fs::remove_dir_all(folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object_properties::Availability;
    use crate::recording::{Cadence, Due, Payload, TrackConfig};
    use std::time::{Duration, Instant};

    fn manifest(id: &str) -> Manifest {
        Manifest {
            schema_version: VERSION,
            recording_id: id.into(),
            viewer_session: "vs-test".into(),
            created_at_unix_ms: 1,
            clock_anchor_unix_ms: 1,
            config: Config {
                tracks: vec![TrackConfig {
                    track_id: "track".into(),
                    object_id: "00000000-0000-0000-0000-000000000001".into(),
                    fields: vec!["transform.position".into()],
                    faces: vec![],
                    probes: vec![],
                    cadence: Cadence::Hz { hz: 10 },
                }],
                duration_ms: 1000,
                start_delay_ms: 0,
                capture_controls: false,
                camera: None,
                script_diagnostics: Vec::new(),
            },
        }
    }

    #[test]
    fn prior_sessions_are_scoped_and_active_session_is_excluded() {
        let directory = tempfile::tempdir().expect("root");
        let account = directory.path().join("account-a");
        let other = directory.path().join("account-b");
        let prior = "vs-11111111111111111111111111111111";
        let active = "vs-22222222222222222222222222222222";
        let distinct = "vs-33333333333333333333333333333333";
        let mut completed = manifest("rec-aaaa");
        completed.viewer_session = prior.into();
        let mut running = manifest("rec-bbbb");
        running.viewer_session = active.into();
        let mut unrelated = manifest("rec-cccc");
        unrelated.viewer_session = distinct.into();
        let waiting = "vs-44444444444444444444444444444444";
        let mut unfinished = manifest("rec-dddd");
        unfinished.viewer_session = waiting.into();
        let ongoing = Writer::open(account.join(waiting), unfinished).expect("older login worker");
        let mut a = Writer::open(account.join(prior), completed).expect("prior");
        let mut b = Writer::open(account.join(active), running).expect("active");
        let mut c = Writer::open(other.join(distinct), unrelated).expect("other account");
        a.finish(Terminal {
            end_us: 1000,
            reason: "manual".into(),
        });
        b.finish(Terminal {
            end_us: 1000,
            reason: "manual".into(),
        });
        c.finish(Terminal {
            end_us: 1000,
            reason: "manual".into(),
        });
        let until = Instant::now() + Duration::from_secs(3);
        while !(a.status().finalized && b.status().finalized && c.status().finalized) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(a.status().finalized && b.status().finalized && c.status().finalized);
        while !ongoing.status().ready && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(ongoing.status().ready);
        let (records, truncated) = recover_prior_sessions(&account, active).expect("recover");
        assert!(truncated, "a still-active prior writer is explicitly excluded");
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].stored.manifest.recording_id, "rec-aaaa");
        assert_eq!(records[0].root, account.join(prior).canonicalize().expect("root"));
        assert!(!records[0].stored.interrupted);
        assert_eq!(
            delete(&account.join(waiting), "rec-dddd").expect_err("active writer").kind(),
            io::ErrorKind::WouldBlock
        );
        drop(ongoing);
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            let (records, _) = recover_prior_sessions(&account, active).expect("recover interrupted");
            if let Some(interrupted) = records.iter().find(|r| r.stored.manifest.recording_id == "rec-dddd") {
                assert!(interrupted.stored.interrupted);
                break;
            }
            assert!(Instant::now() < until, "interrupted recording not discovered");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn writer_indexes_samples_and_recovers_interrupted_sessions_independently() {
        let root = tempfile::tempdir().expect("root");
        let mut a = Writer::open(root.path().into(), manifest("rec-abcd")).expect("writer");
        let b = Writer::open(root.path().into(), manifest("rec-def0")).expect("writer");
        for sequence in 1..=2 {
            assert_eq!(
                a.enqueue(JournalEvent::Sample {
                    sample: Sample {
                        timing: Due {
                            track_id: "track".into(),
                            configuration_revision: 1,
                            sequence,
                            elapsed_us: sequence * 1000,
                            scheduled_us: sequence * 1000,
                            missed_intervals: 0
                        },
                        payload: Payload::Unavailable {
                            availability: Availability::Unknown
                        }
                    }
                }),
                Enqueue::Queued
            );
        }
        assert_eq!(
            a.enqueue(JournalEvent::Marker {
                marker: Marker {
                    sequence: 1,
                    elapsed_us: 1000,
                    submitted_us: 2500,
                    origin: "mcp".into(),
                    text: "External impact".into(),
                    tags: vec!["impact".into()],
                    severity: crate::recording::Severity::Warning,
                    exclusion_reason: Some("External disturbance".into()),
                }
            }),
            Enqueue::Queued
        );
        assert_eq!(
            a.enqueue(JournalEvent::Control {
                event: ControlEvent {
                    sequence: 1,
                    elapsed_us: 2000,
                    state: crate::recording::ControlState {
                        focused: true,
                        prepared_flags: 1,
                        ..Default::default()
                    }
                }
            }),
            Enqueue::Queued
        );
        let diagnostic = crate::recording::ScriptDiagnostic::parse(
            r#"CYPHER_DIAG_V1 {"version":1,"link_number":1,"source_sequence":3,"source_clock_us":500,"metric":"tick_interval","unit":"microseconds","value":100}"#,
        ).expect("typed diagnostic");
        assert_eq!(
            a.enqueue(JournalEvent::ScriptDiagnostic {
                event: ScriptDiagnosticEvent {
                    sequence: 1,
                    elapsed_us: 2500,
                    object_id: "fixture".into(),
                    diagnostic,
                    missing_source_sequences: Some(1),
                    sequence_nonmonotonic: false,
                    source_clock_regressed: false,
                    feed_lines_lost_before: 0,
                },
            }),
            Enqueue::Queued
        );
        a.finish(Terminal {
            end_us: 3000,
            reason: "manual".into(),
        });
        drop(b);
        let until = Instant::now() + Duration::from_secs(3);
        while !a.status().finalized && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(a.status().finalized && a.status().error.is_none());
        assert_eq!(a.status().samples_written, 2);
        assert_eq!(a.status().markers_written, 1);
        assert_eq!(a.status().control_events_written, 1);
        assert_eq!(a.status().script_diagnostics_written, 1);
        let status = a.status();
        assert!((1..=QUEUE_CAPACITY).contains(&status.peak_queue_depth));
        assert!(status.total_enqueue_to_index_us >= status.peak_enqueue_to_index_us);

        let journal = fs::read(root.path().join("rec-abcd/journal.jsonl")).expect("journal");
        let index = fs::read_to_string(root.path().join("rec-abcd/index.jsonl")).expect("index");
        for line in index.lines() {
            let entry: IndexEntry = serde_json::from_str(line).expect("entry");
            let start = entry.journal_offset as usize;
            let end = start + entry.length as usize;
            let _: JournalEvent = serde_json::from_slice(&journal[start..end]).expect("indexed event");
        }
        let until = Instant::now() + Duration::from_secs(3);
        let all = loop {
            let sessions = recover(root.path()).expect("recover");
            if sessions.len() == 2 || Instant::now() >= until {
                break sessions;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(all.len(), 2);
        assert!(!all[0].interrupted && all[1].interrupted);
        assert!(delete(root.path(), "../other").is_err());
        delete(root.path(), "rec-abcd").expect("delete one");
        assert!(root.path().join("rec-def0").is_dir());
    }

    #[test]
    fn indexed_window_reconstructs_from_prior_keyframe_and_deltas() {
        use crate::object_properties::{Frame, Freshness, Observation, Snapshot, Source};
        use crate::recording::Delta;
        use serde_json::json;
        use std::collections::BTreeMap;
        let root = tempfile::tempdir().expect("root");
        let mut writer = Writer::open(root.path().into(), manifest("rec-1234")).expect("writer");
        let mut prior = Snapshot {
            schema_version: 1,
            object_id: "object".into(),
            region_handle: 1,
            sampled_at_unix_ms: 0,
            revision: "0".into(),
            fields: BTreeMap::new(),
            faces: BTreeMap::new(),
            extra: BTreeMap::new(),
        };
        let mut expected = Vec::new();
        for sequence in 0..5 {
            let mut snapshot = prior.clone();
            snapshot.revision = sequence.to_string();
            snapshot.sampled_at_unix_ms = sequence;
            snapshot.fields.insert(
                "transform.position".into(),
                Observation::available(json!([sequence, 0, 0]), Source::ViewerState, Freshness::Cached, Some(Frame::Region)),
            );
            // Both the keyframe and subsequent delta carry JSON numeric face keys.
            // Remove a face on sequence 3 to cover the tombstone path as well.
            snapshot.faces.insert(
                2,
                BTreeMap::from([(
                    "face.glow".into(),
                    Observation::available(json!(sequence as f64 / 10.0), Source::ViewerState, Freshness::Cached, None),
                )]),
            );
            if sequence == 3 {
                snapshot.faces.remove(&2);
            }
            let payload = if sequence == 0 {
                Payload::Keyframe {
                    snapshot: snapshot.clone(),
                }
            } else {
                Payload::Delta {
                    delta: Delta::between(&prior, &snapshot).expect("delta"),
                }
            };
            assert_eq!(
                writer.enqueue(JournalEvent::Sample {
                    sample: Sample {
                        timing: Due {
                            track_id: "track".into(),
                            configuration_revision: 1,
                            sequence,
                            elapsed_us: sequence * 1000,
                            scheduled_us: sequence * 1000,
                            missed_intervals: 0
                        },
                        payload
                    }
                }),
                Enqueue::Queued
            );
            expected.push(snapshot.clone());
            prior = snapshot;
        }
        writer.finish(Terminal {
            end_us: 5000,
            reason: "manual".into(),
        });
        let until = Instant::now() + Duration::from_secs(3);
        while !writer.status().finalized && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        let window = read_track_interval(root.path(), "rec-1234", "track", 2000, 4000, 3).expect("window");
        assert!(!window.truncated);
        assert_eq!(
            window.samples.into_iter().filter_map(|sample| sample.snapshot).collect::<Vec<_>>(),
            expected[2..]
        );
        let first = read_track_window(
            root.path(),
            "rec-1234",
            "track",
            WindowRequest {
                start_us: 0,
                end_us: 4000,
                limit: 1,
                after_sequence: None,
            },
        )
        .expect("first page");
        assert!(first.truncated);
        assert_eq!(first.samples[0].timing.sequence, 0);
        let second = read_track_window(
            root.path(),
            "rec-1234",
            "track",
            WindowRequest {
                start_us: 0,
                end_us: 4000,
                limit: 4,
                after_sequence: Some(0),
            },
        )
        .expect("next page");
        assert!(!second.truncated);
        assert_eq!(
            second.samples.into_iter().filter_map(|sample| sample.snapshot).collect::<Vec<_>>(),
            expected[1..]
        );
    }

    #[test]
    fn journal_budget_ends_capture_with_readable_partial_index() {
        let root = tempfile::tempdir().expect("root");
        let event = JournalEvent::Sample {
            sample: Sample {
                timing: Due {
                    track_id: "track".into(),
                    configuration_revision: 1,
                    sequence: 1,
                    elapsed_us: 1000,
                    scheduled_us: 1000,
                    missed_intervals: 0,
                },
                payload: Payload::Unavailable {
                    availability: Availability::Unknown,
                },
            },
        };
        let length = serde_json::to_vec(&event).expect("encoded").len() as u64 + 1;
        let index = IndexEntry {
            journal_offset: 0,
            length,
            sequence: Some(1),
            elapsed_us: 1000,
            track_id: Some("track".into()),
            keyframe: false,
        };
        let limit = length + serde_json::to_vec(&index).expect("index").len() as u64 + 1;
        let writer = Writer::open_bounded(root.path().into(), manifest("rec-9999"), limit).expect("writer");
        assert_eq!(writer.enqueue(event.clone()), Enqueue::Queued);
        let _ = writer.enqueue(event);
        let until = Instant::now() + Duration::from_secs(3);
        while !writer.status().finalized && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        let status = writer.status();
        assert!(status.finalized);
        assert_eq!(status.error.as_deref(), Some("journal_budget_exceeded"));
        assert_eq!(status.samples_written, 1);
        assert_eq!(
            read_track_interval(root.path(), "rec-9999", "track", 0, 2000, 5)
                .expect("partial")
                .samples
                .len(),
            1
        );
    }

    #[test]
    fn stalled_storage_applies_backpressure_and_stop_releases_sender() {
        let root = tempfile::tempdir().expect("root");
        let (sender, receiver) = mpsc::sync_channel(QUEUE_CAPACITY);
        let mut writer = Writer {
            sender: Some(sender),
            shared: Arc::new(Shared {
                status: Mutex::new(WriterStatus::default()),
                queued: AtomicUsize::new(0),
                peak_queued: AtomicUsize::new(0),
                terminal: Mutex::new(None),
            }),
        };
        let sample = |sequence| JournalEvent::Sample {
            sample: Sample {
                timing: Due {
                    track_id: "track".into(),
                    configuration_revision: 1,
                    sequence,
                    elapsed_us: sequence * 1000,
                    scheduled_us: sequence * 1000,
                    missed_intervals: 0,
                },
                payload: Payload::Unavailable {
                    availability: Availability::Unknown,
                },
            },
        };

        // The worker has made no progress, representing an arbitrarily
        // stalled local write. Admission and cancellation must not wait.
        for sequence in 1..=QUEUE_CAPACITY as u64 {
            assert_eq!(writer.enqueue(sample(sequence)), Enqueue::Queued);
        }
        assert_eq!(writer.enqueue(sample(QUEUE_CAPACITY as u64 + 1)), Enqueue::Full);
        assert_eq!(writer.status().queue_depth, QUEUE_CAPACITY);
        assert_eq!(writer.status().peak_queue_depth, QUEUE_CAPACITY);
        writer.finish(Terminal {
            end_us: 100_000,
            reason: "user_cancelled".into(),
        });
        assert_eq!(writer.enqueue(sample(100)), Enqueue::Closed);

        // The simulated storage worker becomes available after cancellation.
        write_journal(root.path(), &manifest("rec-ab12"), receiver, &writer.shared, MAX_JOURNAL_BYTES).expect("drain");
        let status = writer.status();
        assert!(status.finalized);
        assert_eq!(status.queue_depth, 0);
        assert_eq!(status.samples_written, QUEUE_CAPACITY as u64);
        let window = read_track_interval(root.path(), "rec-ab12", "track", 0, 100_000, QUEUE_CAPACITY).expect("readable drained data");
        assert_eq!(window.samples.len(), QUEUE_CAPACITY);
    }

    #[test]
    fn interrupted_disk_write_keeps_complete_index_prefix() {
        let root = tempfile::tempdir().expect("root");
        let mut writer = Writer::open(root.path().into(), manifest("rec-ab13")).expect("writer");
        assert_eq!(
            writer.enqueue(JournalEvent::Sample {
                sample: Sample {
                    timing: Due {
                        track_id: "track".into(),
                        configuration_revision: 1,
                        sequence: 1,
                        elapsed_us: 1000,
                        scheduled_us: 1000,
                        missed_intervals: 0,
                    },
                    payload: Payload::Unavailable {
                        availability: Availability::Unknown
                    },
                },
            }),
            Enqueue::Queued
        );
        writer.finish(Terminal {
            end_us: 2000,
            reason: "manual".into(),
        });
        let deadline = Instant::now() + Duration::from_secs(3);
        while !writer.status().finalized && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(writer.status().finalized);
        let folder = root.path().join("rec-ab13");
        // Simulate short writes at disk exhaustion without filling the disk.
        for (file, suffix) in [
            ("journal.jsonl", b"{\"event\":".as_slice()),
            ("index.jsonl", b"{\"journal_offset\":".as_slice()),
        ] {
            OpenOptions::new()
                .append(true)
                .open(folder.join(file))
                .expect("append")
                .write_all(suffix)
                .expect("partial row");
        }
        assert_eq!(local_error(&io::Error::from(io::ErrorKind::StorageFull)), "disk_full");
        let window = read_track_interval(root.path(), "rec-ab13", "track", 0, 2000, 4).expect("read committed prefix");
        assert_eq!(window.samples.len(), 1);
        assert_eq!(window.samples[0].timing.sequence, 1);
    }
}
