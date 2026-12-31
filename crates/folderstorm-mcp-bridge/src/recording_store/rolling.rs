//! Segmented rolling journals. The writer alone changes segment membership;
//! readers hold a shared lease on the set while consuming a committed prefix.
use super::*;
use crate::object_properties::Snapshot;
use crate::recording::Payload;
use std::collections::{BTreeSet, VecDeque};
use std::fs::TryLockError;

const LEASE_DIR: &str = ".rolling-leases";
const PREFIX: &str = "segment-";
const MAX_SEGMENTS: usize = 128;
const TARGET_SEGMENT_BYTES: u64 = 4 * 1024 * 1024;

/// Keep the membership lock beside the recording tree. Windows refuses to
/// rename/remove a directory while a file inside it remains open, even when
/// the caller owns that file's exclusive lock.
fn lease_path(folder: &Path, create: bool) -> io::Result<PathBuf> {
    let root = folder.parent().ok_or_else(invalid_data)?;
    let id = folder
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|id| recording_id(id))
        .ok_or_else(invalid_data)?;
    let directory = root.join(LEASE_DIR);
    if create {
        fs::create_dir_all(&directory)?;
    }
    if !fs::symlink_metadata(&directory)?.file_type().is_dir() || directory.canonicalize()?.parent() != Some(root) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "invalid rolling lease directory"));
    }
    Ok(directory.join(format!("{id}.lock")))
}

fn existing_lease(folder: &Path, writable: bool) -> io::Result<Option<(File, PathBuf)>> {
    let path = match lease_path(folder, false) {
        Ok(path) => path,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.file_type().is_file() && path.canonicalize()?.parent() == path.parent() => {}
        Ok(_) => return Err(io::Error::new(io::ErrorKind::PermissionDenied, "invalid segment lease")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    }
    let file = OpenOptions::new().read(true).write(writable).open(&path)?;
    Ok(Some((file, path)))
}

struct Rotation<'a>(&'a File);

impl Drop for Rotation<'_> {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn try_rotation(file: &File) -> io::Result<Option<Rotation<'_>>> {
    match file.try_lock() {
        Ok(()) => Ok(Some(Rotation(file))),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

#[derive(Debug)]
struct SegmentInfo {
    path: PathBuf,
    bytes: u64,
    events: u64,
    max_elapsed_us: u64,
}

struct SegmentWriter {
    info: SegmentInfo,
    journal: File,
    index: File,
    offset: u64,
    opened_at_us: u64,
    tracks: BTreeSet<String>,
}

impl SegmentWriter {
    fn open(folder: &Path, number: u64, opened_at_us: u64) -> io::Result<Self> {
        let path = folder.join(format!("{PREFIX}{number:016x}"));
        fs::create_dir(&path)?;
        let journal = new_file(&path.join("journal.jsonl"))?;
        let index = new_file(&path.join("index.jsonl"))?;
        Ok(Self {
            info: SegmentInfo {
                path,
                bytes: 0,
                events: 0,
                max_elapsed_us: 0,
            },
            journal,
            index,
            offset: 0,
            opened_at_us,
            tracks: BTreeSet::new(),
        })
    }

    fn append(&mut self, encoded: &EncodedEvent) -> io::Result<()> {
        self.journal.write_all(&encoded.data)?;
        self.index.write_all(&encoded.indexed)?;
        self.offset += encoded.entry.length;
        self.info.events += 1;
        self.info.bytes += encoded.bytes();
        self.info.max_elapsed_us = self.info.max_elapsed_us.max(encoded.entry.elapsed_us);
        Ok(())
    }

    fn sync(&self) -> io::Result<()> {
        self.journal.sync_all()?;
        self.index.sync_all()
    }

    fn close(self) -> io::Result<SegmentInfo> {
        self.sync()?;
        Ok(self.info)
    }
}

fn remove_segment(folder: &Path, segment: &SegmentInfo) -> io::Result<()> {
    if !fs::symlink_metadata(&segment.path)?.file_type().is_dir() || segment.path.canonicalize()?.parent() != Some(folder) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "invalid recording segment"));
    }
    fs::remove_file(segment.path.join("index.jsonl"))?;
    fs::remove_file(segment.path.join("journal.jsonl"))?;
    fs::remove_dir(&segment.path)
}

