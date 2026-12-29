//! Private scene feed for the local renderer. Never register this operation
//! on the HTTP or MCP interfaces. Asset references are per-region slots,
//! resolved by the same NetClient that owns the agent's authenticated caps.
use aurora_net::{
    NetClient, NetEvent,
    fetch::{FetchRequest, Lane},
};
use aurora_prim::{TextureEntry, VolumeParams, te};
use base64::{Engine, engine::general_purpose::STANDARD};
use glam::{Quat, Vec3};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

struct Part {
    parent: u32,
    pos: Vec3,
    q: Quat,
    size: Vec3,
    avatar: bool,
    volume: VolumeParams,
    faces: Option<Arc<TextureEntry>>,
}

type TerrainLayers = ([Uuid; 4], [f32; 4], [f32; 4], f32);

#[derive(Default)]
pub struct Feed {
    region: Option<u64>,
    caps: HashMap<u64, String>,
    parts: HashMap<u32, Part>,
    terrain: Option<TerrainLayers>,
    slots: HashMap<(Uuid, bool), u64>,
    requested: HashSet<u64>,
    pending: HashMap<u64, u64>,
    queue: VecDeque<(u64, Uuid, bool)>,
    ready: VecDeque<(u64, String)>,
    key: u64,
    epoch: u64,
    stream: Option<String>,
    active: Option<Instant>,
}

