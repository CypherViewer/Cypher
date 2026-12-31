//! Data types retained for legacy camera settings and crash reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum VrState {
    Unavailable,
    Off,
    Starting,
    Active,
    Stopping,
    Failed,
}
impl VrState {
    pub fn engaged(self) -> bool {
        matches!(self, Self::Starting | Self::Active | Self::Stopping)
    }
}
/// One coherent predicted VIEW-space sample, with its coordinate/reference identity.
#[derive(Debug, Clone, Copy)]
pub struct HeadPose {
    pub rotation: glam::Quat,
    pub position: glam::Vec3,
    pub rig_position: glam::Vec3,
    pub generation: u64,
    pub origin: Option<u64>,
    pub revision: u64,
    pub sampled: std::time::Instant,
    pub mode: crate::stereo_view::RigMode,
}
impl HeadPose {
    pub fn fresh(&self) -> bool {
        self.sampled.elapsed() <= std::time::Duration::from_millis(250)
    }
    pub fn matches(&self, origin: Option<u64>, revision: u64) -> bool {
        self.fresh() && self.origin == origin && self.revision == revision
    }
}
