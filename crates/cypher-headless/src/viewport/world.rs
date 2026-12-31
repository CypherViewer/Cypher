//! Reconstruct the local scene with Aurora's primitive generator, mesh
//! decoder, JPEG 2000 decoder and world draw records. Temporary references
//! exist for one worker generation only. No browser-facing asset endpoint.
use aurora_mesh::vertex::Vertex;
use aurora_render::{DrawCmd, DrawLists, DrawRecord, MeshAlloc, MipLevel, Renderer, flags};
use base64::{Engine, engine::general_purpose::STANDARD};
use glam::{Mat4, Quat, Vec3};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

type Error = Box<dyn std::error::Error>;

#[derive(Default)]
pub struct World {
    high: bool,
    stream: Option<String>,
    last: Option<Instant>,
    data: Value,
    epoch: u64,
    meshes: HashMap<(u8, u64), Vec<Option<MeshAlloc>>>,
    textures: HashMap<u64, (u32, bool)>,
    records: Vec<u32>,
    used: usize,
    land: Option<MeshAlloc>,
    land_hash: u64,
    pending: HashMap<u64, Vec<u8>>,
    failed: HashSet<u64>,
}

fn number(v: &Value) -> f32 {
    v.as_f64().unwrap_or_default() as f32
}
fn triple(v: &Value) -> Vec3 {
    Vec3::new(number(&v[0]), number(&v[1]), number(&v[2]))
}
fn vec4(v: &Value) -> [f32; 4] {
    std::array::from_fn(|i| number(&v[i]))
}

fn upload(gpu: &mut Renderer, pos: &[[f32; 3]], normals: &[[f32; 3]], uvs: &[[f32; 2]], idx: &[u16]) -> Option<MeshAlloc> {
    if pos.is_empty() || idx.is_empty() || pos.len() > 65535 || idx.iter().any(|&i| usize::from(i) >= pos.len()) {
        return None;
    }
    let vertices = pos
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            Vertex::new(
                p,
                normals.get(i).copied().unwrap_or([0., 0., 1.]),
                uvs.get(i).copied().unwrap_or_default(),
            )
        })
        .collect::<Vec<_>>();
    gpu.upload_mesh(&vertices, idx)
}
fn parametric(gpu: &mut Renderer, fields: &Value) -> Vec<Option<MeshAlloc>> {
    let raw = aurora_prim::RawShape {
        path_curve: fields[0].as_i64().unwrap_or_default() as _,
        profile_curve: fields[1].as_i64().unwrap_or_default() as _,
        path_begin: fields[2].as_i64().unwrap_or_default() as _,
        path_end: fields[3].as_i64().unwrap_or_default() as _,
        path_scale_x: fields[4].as_i64().unwrap_or_default() as _,
        path_scale_y: fields[5].as_i64().unwrap_or_default() as _,
        path_shear_x: fields[6].as_i64().unwrap_or_default() as _,
        path_shear_y: fields[7].as_i64().unwrap_or_default() as _,
        path_twist: fields[8].as_i64().unwrap_or_default() as _,
        path_twist_begin: fields[9].as_i64().unwrap_or_default() as _,
        path_radius_offset: fields[10].as_i64().unwrap_or_default() as _,
        path_taper_x: fields[11].as_i64().unwrap_or_default() as _,
        path_taper_y: fields[12].as_i64().unwrap_or_default() as _,
        path_revolutions: fields[13].as_i64().unwrap_or_default() as _,
        path_skew: fields[14].as_i64().unwrap_or_default() as _,
        profile_begin: fields[15].as_i64().unwrap_or_default() as _,
        profile_end: fields[16].as_i64().unwrap_or_default() as _,
        profile_hollow: fields[17].as_i64().unwrap_or_default() as _,
    };
    aurora_prim::generate_volume(&raw.to_params(), 2.)
        .faces
        .iter()
        .map(|f| upload(gpu, &f.positions, &f.normals, &f.uvs, &f.indices))
        .collect()
}

