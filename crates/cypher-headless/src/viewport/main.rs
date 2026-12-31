//! Only this process opens Vulkan. Its stdin and stdout are private
//! pipes of the authenticated frame service. No simulator login here.
// intel_tex_2's Linux archive depends on the C++ exception personality.
// SAFETY: no foreign symbols are exposed, this just links the runtime.
#[cfg(target_os = "linux")]
#[link(name = "stdc++")]
unsafe extern "C" {}
#[cfg(target_os = "linux")]
mod camera;
#[cfg(target_os = "linux")]
mod world;
// Use the desktop viewer's region composition and noise directly.
#[cfg(target_os = "linux")]
#[path = "../../../aurora-viewer/src/world/terrain_composition.rs"]
mod terrain;

#[cfg(target_os = "linux")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use aurora_render::{AntiAliasing, RenderSettings, Renderer};
    use std::io::{self, BufRead, Write};
    use std::time::Instant;
    struct Diagnostics;
    impl log::Log for Diagnostics {
        fn enabled(&self, m: &log::Metadata) -> bool {
            m.level() <= log::Level::Warn
        }
        fn log(&self, r: &log::Record) {
            if self.enabled(r.metadata()) {
                eprintln!("{} {}", r.level(), r.args());
            }
        }
        fn flush(&self) {}
    }
    let _ = log::set_logger(&Diagnostics);
    log::set_max_level(log::LevelFilter::Warn);
    if let Some(cache) = std::env::var_os("XDG_CACHE_HOME") {
        aurora_render::pipeline_cache::configure(std::path::PathBuf::from(cache).join("aurora"), aurora_version::version());
    }
    let mut args = std::env::args().skip(1);
    let width: u32 = args.next().ok_or("missing width")?.parse()?;
    let height: u32 = args.next().ok_or("missing height")?.parse()?;
    if !(256..=1920).contains(&width) || !(144..=1080).contains(&height) {
        return Err("invalid frame size".into());
    }
    let mut gpu = Renderer::offscreen(width, height, |info| {
        eprintln!("Aurora GPU {} ({})", info.name, info.backend);
        RenderSettings {
            aa: AntiAliasing::Fxaa,
            shadow_resolution: 1024,
            ..Default::default()
        }
    })?;
    let mut scene = world::World::default();
    let start = Instant::now();
    let mut out = io::stdout().lock();
    let mut tag = 0;
    for line in io::stdin().lock().lines() {
        let mut request: serde_json::Value = serde_json::from_str(&line?)?;
        let high = matches!(width, 1280 | 768 | 1920 | 1024);
        request["high"] = high.into();
        let value = |key: &str, min: f32, max: f32| -> f32 { (request[key].as_f64().unwrap_or_default() as f32).clamp(min, max) };
        let camera = [
            value("yaw", -10000., 10000.),
            value("pitch", 0.06, 1.57),
            value("distance", 3., 75.),
            start.elapsed().as_secs_f32(),
        ];
        let lists = scene.draw(&mut gpu, &request)?;
        tag += 1;
        let now = Instant::now();
        let mut pixels = None;
        // The threaded backend can answer on the following frame. Never return
        // pixels from an earlier camera request, including after a teleport.
        for _ in 0..8 {
            if gpu.failed() || gpu.device_lost() {
                return Err("render device unavailable".into());
            }
            gpu.capture_request = true;
            gpu.capture_scene = true;
            let mut frame = camera::frame(camera, width as f32 / height as f32);
            frame.shadows = high;
            if high {
                frame.sharpen = 0.25;
            }
            let stats = gpu.render_world_texture_capture(frame, &lists);
            if tag == 1 {
                eprintln!("Frame draws {}", stats.draws);
            }
            pixels = gpu.captured.take();
            if pixels.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        let (w, h, data) = pixels.ok_or("no frame readback")?;
        if w != width || h != height || data.len() != width as usize * height as usize * 4 {
            return Err("unexpected output dimensions".into());
        }
        if tag == 1 {
            eprintln!("First Aurora frame {w} x {h} in {:?}", now.elapsed());
        }
        out.write_all(&data)?;
        out.flush()?;
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Cypher viewport requires Linux");
}
