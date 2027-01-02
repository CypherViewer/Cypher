//! Encode native UI draw data independently of the streamed world. The
//! desktop test harness uses this same encoder to exercise the browser path.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use egui::TextureId;
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    io::Write,
};

type Result<T> = std::result::Result<T, &'static str>;
const LIMIT: &str = "panel too large";

// Little-endian packet. The client draws the same clipped triangles and
// premultiplied sRGBA atlas as the viewer, even with the world disabled.
pub(crate) fn packed(ctx: &egui::Context, output: egui::FullOutput, previous: &mut Option<u64>) -> Result<Option<String>> {
    use egui::epaint::{ImageData, Primitive};
    let egui::FullOutput {
        mut textures_delta,
        shapes,
        pixels_per_point,
        ..
    } = output;
    // Take both queues before any fallible encoding. On failure the surface
    // is retired, so even a rejected frame must consume its atlas updates.
    let updates = std::mem::take(&mut textures_delta.set);
    let freed = std::mem::take(&mut textures_delta.free);
    let primitives = ctx.tessellate(shapes, pixels_per_point);
    let mut data = Vec::with_capacity(16384);
    fn word(data: &mut Vec<u8>, n: usize) {
        data.extend_from_slice(&(n as u32).to_le_bytes())
    }
    fn id(texture: TextureId) -> Result<usize> {
        match texture {
            TextureId::Managed(n) if n <= u32::MAX as u64 => Ok(n as usize),
            _ => Err("external textures unavailable"),
        }
    }
    data.extend_from_slice(b"CUI1");
    word(&mut data, updates.values().map(|d| d.len()).sum());
    for (texture, delta) in updates.iter().flat_map(|(id, patches)| patches.iter().map(move |d| (id, d))) {
        word(&mut data, id(*texture)?);
        let ImageData::Color(image) = &delta.image;
        let [w, h] = image.size;
        if w > 4096 || h > 4096 || image.pixels.len() > 4 * 1024 * 1024 {
            return Err(LIMIT);
        }
        let [x, y] = delta.pos.unwrap_or([0, 0]);
        for n in [usize::from(delta.pos.is_some()), x, y, w, h] {
            word(&mut data, n)
        }
        if data.len() + 4 * image.pixels.len() > 16 * 1024 * 1024 {
            return Err(LIMIT);
        }
        data.reserve(image.pixels.len() * 4);
        for c in &image.pixels {
            data.extend_from_slice(&c.to_array());
        }
    }
    word(&mut data, freed.len());
    for t in &freed {
        word(&mut data, id(*t)?)
    }
    let start = data.len();
    word(&mut data, primitives.len());
    for p in primitives {
        let Primitive::Mesh(mesh) = p.primitive else {
            return Err("native callback unavailable");
        };
        word(&mut data, id(mesh.texture_id)?);
        for n in [p.clip_rect.left(), p.clip_rect.top(), p.clip_rect.right(), p.clip_rect.bottom()] {
            data.extend_from_slice(&n.to_le_bytes());
        }
        word(&mut data, mesh.vertices.len());
        word(&mut data, mesh.indices.len());
        if data.len() + mesh.vertices.len() * 20 + mesh.indices.len() * 4 > 16 * 1024 * 1024 {
            return Err(LIMIT);
        }
        for v in mesh.vertices {
            for n in [v.pos.x, v.pos.y, v.uv.x, v.uv.y] {
                data.extend_from_slice(&n.to_le_bytes());
            }
            data.extend_from_slice(&v.color.to_array());
        }
        for n in mesh.indices {
            data.extend_from_slice(&n.to_le_bytes());
        }
    }
    let mut hash = DefaultHasher::new();
    data[start..].hash(&mut hash);
    let signature = hash.finish();
    if *previous == Some(signature) && updates.is_empty() && freed.is_empty() {
        return Ok(None);
    }
    *previous = Some(signature);
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(&data).map_err(|_| LIMIT)?;
    let bytes = encoder.finish().map_err(|_| LIMIT)?;
    if bytes.len() > 1_300_000 {
        return Err(LIMIT);
    }
    Ok(Some(STANDARD.encode(bytes)))
}