fn mesh(gpu: &mut Renderer, data: &[u8], high: bool) -> Option<Vec<Option<MeshAlloc>>> {
    let header = aurora_mesh::parse_header(data).ok()?;
    for i in if high { [3, 2, 1, 0] } else { [2, 1, 3, 0] } {
        if let Some((start, len)) = header.lods[i]
            && let Some(lod) = data.get(start..start.checked_add(len)?)
            && let Ok(faces) = aurora_mesh::decode_lod(lod)
        {
            if faces.iter().map(|f| f.positions.len()).sum::<usize>() > 150000 {
                continue;
            }
            return Some(
                faces
                    .iter()
                    .take(45)
                    .map(|f| upload(gpu, &f.positions, &f.normals, &f.uvs, &f.indices))
                    .collect(),
            );
        }
    }
    None
}

fn texture(gpu: &mut Renderer, data: &[u8], high: bool) -> Option<(u32, bool)> {
    let info = aurora_assets::j2k_info(data)?;
    if info.width.max(info.height) > 4096 {
        return None;
    }
    let mut discard = 0;
    while (info.width.max(info.height) >> discard) > (if high { 1024 } else { 512 }) && discard < info.levels.saturating_sub(1) {
        discard += 1;
    }
    let image = aurora_assets::decode_j2k(data, discard).ok()?;
    let n = usize::from(image.components);
    if n == 0 || n > 4 || image.width.max(image.height) > 1024 {
        return None;
    }
    let mut pixels = Vec::with_capacity(image.data.len() / n * 4);
    let mut mask = false;
    for p in image.data.chunks_exact(n) {
        let (r, g, b, a) = match p {
            [v] => (*v, *v, *v, 255),
            [v, a] => (*v, *v, *v, *a),
            [r, g, b] => (*r, *g, *b, 255),
            [r, g, b, a] => (*r, *g, *b, *a),
            _ => return None,
        };
        mask |= a < 100;
        pixels.extend_from_slice(&[r, g, b, a]);
    }
    if pixels.len() != image.width as usize * image.height as usize * 4 {
        return None;
    }
    let chain = aurora_render::build_mips(image.width, image.height, pixels, 11);
    let mips = chain
        .iter()
        .map(|(width, height, data)| MipLevel {
            width: *width,
            height: *height,
            data,
        })
        .collect::<Vec<_>>();
    Some((gpu.create_texture(&mips)?, mask))
}

fn mannequin(gpu: &mut Renderer) -> Vec<Option<MeshAlloc>> {
    // Base viewer meshes, neutral studio mannequin until the appearance
    // pipeline is attached. Lower the arms from the bind pose.
    [
        include_bytes!("../../../aurora-viewer/assets/character/avatar_upper_body.llm").as_slice(),
        include_bytes!("../../../aurora-viewer/assets/character/avatar_lower_body.llm").as_slice(),
        include_bytes!("../../../aurora-viewer/assets/character/avatar_head.llm").as_slice(),
    ]
    .into_iter()
    .enumerate()
    .map(|(part, bytes)| {
        let mut m = aurora_assets::parse_llm(bytes).ok()?;
        for (p, n) in m.positions.iter_mut().zip(&mut m.normals) {
            let mut v = Vec3::from_array(*p);
            if part == 0 && v.y.abs() > 0.14 {
                let sign = v.y.signum();
                let pivot = Vec3::new(0., sign * 0.17, 1.49);
                let q = Quat::from_rotation_x(-sign * 1.42 * ((v.y.abs() - 0.14) / 0.12).clamp(0., 1.));
                v = pivot + q * (v - pivot);
                *n = (q * Vec3::from_array(*n)).to_array();
            }
            v.z -= 0.94;
            *p = v.to_array();
        }
        upload(gpu, &m.positions, &m.normals, &m.uvs, m.faces.as_flattened())
    })
    .collect()
}

