//! Assistant physics reads isolated from native Build selection and local-ID caches.
use super::*;
use aurora_llsd::{Llsd, llsd_map};
use aurora_net::build::PhysicsReport;
use folderstorm_mcp_bridge::object_properties::{Availability, Freshness, Observation, Source, field_spec};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

const TAG_BASE: u64 = 1 << 61;
static NEXT_TAG: AtomicU64 = AtomicU64::new(TAG_BASE);
const MAX_PENDING: usize = 8;
const MAX_CACHED: usize = 128;
const WAIT: Duration = Duration::from_secs(20);
const CACHE_AGE: Duration = Duration::from_secs(120);
const PATHS: &[&str] = &[
    "physics.shape",
    "physics.density",
    "physics.friction",
    "physics.restitution",
    "physics.gravity_multiplier",
    "physics.data_age",
    "physics.revision",
    "physics.material_code",
    "physics.linkset_physical",
    "physics.linkset_phantom",
    "physics.linkset_temporary",
    "physics.mass_kg",
];

pub(crate) fn physics_cap_field(path: &str) -> bool {
    matches!(
        path,
        "physics.shape"
            | "physics.density"
            | "physics.friction"
            | "physics.restitution"
            | "physics.gravity_multiplier"
            | "physics.data_age"
            | "physics.revision"
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity {
    object: Uuid,
    root: Uuid,
    handle: u64,
    local_id: u32,
}
impl From<&Target> for Identity {
    fn from(target: &Target) -> Self {
        Self {
            object: target.object,
            root: target.root,
            handle: target.handle,
            local_id: target.local_id,
        }
    }
}
struct Batch {
    targets: Vec<Identity>,
    deadline: Instant,
}
struct Cached {
    target: Identity,
    received: Instant,
    tag: u64,
    data: Option<PhysicsReport>,
}
#[derive(Default)]
pub(super) struct Reads {
    pending: HashMap<u64, Batch>,
    cached: HashMap<Uuid, Cached>,
    commands: Vec<BuildCmd>,
}

impl Reads {
    pub(super) fn observe(&mut self, tag: u64, result: &Result<Llsd, String>, now: Instant) {
        let Some(batch) = self.pending.remove(&tag) else { return };
        if now > batch.deadline {
            return;
        }
        if self.cached.len() + batch.targets.len() > MAX_CACHED {
            self.cached.clear();
        }
        for target in batch.targets {
            let data = result.as_ref().ok().and_then(|value| {
                let row = &value[target.object.to_string().as_str()];
                (!row.is_undef()).then(|| PhysicsReport::from_cap(row))
            });
            if self.cached.get(&target.object).is_none_or(|prior| prior.tag <= tag) {
                self.cached.insert(
                    target.object,
                    Cached {
                        target,
                        received: now,
                        tag,
                        data,
                    },
                );
            }
        }
    }

    fn observation(&self, target: &Target, path: &str, requested: Option<u64>, now: Instant) -> Observation {
        let unknown = || Observation::unavailable(Availability::Unknown);
        let Some(entry) = self
            .cached
            .get(&target.object)
            .filter(|entry| entry.target == Identity::from(target))
        else {
            return if requested.is_some() {
                Observation::unavailable(Availability::Pending)
            } else {
                unknown()
            };
        };
        if requested.is_some_and(|tag| entry.tag < tag) {
            return Observation::unavailable(Availability::Pending);
        }
        let Some(data) = entry.data else { return unknown() };
        if path == "physics.revision" {
            return if now.saturating_duration_since(entry.received) <= CACHE_AGE && data.shape_type.is_some() && data.has_materials() {
                Observation::available(
                    json!(format!("phys-{}", entry.tag)),
                    Source::Calculated,
                    if requested.is_some() {
                        Freshness::Refreshed
                    } else {
                        Freshness::Cached
                    },
                    None,
                )
            } else {
                unknown()
            };
        }
        let age = now.saturating_duration_since(entry.received);
        let freshness = if requested.is_some() {
            Freshness::Refreshed
        } else {
            Freshness::Cached
        };
        if path == "physics.data_age" {
            return Observation::available(json!(age.as_secs_f64()), Source::Calculated, freshness, None);
        }
        if age > CACHE_AGE {
            return Observation::unavailable(Availability::Stale);
        }
        let value = match path {
            "physics.shape" => data.shape_type.map(|value| {
                json!(match value {
                    0 => "prim",
                    1 => "none",
                    _ => "convex_hull",
                })
            }),
            "physics.density" => data.density.map(|value| json!(value)),
            "physics.friction" => data.friction.map(|value| json!(value)),
            "physics.restitution" => data.restitution.map(|value| json!(value)),
            "physics.gravity_multiplier" => data.gravity_multiplier.map(|value| json!(value)),
            _ => None,
        };
        value.map_or_else(unknown, |value| Observation::available(value, Source::Received, freshness, None))
    }
}

impl Objects {
    /// A complete, current simulator baseline. Shape-only replies never
    /// authorize an ExtraPhysics update that would invent material values.
    pub(in crate::mcp_bridge) fn physics_baseline(&self, target: &Target, now: Instant) -> Option<(u64, aurora_net::build::PhysicsParams)> {
        let row = self
            .physics
            .cached
            .get(&target.object)
            .filter(|entry| entry.target == Identity::from(target) && now.saturating_duration_since(entry.received) <= CACHE_AGE)?;
        let data = row.data?;
        Some((
            row.tag,
            aurora_net::build::PhysicsParams {
                shape_type: data.shape_type?,
                density: data.density?,
                friction: data.friction?,
                restitution: data.restitution?,
                gravity_multiplier: data.gravity_multiplier?,
            },
        ))
    }

    pub(in crate::mcp_bridge) fn request_physics(&mut self, targets: &[Target], now: Instant) -> Option<u64> {
        self.physics.pending.retain(|_, batch| now < batch.deadline);
        if self.physics.pending.len() >= MAX_PENDING {
            return None;
        }
        let handle = targets.first()?.handle;
        if targets.len() > folderstorm_mcp_bridge::object_properties::MAX_TARGETS || targets.iter().any(|target| target.handle != handle) {
            return None;
        }
        let tag = NEXT_TAG.fetch_add(1, Ordering::Relaxed);
        let ids = targets.iter().map(|target| Llsd::from(target.object)).collect();
        self.physics.commands.push(BuildCmd::Cap {
            handle,
            cap: "GetObjectPhysicsData".into(),
            put: false,
            body: llsd_map! {"object_ids" => Llsd::Array(ids)},
            tag,
        });
        self.physics.pending.insert(
            tag,
            Batch {
                targets: targets.iter().map(Identity::from).collect(),
                deadline: now + WAIT,
            },
        );
        Some(tag)
    }

    pub(in crate::mcp_bridge) fn physics_pending(&self, tag: u64, now: Instant) -> bool {
        self.physics.pending.get(&tag).is_some_and(|batch| now < batch.deadline)
    }

    pub(in crate::mcp_bridge) fn physics_wants(&mut self) -> Vec<BuildCmd> {
        std::mem::take(&mut self.physics.commands)
    }

    pub(in crate::mcp_bridge) fn physics_fields(
        &self,
        world: &World,
        target: &Target,
        requested: Option<u64>,
        now: Instant,
    ) -> BTreeMap<String, Observation> {
        use crate::build::edits::{FLAGS_PHANTOM, FLAGS_TEMPORARY_ON_REZ, FLAGS_USE_PHYSICS};
        let object = world.objects.get(target.idx).filter(|o| o.full_update_serial > 0);
        let root = world.objects.get(target.root_idx).filter(|o| o.full_update_serial > 0);
        PATHS
            .iter()
            .filter_map(|&path| {
                let spec = field_spec(path)?;
                let observation = if physics_cap_field(path) {
                    self.physics.observation(target, path, requested, now)
                } else if path == "physics.mass_kg" {
                    Observation::unavailable(Availability::Unsupported)
                } else {
                    let value = match path {
                        "physics.material_code" => object.map(|o| json!(o.prim_material & 0x0f)),
                        "physics.linkset_physical" => root.map(|o| json!(o.update_flags & FLAGS_USE_PHYSICS != 0)),
                        "physics.linkset_phantom" => root.map(|o| json!(o.update_flags & FLAGS_PHANTOM != 0)),
                        "physics.linkset_temporary" => root.map(|o| json!(o.update_flags & FLAGS_TEMPORARY_ON_REZ != 0)),
                        _ => None,
                    };
                    value.map_or_else(
                        || Observation::unavailable(Availability::Unknown),
                        |value| Observation::available(value, Source::ViewerState, Freshness::Cached, None),
                    )
                };
                Some((path.to_owned(), observation.with_spec(spec)))
            })
            .collect()
    }
}