fn evict(folder: &Path, closed: &mut VecDeque<SegmentInfo>, cutoff: u64, retained: &mut u64, evicted: &mut u64) -> io::Result<()> {
    // Segment maxima may be equal or out of order (late camera readback or
    // marker). Any whole closed segment strictly before the cutoff can go.
    let mut current = 0;
    while current < closed.len() {
        if closed[current].max_elapsed_us < cutoff || closed[current].events == 0 {
            let segment = closed.remove(current).ok_or_else(invalid_data)?;
            remove_segment(folder, &segment)?;
            *retained = retained.saturating_sub(segment.bytes);
            *evicted = evicted.saturating_add(segment.events);
        } else {
            current += 1;
        }
    }
    Ok(())
}

fn independent_sample(
    event: &mut JournalEvent,
    tracks: &mut BTreeSet<String>,
    snapshots: &mut BTreeMap<String, Snapshot>,
    config: &Config,
) -> io::Result<()> {
    let JournalEvent::Sample { sample } = event else { return Ok(()) };
    let track = &sample.timing.track_id;
    if !config.tracks.iter().any(|configured| configured.track_id == *track) {
        return Err(invalid_data());
    }
    let first = tracks.insert(track.clone());
    match &sample.payload {
        Payload::Keyframe { snapshot } => {
            snapshots.insert(track.clone(), snapshot.clone());
        }
        Payload::Delta { delta } => {
            let snapshot = delta.apply(snapshots.get(track).ok_or_else(invalid_data)?);
            if first {
                sample.payload = Payload::Keyframe {
                    snapshot: snapshot.clone(),
                };
            }
            snapshots.insert(track.clone(), snapshot);
        }
        Payload::Unavailable { .. } => {
            snapshots.remove(track);
        }
    }
    Ok(())
}

fn update_retention(shared: &Shared, cutoff: u64, retained: u64, evicted: u64) {
    if let Ok(mut state) = shared.status.lock() {
        state.retained_start_us = Some(cutoff);
        state.retained_bytes = retained;
        state.evicted_events = evicted;
    }
}