fn terrain(gpu: &mut Renderer, land: &Value, layers: &Value) -> Option<MeshAlloc> {
    let cm = land["cm"].as_array()?;
    let step = number(&land["step"]);
    let side = land["side"].as_u64()? as usize;
    if !(2..=128).contains(&side) || cm.len() != side * side {
        return None;
    }
    let mut v = vec![];
    let mut idx = vec![];

    let comp = crate::terrain::Composition {
        start_height: vec4(&layers["start"]),
        height_range: vec4(&layers["range"]),
        origin_x: number(&layers["x"]) as f64,
        origin_y: number(&layers["y"]) as f64,
    };
    for (i, z) in cm.iter().enumerate() {
        let x = (i % side) as f32 * step;
        let y = (i / side) as f32 * step;
        let h = number(z) * 0.01;
        let slope = |j: usize| cm.get(j).filter(|v| !v.is_null()).map_or(0., |v| h - number(v) * 0.01);
        let normal = Vec3::new(slope(i + 1), slope(i + side), step).normalize_or_zero();
        let rx = x + number(&land["x"]);
        let ry = y + number(&land["y"]);
        let value = comp.value_at([256, 256], rx, ry, h);
        v.push(Vertex::new([rx, ry, h], normal.to_array(), [value, comp.blend_noise(rx, ry)]));
        if i % side + 1 < side && i + side + 1 < cm.len() && [i, i + 1, i + side, i + side + 1].iter().all(|&j| !cm[j].is_null()) {
            let a = i as u16;
            let b = (i + side) as u16;
            idx.extend_from_slice(&[a, a + 1, b, a + 1, b + 1, b]);
        }
    }
    if idx.is_empty() {
        return None;
    }
    gpu.upload_mesh(&v, &idx)
}