impl Feed {
    fn change(&mut self, handle: u64) {
        if self.region != Some(handle) {
            self.region = Some(handle);
            self.parts.clear();
            self.terrain = None;
            self.slots.clear();
            self.epoch += 1;
            self.clear_stream();
        }
    }
    fn clear_stream(&mut self) {
        self.requested.clear();
        self.pending.clear();
        self.queue.clear();
        self.ready.clear();
        self.active = None;
    }
    pub fn event(&mut self, e: &NetEvent) {
        match e {
            NetEvent::LoggedIn(r) => self.change(r.region_handle()),
            NetEvent::MainRegionChanged { handle } | NetEvent::AgentMovementComplete { handle, .. } => self.change(*handle),
            NetEvent::RegionHandshake(info) if info.is_main => {
                self.change(info.handle);
                self.terrain = Some((
                    info.terrain_detail,
                    info.terrain_start_height,
                    info.terrain_height_range,
                    info.water_height,
                ));
            }
            NetEvent::Capabilities { handle, caps } => {
                if let Some(url) = caps.get("ViewerAsset") {
                    if self.caps.len() > 32 {
                        self.caps.retain(|h, _| Some(*h) == self.region);
                    }
                    self.caps.insert(*handle, url.clone());
                }
            }
            NetEvent::ObjectUpdates { handle, objects } if Some(*handle) == self.region => {
                for o in objects {
                    if (!o.is_avatar() && o.pcode != 9) || !o.position.is_finite() || !o.scale.is_finite() || !o.rotation.is_finite() {
                        self.parts.remove(&o.local_id);
                        continue;
                    }
                    if self.parts.len() >= 32768 && !self.parts.contains_key(&o.local_id) {
                        continue;
                    }
                    self.parts.insert(
                        o.local_id,
                        Part {
                            parent: o.parent_id,
                            pos: o.position,
                            q: o.rotation,
                            size: o.scale.clamp(Vec3::splat(0.01), Vec3::splat(128.)),
                            avatar: o.is_avatar(),
                            volume: o.volume,
                            faces: o.texture_entry.clone(),
                        },
                    );
                }
            }
            NetEvent::TerseUpdates { handle, updates } if Some(*handle) == self.region => {
                for o in updates {
                    if let Some(p) = self.parts.get_mut(&o.local_id)
                        && o.position.is_finite()
                        && o.rotation.is_finite()
                    {
                        p.pos = o.position;
                        p.q = o.rotation;
                    }
                }
            }
            NetEvent::ObjectsKilled { handle, local_ids } if Some(*handle) == self.region => {
                for id in local_ids {
                    self.parts.remove(id);
                }
            }
            _ => {}
        }
    }
    pub fn tick(&mut self, net: &NetClient) {
        if self.active.is_some_and(|at| at.elapsed() > Duration::from_secs(15)) {
            for key in self.pending.keys() {
                net.fetcher.cancel(*key);
            }
            self.clear_stream();
            self.stream = None;
        }
        for result in net.fetch_results.try_iter().take(6) {
            if let Some(slot) = self.pending.remove(&result.key)
                && let Ok(data) = result.data
                && data.len() <= 8 * 1024 * 1024
                && self.ready.len() < 12
            {
                self.ready.push_back((slot, STANDARD.encode(data)));
            }
        }
        if self.ready.len() >= 5 || self.pending.len() >= 5 {
            return;
        }
        let Some(base) = self.region.and_then(|h| self.caps.get(&h)) else {
            return;
        };
        if let Some((slot, id, mesh)) = self.queue.pop_front() {
            let kind = if mesh { "mesh_id" } else { "texture_id" };
            let sep = if base.contains('?') {
                "&"
            } else if base.ends_with('/') {
                "?"
            } else {
                "/?"
            };
            self.key += 1;
            self.pending.insert(self.key, slot);
            net.fetcher.request(FetchRequest {
                key: self.key,
                url: format!("{base}{sep}{kind}={id}"),
                range: None,
                priority: 1000.,
                lane: Lane::Bulk,
                accept: if mesh { "application/vnd.ll.mesh" } else { "image/x-j2c" },
            });
        }
    }
    pub fn snapshot(&mut self, scene: &crate::scene::Scene, origin: Vec3, local: Option<u32>, args: &Value) -> Result<Value, &'static str> {
        let stream = args["stream"].as_str().filter(|s| s.len() == 36).ok_or("renderer required")?;
        if self.stream.as_deref() != Some(stream) {
            self.clear_stream();
            self.stream = Some(stream.to_string());
        }
        self.active = Some(Instant::now());
        let mut data = scene.snapshot(origin, local);
        let mut nearby = Vec::new();
        for (&id, p) in &self.parts {
            let (mut pos, mut q, mut parent) = (p.pos, p.q, p.parent);
            for _ in 0..8 {
                if parent == 0 {
                    break;
                }
                let Some(root) = self.parts.get(&parent) else { break };
                if root.avatar {
                    break;
                }
                pos = root.pos + root.q * pos;
                q = root.q * q;
                parent = root.parent;
            }
            let d = pos.distance_squared(origin);
            if parent == 0 && d < 96. * 96. && Some(id) != local {
                nearby.push((d, id, pos, q));
            }
        }
        nearby.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut visible = Vec::new();
        let mut asset = |id: Uuid, mesh: bool| {
            if id.is_nil() || id == te::BLANK_TEXTURE || id == te::TRANSPARENT_TEXTURE || id == te::IMG_DEFAULT || self.slots.len() >= 65536
            {
                return 0;
            }
            let next = self.slots.len() as u64 + 1;
            let slot = *self.slots.entry((id, mesh)).or_insert(next);
            if self.queue.len() < 160 && self.requested.len() < 1400 && self.requested.insert(slot) {
                self.queue.push_back((slot, id, mesh));
            }
            slot
        };
        if let Some((ids, start, range, water)) = self.terrain {
            data["terrain"] = json!({"x":self.region.map(|h|h>>32),"y":self.region.map(|h|h&0xffff_ffff),"layers":ids.map(|id|asset(id,false)),"start":start,"range":range,"water":water});
        }
        for (_, id, pos, q) in nearby.into_iter().take(750) {
            let p = &self.parts[&id];
            if p.avatar {
                visible.push(json!([pos.to_array(), p.size.to_array(), q.to_array(), true]));
                continue;
            }
            let mesh = p.volume.sculpt.filter(|s| s.is_mesh()).map_or(0, |s| asset(s.texture, true));
            let mut faces = Vec::new();
            if let Some(te) = &p.faces {
                let n = te
                    .faces
                    .iter()
                    .rposition(|face| te.faces.first() != Some(face))
                    .map_or(1, |i| i + 1);
                for f in te.faces.iter().take(n.min(45)) {
                    let mut tint = f.color;
                    if f.texture == te::TRANSPARENT_TEXTURE || f.texture == te::WATER_EXCLUSION_TEXTURE {
                        tint[3] = 0.;
                    }
                    let slot = if tint[3] > 0. { asset(f.texture, false) } else { 0 };
                    faces.push(json!([
                        slot,
                        tint,
                        [f.scale_s, f.scale_t, f.offset_s, f.offset_t],
                        f.rotation,
                        f.fullbright(),
                        f.shiny(),
                        f.glow,
                        f.planar()
                    ]));
                }
            }
            let r = p.volume.to_raw();
            let shape = json!([
                r.path_curve,
                r.profile_curve,
                r.path_begin,
                r.path_end,
                r.path_scale_x,
                r.path_scale_y,
                r.path_shear_x,
                r.path_shear_y,
                r.path_twist,
                r.path_twist_begin,
                r.path_radius_offset,
                r.path_taper_x,
                r.path_taper_y,
                r.path_revolutions,
                r.path_skew,
                r.profile_begin,
                r.profile_end,
                r.profile_hollow
            ]);
            visible.push(json!([
                pos.to_array(),
                p.size.to_array(),
                q.to_array(),
                false,
                mesh,
                shape,
                faces,
                p.volume.cache_key()
            ]));
        }
        let mut assets = Vec::new();
        let mut bytes = 0;
        while bytes < 600000 && assets.len() < 6 {
            let Some((slot, body)) = self.ready.pop_front() else { break };
            bytes += body.len();
            assets.push(json!([slot, body]));
        }
        if let Some(p) = local.and_then(|id| self.parts.get(&id)) {
            data["facing"] = json!(p.q.to_array());
        }
        data["objects"] = Value::Array(visible);
        data["assets"] = Value::Array(assets);
        data["epoch"] = json!(self.epoch);
        Ok(data)
    }
}
