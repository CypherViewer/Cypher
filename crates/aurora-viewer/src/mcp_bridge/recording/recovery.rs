//! Restart recovery is scoped to one locked viewer profile and one grid/account
//! digest. The current login must reauthorize recorded targets before retrieval.
use super::*;
use crate::world::World;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io;

fn account_root(world: &World) -> PathBuf {
    let mut digest = Sha256::new();
    digest.update(b"cypher-recording-account-v1\0");
    digest.update(world.agent_id.as_bytes());
    digest.update([0_u8]);
    digest.update(world.social_grid.as_bytes());
    let scope = digest.finalize().iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    crate::settings::config_dir().join("mcp-recordings").join("accounts").join(scope)
}

pub(crate) fn session_root(world: &World, session: &str) -> PathBuf {
    account_root(world).join(session)
}

type DiscoveryResult = io::Result<(Vec<(recording_store::RecoveredRecording, Option<u64>)>, bool)>;

#[derive(Default)]
pub(super) struct Recovery {
    requested: bool,
    worker: Option<mpsc::Receiver<DiscoveryResult>>,
    entries: BTreeMap<String, recording_store::RecoveredRecording>,
    retained_cutoffs: BTreeMap<String, u64>,
    deleting: BTreeMap<String, mpsc::Receiver<bool>>,
    deletion_failed: BTreeSet<String>,
    deleted: BTreeSet<String>,
    truncated: bool,
    failed: bool,
}

impl Recovery {
    pub(super) fn start(&mut self, world: &World, session: &str) -> Result<(), ToolError> {
        if self.requested {
            return Ok(());
        }
        let root = account_root(world);
        let active = session.to_owned();
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("cypher-recording-recovery".into())
            .spawn(move || {
                let result = recording_store::recover_prior_sessions(&root, &active).map(|(records, mut truncated)| {
                    let records = records
                        .into_iter()
                        .filter_map(|entry| {
                            let id = &entry.stored.manifest.recording_id;
                            match recording_store::retained_start_us(&entry.root, id) {
                                Ok(cutoff) => Some((entry, cutoff)),
                                Err(_) => {
                                    truncated = true;
                                    None
                                }
                            }
                        })
                        .collect();
                    (records, truncated)
                });
                let _ = tx.send(result);
            })
            .map_err(|_| err(ErrorCode::Internal, "could not start recording recovery"))?;
        self.worker = Some(rx);
        self.requested = true;
        Ok(())
    }

    pub(super) fn poll(&mut self) {
        if let Some(worker) = &self.worker {
            match worker.try_recv() {
                Ok(Ok((recordings, truncated))) => {
                    self.truncated = truncated;
                    let mut ambiguous = BTreeSet::new();
                    for (record, cutoff) in recordings {
                        let id = record.stored.manifest.recording_id.clone();
                        if ambiguous.contains(&id) {
                            continue;
                        }
                        if let Some(cutoff) = cutoff {
                            self.retained_cutoffs.insert(id.clone(), cutoff);
                        }
                        if self.entries.insert(id.clone(), record).is_some() {
                            self.entries.remove(&id);
                            self.retained_cutoffs.remove(&id);
                            ambiguous.insert(id);
                            self.truncated = true;
                        }
                    }
                    self.worker = None;
                }
                Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected) => {
                    self.failed = true;
                    self.worker = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let mut finished = Vec::new();
        for (id, worker) in &self.deleting {
            match worker.try_recv() {
                Ok(success) => finished.push((id.clone(), success)),
                Err(mpsc::TryRecvError::Disconnected) => finished.push((id.clone(), false)),
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        for (id, success) in finished {
            self.deleting.remove(&id);
            if success {
                self.entries.remove(&id);
                self.retained_cutoffs.remove(&id);
                self.deleted.insert(id);
            } else {
                self.deletion_failed.insert(id);
            }
        }
    }

    fn descriptor(&self, id: &str, current_session: &str) -> Option<Value> {
        let entry = self.entries.get(id)?;
        let stored = &entry.stored;
        Some(
            json!({"recording_id":id,"viewer_session":current_session,"recovered":true,"created_at_unix_ms":stored.manifest.created_at_unix_ms,
            "phase":if stored.interrupted {"interrupted"} else {"stopped"},"interrupted":stored.interrupted,
            "terminal":stored.terminal,"retained_start_us":self.retained_cutoffs.get(id),"track_ids":stored.manifest.config.tracks.iter().map(|track| &track.track_id).collect::<Vec<_>>(),
            "deleting":self.deleting.contains_key(id),"delete_failed":self.deletion_failed.contains(id)}),
        )
    }

    pub(super) fn list(&self, current_session: &str) -> Value {
        json!({"pending":self.worker.is_some(),"failed":self.failed,"truncated":self.truncated,
            "recordings":self.entries.keys().filter_map(|id| self.descriptor(id,current_session)).collect::<Vec<_>>()})
    }

    pub(super) fn query_source(&self, id: &str, track_id: &str) -> Result<(PathBuf, recording::TrackConfig, bool), ToolError> {
        if self.deleting.contains_key(id) {
            return Err(err(ErrorCode::Busy, "recording deletion in progress"));
        }
        let record = self
            .entries
            .get(id)
            .ok_or_else(|| err(ErrorCode::NotFound, "recording not found in this or recovered account sessions"))?;
        let track = record
            .stored
            .manifest
            .config
            .tracks
            .iter()
            .find(|track| track.track_id == track_id)
            .cloned()
            .ok_or_else(|| err(ErrorCode::NotFound, "recording track not found"))?;
        Ok((record.root.clone(), track, !record.stored.interrupted))
    }

    pub(super) fn call(&mut self, name: &str, id: &str, current_session: &str, query_busy: bool) -> Option<Result<Value, ToolError>> {
        if name == tool::DELETE && self.deleted.contains(id) {
            return Some(Ok(json!({"recording_id":id,"deleted":true})));
        }
        let record = self.entries.get(id)?;
        match name {
            tool::STATUS | tool::STOP => Some(Ok(self.descriptor(id, current_session)?)),
            tool::START => Some(Err(err(
                ErrorCode::NotAllowed,
                "recovered recording is historical and cannot be restarted",
            ))),
            tool::DELETE => {
                if query_busy {
                    return Some(Err(err(ErrorCode::Busy, "wait for the recording query before deleting")));
                }
                if !self.deleting.contains_key(id) {
                    let root = record.root.clone();
                    let recording_id = id.to_owned();
                    let (tx, rx) = mpsc::sync_channel(1);
                    if std::thread::Builder::new()
                        .name("cypher-recording-recovered-delete".into())
                        .spawn(move || {
                            let _ = tx.send(recording_store::delete(&root, &recording_id).is_ok());
                        })
                        .is_err()
                    {
                        return Some(Err(err(ErrorCode::Internal, "could not start recording deletion")));
                    }
                    self.deleting.insert(id.to_owned(), rx);
                    self.deletion_failed.remove(id);
                }
                Some(Ok(self.descriptor(id, current_session)?))
            }
            _ => None,
        }
    }
}