impl World {
    fn read(&mut self, req: &Value) -> Result<Value, Error> {
        let profile = req["name"].as_str().ok_or("missing profile")?;
        if profile.is_empty() || profile.len() > 32 || !profile.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-') {
            return Err("invalid profile".into());
        }
        let path = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("runtime unavailable")?)
            .join(format!("cypher-{profile}/control.sock"));
        let mut socket = UnixStream::connect(path)?;
        socket.set_read_timeout(Some(Duration::from_secs(4)))?;
        let stream = self.stream.get_or_insert_with(|| uuid::Uuid::new_v4().to_string());
        let message = json!({"op":"native","args":{"instance":req["instance"],"stream":stream}});
        writeln!(socket, "{message}")?;
        let mut line = Vec::new();
        BufReader::new(socket.take(24 * 1024 * 1024)).read_until(b'\n', &mut line)?;
        let mut response: Value = serde_json::from_slice(&line)?;
        if !response["result"].is_object() {
            return Err("worker changed or detached".into());
        }
        Ok(response["result"].take())
    }

    fn submit(&mut self, gpu: &mut Renderer, lists: &mut DrawLists, m: MeshAlloc, record: DrawRecord, mask: bool) {
        if self.used >= 12000 {
            return;
        }
        let id = if let Some(&id) = self.records.get(self.used) {
            gpu.records.set_if_changed(id, record);
            id
        } else {
            let id = gpu.records.alloc(record);
            self.records.push(id);
            id
        };
        self.used += 1;
        let cmd = DrawCmd {
            index_count: m.index_count,
            first_index: m.index_offset,
            base_vertex: m.vertex_offset as i32,
            record: id,
            bounds: [0.; 4],
        };
        let transform = Mat4::from_cols_array_2d(&record.model);
        let terrain = record.flags[0] & flags::TERRAIN != 0;
        let blend = record.base_color[3] < 0.999;
        let glow = record.emissive[3] > 0.;
        if self.high {
            let caster = aurora_render::ShadowCaster {
                cmd,
                center: transform.w_axis.truncate(),
                radius: if terrain {
                    384.
                } else {
                    transform
                        .x_axis
                        .length()
                        .max(transform.y_axis.length())
                        .max(transform.z_axis.length())
                        .max(2.)
                },
                alpha: mask || blend,
                two_sided: !terrain,
            };
            if terrain {
                lists.terrain_shadow_casters.push(caster)
            } else {
                lists.shadow_casters.push(caster)
            }
        }
        if glow && !blend {
            lists.glow.push(cmd);
        }
        if terrain {
            lists.terrain.push(cmd);
        } else if blend {
            lists.blend.push(cmd);
            lists.blend_glow.push(glow);
            lists.blend_double_sided.push(true);
        } else if mask {
            lists.mask_two_sided.push(cmd);
        } else {
            lists.opaque_two_sided.push(cmd);
        }
    }

    fn person(&mut self, gpu: &mut Renderer, lists: &mut DrawLists, model: Mat4, own: bool) {
        let key = (2, 0);
        let faces = self.meshes.entry(key).or_insert_with(|| mannequin(gpu)).clone();
        for (i, m) in faces.iter().enumerate() {
            if let Some(m) = m {
                let base_color = match i {
                    2 => [0.52, 0.58, 0.62, 1.],
                    1 => [0.08, 0.09, 0.11, 1.],
                    _ if own => [0.05, 0.43, 0.21, 1.],
                    _ => [0.07, 0.22, 0.42, 1.],
                };
                self.submit(
                    gpu,
                    lists,
                    *m,
                    DrawRecord {
                        model: model.to_cols_array_2d(),
                        base_color,
                        ..Default::default()
                    },
                    false,
                );
            }
        }
    }

    pub fn draw(&mut self, gpu: &mut Renderer, req: &Value) -> Result<DrawLists, Error> {
        self.high = req["high"] == true;
        let demo = req["demo"] == true;
        if !demo && self.last.is_none_or(|at| at.elapsed() > Duration::from_millis(280)) {
            let mut next = self.read(req)?;
            let epoch = next["epoch"].as_u64().unwrap_or_default();
            if self.epoch != epoch {
                for (_, faces) in self.meshes.drain() {
                    for m in faces.into_iter().flatten() {
                        gpu.free_mesh(m);
                    }
                }
                for (_, (slot, _)) in self.textures.drain() {
                    gpu.free_texture(slot);
                }
                self.land_hash = 0;
                self.failed.clear();
                self.pending.clear();
                self.epoch = epoch;
            }
            if let Some(assets) = next["assets"].take().as_array() {
                for a in assets {
                    if let (Some(slot), Some(text)) = (a[0].as_u64(), a[1].as_str())
                        && let Ok(raw) = STANDARD.decode(text)
                        && self.pending.len() < 64
                    {
                        self.pending.insert(slot, raw);
                    }
                }
            }
            self.data = next;
            self.last = Some(Instant::now());
        }
        let data = self.data.take();
        let origin = triple(&data["origin"]);
        let mut lists = DrawLists::default();
        self.used = 0;
        let mut made = 0;
        let land = &data["land"];
        if land.is_object() {
            let hash = land["cm"]
                .as_array()
                .into_iter()
                .flatten()
                .fold(1_u64, |h, z| h.wrapping_mul(31).wrapping_add(z.as_i64().unwrap_or(i64::MIN) as u64));
            if self.land_hash != hash {
                if let Some(m) = self.land.take() {
                    gpu.free_mesh(m);
                }
                self.land = terrain(gpu, land, &data["terrain"]);
                self.land_hash = hash;
            }
            if let Some(m) = self.land {
                let mut slots = [None; 4];
                for (i, slot) in slots.iter_mut().enumerate() {
                    let key = data["terrain"]["layers"][i].as_u64().unwrap_or_default();
                    if key != 0
                        && self.textures.len() < 512
                        && let Some(raw) = self.pending.remove(&key)
                        && let Some(pair) = texture(gpu, &raw, self.high)
                    {
                        self.textures.insert(key, pair);
                    }
                    *slot = self.textures.get(&key).map(|p| p.0);
                }
                // Use Aurora's classic terrain pass once a detail texture arrives.
                let mut record = DrawRecord {
                    model: Mat4::from_translation(-origin).to_cols_array_2d(),
                    ..Default::default()
                };
                if let Some(&fallback) = slots.iter().flatten().next() {
                    record.tex = slots.map(|v| v.unwrap_or(fallback));
                    record.uv_st = [12., 12., 0., 0.];
                    record.mat_uv = [256., 256., 0., 0.];
                    record.flags[0] = flags::TERRAIN;
                } else {
                    record.base_color = [0.20, 0.34, 0.115, 1.];
                }
                self.submit(gpu, &mut lists, m, record, false);
            }
        }
        let q = if data["facing"].is_array() {
            Quat::from_array(vec4(&data["facing"]))
        } else {
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)
        };
        self.person(gpu, &mut lists, Mat4::from_quat(q), true);
        if demo {
            let faces = self
                .meshes
                .entry((3, 0))
                .or_insert_with(|| {
                    aurora_prim::generate_volume(&Default::default(), 2.)
                        .faces
                        .iter()
                        .map(|f| upload(gpu, &f.positions, &f.normals, &f.uvs, &f.indices))
                        .collect()
                })
                .clone();
            for m in faces.into_iter().flatten() {
                self.submit(
                    gpu,
                    &mut lists,
                    m,
                    DrawRecord {
                        model: Mat4::from_scale_rotation_translation(Vec3::new(14., 14., 0.2), Quat::IDENTITY, Vec3::new(0., 0., -1.05))
                            .to_cols_array_2d(),
                        base_color: [0.25, 0.32, 0.4, 1.],
                        ..Default::default()
                    },
                    false,
                )
            }
        }
        for obj in data["objects"].as_array().into_iter().flatten() {
            let at = triple(&obj[0]) - origin;
            let q = Quat::from_array(vec4(&obj[2]));
            if obj[3] == true {
                self.person(gpu, &mut lists, Mat4::from_rotation_translation(q, at), false);
                continue;
            }
            let size = triple(&obj[1]);
            let model = Mat4::from_scale_rotation_translation(size, q, at).to_cols_array_2d();
            let slot = obj[4].as_u64().unwrap_or_default();
            let key = if slot == 0 {
                (0, obj[7].as_u64().unwrap_or_default())
            } else {
                (1, slot)
            };
            if !self.meshes.contains_key(&key) && self.meshes.len() < 2200 && made < 24 {
                let faces = if slot == 0 {
                    Some(parametric(gpu, &obj[5]))
                } else {
                    self.pending.remove(&slot).and_then(|bytes| mesh(gpu, &bytes, self.high))
                };
                if let Some(faces) = faces {
                    self.meshes.insert(key, faces);
                    made += 1;
                }
            }
            let Some(faces) = self.meshes.get(&key).cloned() else { continue };
            for (i, m) in faces.into_iter().enumerate() {
                let Some(m) = m else { continue };
                let f = if obj[6][i].is_array() { &obj[6][i] } else { &obj[6][0] };
                let mut rec = DrawRecord {
                    model,
                    ..Default::default()
                };
                let mut masked = false;
                if f.is_array() {
                    rec.base_color = vec4(&f[1]);
                    if rec.base_color[3] < 0.08 {
                        continue;
                    }
                    rec.uv_st = vec4(&f[2]);
                    rec.params[0] = number(&f[3]);
                    // Same texture-entry lighting as scene::te_record_base in the viewer.
                    let shiny = f[5].as_u64().unwrap_or_default() as usize & 3;
                    rec.params[2] = [0.85, 0.45, 0.30, 0.15][shiny];
                    rec.emissive[3] = number(&f[6]);
                    if shiny != 0 {
                        rec.flags[0] |= flags::LEGACY_MAT;
                        let s = shiny as f32 * 0.25;
                        let linear = s.powf(2.2);
                        rec.legacy = [0., 0., s, s];
                        rec.spec_color = [linear, linear, linear, 1.];
                    }
                    if f[7] == true {
                        rec.flags[0] |= flags::PLANAR;
                    }
                    if f[4] == true {
                        rec.flags[0] |= flags::FULLBRIGHT;
                    }
                    let id = f[0].as_u64().unwrap_or_default();
                    if id != 0
                        && self.textures.len() < 512
                        && made < 24
                        && let Some(raw) = self.pending.remove(&id)
                    {
                        if let Some(pair) = texture(gpu, &raw, self.high) {
                            self.textures.insert(id, pair);
                        } else {
                            self.failed.insert(id);
                        }
                        made += 1;
                    }
                    if let Some(&(slot, mask)) = self.textures.get(&id) {
                        rec.tex[0] = slot;
                        if mask {
                            masked = true;
                            rec.flags[0] |= flags::ALPHA_MASK;
                        }
                    }
                }
                self.submit(gpu, &mut lists, m, rec, masked);
            }
        }
        while self.records.len() > self.used {
            if let Some(id) = self.records.pop() {
                gpu.records.free(id);
            }
        }
        if made > 0 {
            eprintln!(
                "Scene draws {} geometries {} textures {}",
                self.used,
                self.meshes.len(),
                self.textures.len()
            );
        }
        self.data = data;
        Ok(lists)
    }
}