pub(super) fn write(folder: &Path, config: &Config, receiver: mpsc::Receiver<QueuedEvent>, shared: &Shared, budget: u64) -> io::Result<()> {
    let retention = config.rolling_retention_ms.ok_or_else(invalid_data)? * 1000;
    let folder = folder.canonicalize()?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(lease_path(&folder, true)?)?;
    lock.lock()?;
    let mut number = 0;
    let mut active = SegmentWriter::open(&folder, number, 0)?;
    lock.unlock()?;
    if let Ok(mut state) = shared.status.lock() {
        state.ready = true;
        state.retained_start_us = Some(0);
    }
    let mut closed = VecDeque::<SegmentInfo>::new();
    let mut snapshots = BTreeMap::new();
    let mut watermark = 0_u64;
    let mut cutoff = 0_u64;
    let mut retained = 0_u64;
    let mut evicted = 0_u64;
    let segment_span = retention / 4;
    // The global budget is always authoritative. A busy reader can defer
    // rotation, never allow exceeding this hard byte ceiling.
    let segment_bytes = TARGET_SEGMENT_BYTES.min((budget / 4).max(MAX_EVENT_BYTES as u64));
    for QueuedEvent { mut event, enqueued } in receiver {
        decrement_queue(shared);
        let next_watermark = watermark.max(event_index(&event, 0, 0).elapsed_us);
        let rotate = active.info.events != 0
            && (next_watermark.saturating_sub(active.opened_at_us) >= segment_span || active.info.bytes >= segment_bytes);
        let expired = closed.iter().any(|s| s.max_elapsed_us < cutoff);
        if (rotate || expired)
            && let Some(_rotation) = try_rotation(&lock)?
        {
            if expired {
                active.sync()?;
                evict(&folder, &mut closed, cutoff, &mut retained, &mut evicted)?;
                update_retention(shared, cutoff, retained, evicted);
            }
            if rotate {
                if closed.len() + 2 > MAX_SEGMENTS {
                    return Err(io::Error::new(io::ErrorKind::StorageFull, BUDGET_ERROR));
                }
                closed.push_back(active.close()?);
                number += 1;
                active = SegmentWriter::open(&folder, number, next_watermark)?;
            }
        }
        independent_sample(&mut event, &mut active.tracks, &mut snapshots, config)?;
        let encoded = EncodedEvent::new(&event, active.offset)?;
        if retained.saturating_add(encoded.bytes()) > budget {
            return Err(io::Error::new(io::ErrorKind::StorageFull, BUDGET_ERROR));
        }
        active.append(&encoded)?;
        retained += encoded.bytes();
        watermark = next_watermark;
        cutoff = watermark.saturating_sub(retention);
        record_committed(shared, &event, enqueued, &encoded, retained, Some(cutoff), evicted);
        // Only evict after the newer event's index is committed. After a
        // crash a reader derives the cutoff from retained committed data.
        if closed.iter().any(|s| s.max_elapsed_us < cutoff)
            && let Some(_rotation) = try_rotation(&lock)?
        {
            active.sync()?;
            evict(&folder, &mut closed, cutoff, &mut retained, &mut evicted)?;
            update_retention(shared, cutoff, retained, evicted);
        }
    }
    // The final worker can wait for any active readers; no frame-thread
    // work or queued event remains. The terminal clock is durable before
    // using it to remove the final expired segments.
    closed.push_back(active.close()?);
    if let Some(terminal) = write_terminal(&folder, shared)? {
        cutoff = watermark.max(terminal.end_us).saturating_sub(retention);
    }
    lock.lock()?;
    evict(&folder, &mut closed, cutoff, &mut retained, &mut evicted)?;
    lock.unlock()?;
    update_retention(shared, cutoff, retained, evicted);
    Ok(())
}

pub(super) struct ReadSegment {
    pub(super) index: BufReader<File>,
    pub(super) journal: File,
    pub(super) index_end: u64,
    journal_end: u64,
}

impl ReadSegment {
    pub(super) fn open(folder: &Path) -> io::Result<Self> {
        let index_file = open_recording_file(folder, "index.jsonl")?;
        let journal = open_recording_file(folder, "journal.jsonl")?;
        let index_end = index_file.metadata()?.len();
        let journal_end = journal.metadata()?.len();
        if index_end > MAX_JOURNAL_BYTES || journal_end > MAX_JOURNAL_BYTES {
            return Err(invalid_data());
        }
        Ok(Self {
            index: BufReader::new(index_file),
            journal,
            index_end,
            journal_end,
        })
    }

    pub(super) fn next_entry(&mut self, line: &mut String) -> io::Result<Option<(u64, IndexEntry)>> {
        line.clear();
        let offset = self.index.stream_position()?;
        if offset >= self.index_end
            || self.index.read_line(line)? == 0
            || self.index.stream_position()? > self.index_end
            || !line.ends_with('\n')
        {
            return Ok(None);
        }
        if line.len() > 4096 {
            return Err(invalid_data());
        }
        let entry: IndexEntry = serde_json::from_str(line).map_err(|_| invalid_data())?;
        if !(1..=MAX_EVENT_BYTES as u64).contains(&entry.length) {
            return Err(invalid_data());
        }
        if entry
            .journal_offset
            .checked_add(entry.length)
            .is_none_or(|end| end > self.journal_end)
        {
            // A crash may leave a complete index row referring to a short
            // data tail. Only its preceding committed prefix is readable.
            self.index_end = offset;
            return Ok(None);
        }
        Ok(Some((offset, entry)))
    }
}

