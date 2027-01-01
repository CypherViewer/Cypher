//! Lossless diagnostic encoding of the native independently rasterized geometry.
//! The internal pick record and texture coordinates never leave this module.
use base64::Engine as _;
use folderstorm_mcp_bridge::recording::{CameraDiagnostic, CameraPass, CameraPose};
use glam::Vec3;
use image::ImageEncoder as _;

#[derive(Clone, Copy)]
struct Pixel {
    record: u32,
    depth: f32,
}

fn pixels(raw: &[u8], width: u32, height: u32) -> Option<Vec<Pixel>> {
    if width == 0 || height == 0 || width > 128 || height > 128 || raw.len() != width as usize * height as usize * 16 {
        return None;
    }
    Some(
        raw.as_chunks::<16>()
            .0
            .iter()
            .map(|p| Pixel {
                record: u32::from_le_bytes(p[..4].try_into().unwrap_or_default()),
                depth: f32::from_le_bytes(p[4..8].try_into().unwrap_or_default()),
            })
            .collect(),
    )
}

fn position(pixel: Pixel, x: usize, y: usize, width: usize, height: usize, pose: &CameraPose, aspect: f32) -> Option<Vec3> {
    if pixel.depth <= 0.0 || !pixel.depth.is_finite() {
        return None;
    }
    let z = pose.near_clip_m / pixel.depth;
    let t = (pose.fov_degrees.to_radians() * 0.5).tan();
    let x = (2.0 * (x as f32 + 0.5) / width as f32 - 1.0) * z * t * aspect;
    let y = (1.0 - 2.0 * (y as f32 + 0.5) / height as f32) * z * t;
    let point = Vec3::new(x, y, -z);
    point.is_finite().then_some(point)
}

fn normal(pixels: &[Pixel], x: usize, y: usize, width: usize, height: usize, pose: &CameraPose, aspect: f32) -> Option<Vec3> {
    let sample = |x, y| pixels[y * width + x];
    let center = sample(x, y);
    if center.record == 0 {
        return None;
    }
    let p = position(center, x, y, width, height, pose, aspect)?;
    let neighbor = |nx, ny| {
        let pix = sample(nx, ny);
        (pix.record == center.record)
            .then(|| position(pix, nx, ny, width, height, pose, aspect))
            .flatten()
            .filter(|q| (q.z - p.z).abs() <= (p.z.abs() * 0.1).max(0.05))
    };
    let right = (x + 1 < width)
        .then(|| neighbor(x + 1, y))
        .flatten()
        .map(|q| q - p)
        .or_else(|| (x > 0).then(|| neighbor(x - 1, y)).flatten().map(|q| p - q))?;
    let down = (y + 1 < height)
        .then(|| neighbor(x, y + 1))
        .flatten()
        .map(|q| q - p)
        .or_else(|| (y > 0).then(|| neighbor(x, y - 1)).flatten().map(|q| p - q))?;
    let n = right.cross(down).try_normalize()?;
    Some(if n.dot(-p) < 0.0 { -n } else { n })
}

pub(super) fn encode(
    raw: &[u8],
    width: u32,
    height: u32,
    pose: &CameraPose,
    aspect: f32,
    passes: &[CameraPass],
    records: &[(u32, u8)],
) -> Result<Vec<CameraDiagnostic>, &'static str> {
    let px = pixels(raw, width, height).ok_or("invalid_diagnostic_raster")?;
    let (w, h) = (width as usize, height as usize);
    let mut images = Vec::new();
    for &pass in passes {
        if pass == CameraPass::Color {
            continue;
        }
        let mut rgba = Vec::with_capacity(w * h * 4);
        for (i, p) in px.iter().copied().enumerate() {
            let x = i % w;
            let y = i / w;
            let encoded = match pass {
                CameraPass::Depth => position(p, x, y, w, h, pose, aspect).map_or([0; 4], |v| (-v.z).to_le_bytes()),
                CameraPass::Normals => normal(&px, x, y, w, h, pose, aspect).map_or([0; 4], |n| {
                    let c = |f: f32| ((f.clamp(-1.0, 1.0) * 0.5 + 0.5) * 255.0).round() as u8;
                    [c(n.x), c(n.y), c(n.z), 255]
                }),
                CameraPass::ObjectId => records
                    .iter()
                    .find(|(record, _)| *record == p.record)
                    .map_or([0; 4], |(_, id)| [*id, 0, 0, 255]),
                CameraPass::Color => unreachable!(),
            };
            rgba.extend_from_slice(&encoded);
        }
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
            .map_err(|_| "diagnostic_encoding_failed")?;
        let encoding = match pass {
            CameraPass::Depth => "view_depth_f32_le_rgba8_metres",
            CameraPass::Normals => "view_geometric_normal_rgb8_alpha_valid",
            CameraPass::ObjectId => "recording_local_ordinal_r8_alpha_valid",
            CameraPass::Color => unreachable!(),
        };
        images.push(CameraDiagnostic {
            pass,
            encoding: encoding.into(),
            png_base64: base64::engine::general_purpose::STANDARD.encode(bytes),
        });
    }
    Ok(images)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn planar_native_raster_preserves_depth_normal_and_only_authorized_ordinals() {
        let pose = CameraPose {
            region_handle: 1,
            position: [0.; 3],
            focus: [1., 0., 0.],
            up: [0., 0., 1.],
            fov_degrees: 90.,
            near_clip_m: 0.25,
            target_object_id: None,
            target_avatar_id: None,
            target_full_update_serial: None,
        };
        let mut raw = Vec::new();
        for record in [7_u32, 7, 7, 7, 99, 99, 7, 99, 0] {
            raw.extend_from_slice(&record.to_le_bytes());
            raw.extend_from_slice(&(if record == 0 { 0.0_f32 } else { 0.125_f32 }).to_le_bytes());
            raw.extend_from_slice(&[0; 8]);
        }
        let images = encode(
            &raw,
            3,
            3,
            &pose,
            1.,
            &[CameraPass::Depth, CameraPass::Normals, CameraPass::ObjectId],
            &[(7, 2)],
        )
        .unwrap();
        let decode = |image: &CameraDiagnostic| {
            image::load_from_memory(&base64::engine::general_purpose::STANDARD.decode(&image.png_base64).unwrap())
                .unwrap()
                .to_rgba8()
        };
        let d = decode(&images[0]);
        assert_eq!(f32::from_le_bytes(d.get_pixel(0, 0).0), 2.0);
        assert_eq!(d.get_pixel(2, 2).0, [0; 4]);
        let n = decode(&images[1]);
        assert_eq!(n.get_pixel(0, 0).0, [128, 128, 255, 255]);
        let ids = decode(&images[2]);
        assert_eq!(ids.get_pixel(0, 0).0, [2, 0, 0, 255]);
        assert_eq!(ids.get_pixel(1, 1).0, [0; 4]);
    }
}
