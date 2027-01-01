//! ObjectMedia requests scoped to the exact permitted prim.
use super::*;
use crate::media::entry::{MediaEntry, ObjectMediaData, parse_get_response};
use aurora_llsd::{Llsd, llsd_map};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TAG: AtomicU64 = AtomicU64::new(1 << 60);
const WAIT: Duration = Duration::from_secs(20);
const MAX_PENDING: usize = 8;
const MAX_CACHED: usize = 64;

pub(in crate::mcp_bridge) fn next_media_tag() -> u64 {
    NEXT_TAG.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone)]
struct Read {
    target: Target,
    deadline: Instant,
    updating: bool,
}
struct Cached {
    target: Target,
    tag: u64,
    received: Instant,
    data: Option<ObjectMediaData>,
}
#[derive(Default)]
pub(super) struct Reads {
    pending: HashMap<u64, Read>,
    cached: HashMap<Uuid, Cached>,
    commands: Vec<BuildCmd>,
}

fn get_command(target: &Target, tag: u64) -> BuildCmd {
    BuildCmd::Cap {
        handle: target.handle,
        cap: "ObjectMedia".into(),
        put: false,
        body: llsd_map! {"verb"=>"GET","object_id"=>target.object},
        tag,
    }
}

impl Reads {
    pub(super) fn observe(&mut self, tag: u64, response: &Result<Llsd, String>, now: Instant) {
        let Some(mut read) = self.pending.remove(&tag) else { return };
        if now >= read.deadline {
            return;
        }
        if read.updating
            && response
                .as_ref()
                .is_ok_and(|v| !v.has("error") && (!v.has("success") || v["success"].as_bool()))
        {
            read.updating = false;
            self.commands.push(get_command(&read.target, tag));
            self.pending.insert(tag, read);
            return;
        }
        let data = if read.updating {
            None
        } else {
            response
                .as_ref()
                .ok()
                .and_then(|value| parse_get_response(value, read.target.object).ok())
        };
        if self.cached.len() >= MAX_CACHED && !self.cached.contains_key(&read.target.object) {
            self.cached.clear();
        }
        if self.cached.get(&read.target.object).is_none_or(|entry| entry.tag <= tag) {
            self.cached.insert(
                read.target.object,
                Cached {
                    target: read.target,
                    tag,
                    received: now,
                    data,
                },
            );
        }
    }
}
fn same_target(a: &Target, b: &Target) -> bool {
    a.object == b.object && a.root == b.root && a.handle == b.handle && a.local_id == b.local_id
}

impl Objects {
    pub(in crate::mcp_bridge) fn request_media(&mut self, target: &Target, now: Instant) -> Option<u64> {
        self.media.pending.retain(|_, read| now < read.deadline);
        if self.media.pending.len() >= MAX_PENDING {
            return None;
        }
        let tag = next_media_tag();
        self.media.commands.push(get_command(target, tag));
        self.media.pending.insert(
            tag,
            Read {
                target: target.clone(),
                deadline: now + WAIT,
                updating: false,
            },
        );
        Some(tag)
    }

    pub(in crate::mcp_bridge) fn media_pending(&self, tag: u64, now: Instant) -> bool {
        self.media.pending.get(&tag).is_some_and(|read| now < read.deadline)
    }

    pub(in crate::mcp_bridge) fn media_update_started(&mut self, target: Target, tag: u64, now: Instant) {
        self.media.cached.remove(&target.object);
        self.media.pending.insert(
            tag,
            Read {
                target,
                deadline: now + WAIT,
                updating: true,
            },
        );
    }

    pub(in crate::mcp_bridge) fn media_baseline(&self, target: &Target, now: Instant) -> Option<(u64, &ObjectMediaData)> {
        let cached =
            self.media.cached.get(&target.object).filter(|row| {
                same_target(&row.target, target) && now.saturating_duration_since(row.received) <= Duration::from_secs(120)
            })?;
        Some((cached.tag, cached.data.as_ref()?))
    }

    pub(in crate::mcp_bridge) fn media_verified(&self, target: &Target, tag: u64, expected: &[Option<MediaEntry>], now: Instant) -> bool {
        self.media_baseline(target, now)
            .is_some_and(|(seen, data)| seen == tag && data.faces == expected)
    }

    pub(in crate::mcp_bridge) fn media_wants(&mut self) -> Vec<BuildCmd> {
        std::mem::take(&mut self.media.commands)
    }
}