/// Snapshot all committed index lengths under the membership lease. The
/// writer may append to the newest segment concurrently, but this reader
/// will never follow beyond its original prefix or lose an open segment.
pub(super) struct ReadSet {
    pub(super) segments: Vec<ReadSegment>,
    pub(super) cutoff: Option<u64>,
    _lease: Option<File>,
}

impl ReadSet {
    pub(super) fn open(folder: &Path) -> io::Result<Self> {
        let manifest: Option<Manifest> = recovery_file(&folder.join("manifest.json"), MAX_MANIFEST_BYTES);
        let Some(retention) = manifest.and_then(|m| m.config.rolling_retention_ms) else {
            return Ok(Self {
                segments: vec![ReadSegment::open(folder)?],
                cutoff: None,
                _lease: None,
            });
        };
        if !(1000..=crate::recording::MAX_DURATION_MS).contains(&retention) {
            return Err(invalid_data());
        }
        let (lease, _) =
            existing_lease(folder, false)?.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "rolling lease unavailable"))?;
        lease.lock_shared()?;
        let mut paths = Vec::new();
        let mut seen_segments = 0;
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(suffix) = name.to_str().and_then(|n| n.strip_prefix(PREFIX)) else {
                continue;
            };
            if suffix.len() != 16
                || !suffix.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                || !entry.file_type()?.is_dir()
                || entry.path().canonicalize()?.parent() != Some(folder)
            {
                return Err(invalid_data());
            }
            seen_segments += 1;
            if seen_segments > MAX_SEGMENTS {
                return Err(invalid_data());
            }
            // A crash while opening or removing a segment may leave a partial
            // directory. There is no committed readable pair in that case.
            if entry.path().join("journal.jsonl").exists() && entry.path().join("index.jsonl").exists() {
                paths.push(entry.path());
            }
        }
        paths.sort();
        let mut segments = Vec::with_capacity(paths.len());
        let mut bytes = 0_u64;
        let mut watermark = recovery_file::<Terminal>(&folder.join("terminal.json"), 4096).map_or(0, |terminal| terminal.end_us);
        for path in paths {
            let mut segment = ReadSegment::open(&path)?;
            bytes = bytes.saturating_add(segment.index_end).saturating_add(segment.journal_end);
            if bytes > MAX_JOURNAL_BYTES {
                return Err(invalid_data());
            }
            let mut line = String::new();
            while let Some((_, entry)) = segment.next_entry(&mut line)? {
                watermark = watermark.max(entry.elapsed_us);
            }
            segment.index.rewind()?;
            segments.push(segment);
        }
        Ok(Self {
            segments,
            cutoff: Some(watermark.saturating_sub(retention * 1000)),
            _lease: Some(lease),
        })
    }
}

/// Prevent removal while a rolling reader has opened its segment set. The
/// lease file is in the session root's dedicated sibling directory.
pub(super) fn delete_lease(folder: &Path) -> io::Result<Option<(File, PathBuf)>> {
    let Some((lock, path)) = existing_lease(folder, true)? else {
        return Ok(None);
    };
    match lock.try_lock() {
        Ok(()) => Ok(Some((lock, path))),
        Err(TryLockError::WouldBlock) => Err(io::Error::new(io::ErrorKind::WouldBlock, "recording reader is still active")),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

pub(super) fn remove_deleted_lease(folder: &Path) -> io::Result<()> {
    if let Some((lock, path)) = delete_lease(folder)? {
        drop(lock);
        remove_lease_file(&path)?;
    }
    Ok(())
}

pub(super) fn remove_lease_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}
