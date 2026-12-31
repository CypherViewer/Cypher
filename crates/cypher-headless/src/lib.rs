//! Cypher's renderer-free Linux session worker.
#[cfg(target_os = "linux")]
mod control;
#[cfg(target_os = "linux")]
mod controller;
#[cfg(target_os = "linux")]
#[path = "../../aurora-viewer/src/machine_id.rs"]
#[expect(
    dead_code,
    reason = "Shared desktop device ID module includes platform and statistics helpers outside the headless login path"
)]
mod machine_id;
#[cfg(target_os = "linux")]
mod native;
#[cfg(target_os = "linux")]
mod route;
#[cfg(target_os = "linux")]
mod scene;
#[cfg(target_os = "linux")]
mod worker;

#[cfg(target_os = "linux")]
mod hosted;
#[cfg(target_os = "linux")]
pub use control::run;
#[cfg(target_os = "linux")]
pub use hosted::Hosted;
