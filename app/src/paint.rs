//! Texture painting: a layer stack (paint and fill layers, blend modes, painted masks and
//! generated "smart" masks) composited into PBR maps (base colour, roughness, metal, height ->
//! normal, occlusion). Painting happens in texel space: every texel knows its 3D point on the
//! mesh, so a brush paints across UV seams and never stretches.
use crate::geom::*;
use crate::render::TexBuf;
use crate::uvbake::{Baked, MapKind};
use std::collections::HashMap;

const NONE: u32 = u32::MAX;
const PAD: usize = 4;

/// Where each texel sits on the mesh, plus the inputs the smart masks need.
pub struct Surface {
    pub size: usize,
    pub pos: Vec<V3>,
    pub nrm: Vec<V3>,
    /// Texel that supplies this texel's value: itself if on the mesh, the nearest such texel
    /// in the seam padding, NONE outside.
    pub src: Vec<u32>,
    /// 0..1, 0.5 = flat, above = convex edge, below = cavity.
    pub curv: Vec<f32>,
    pub ao: Vec<f32>,
    base_nrm: Option<Vec<[u8; 4]>>,
    cell: f32,
    grid: HashMap<(i32, i32, i32), Vec<u32>>,
    pub key: u64,
}

/// Cheap fingerprint of a mesh's shape and UV layout.
pub fn mesh_key(m: &Mesh) -> u64 {
    let mut h = (m.pos.len() as u64) << 32 ^ (m.faces.len() as u64) << 16 ^ m.uv.len() as u64;
    for (i, q) in m.uv.iter().enumerate().step_by(7) {
        h = h.wrapping_mul(31).wrapping_add(((q[0] * 4096.0) as i64 + (q[1] * 8192.0) as i64 + i as i64) as u64);
    }
    for p in m.pos.iter().step_by(13) {
        h = h.wrapping_mul(131).wrapping_add(((p.x + p.y * 3.0 + p.z * 7.0) * 1e4) as i64 as u64);
    }
    h
}

impl Surface {
    pub fn build(m: &Mesh, size: usize, baked: Option<&Baked>) -> Option<Surface> {
        if !m.has_uv() {
            return None;
        }
        let n = size * size;
        let mut pos = vec![V3::default(); n];
        let mut nrm = vec![v3(0.0, 1.0, 0.0); n];
        let mut curv = vec![0.5f32; n];
        let mut valid = vec![false; n];
        let vcurv = vertex_curvature(m);
        for (ti, tri) in m.tris.iter().enumerate() {
            let f = m.tri_face[ti] as usize;
            let face = &m.faces[f];
            let corner = |vi: u32| face.iter().position(|&x| x == vi).unwrap_or(0);
            let px: Vec<[f32; 2]> = tri.iter().map(|&vi| m.uv[m.fuv[f][corner(vi)] as usize]).map(|q| [q[0] * size as f32, (1.0 - q[1]) * size as f32]).collect();
            let area = (px[1][0] - px[0][0]) * (px[2][1] - px[0][1]) - (px[2][0] - px[0][0]) * (px[1][1] - px[0][1]);
            if area.abs() < 1e-9 {
                continue;
            }
            let x0 = px.iter().map(|q| q[0]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
            let x1 = (px.iter().map(|q| q[0]).fold(f32::MIN, f32::max).ceil() as usize).min(size);
            let y0 = px.iter().map(|q| q[1]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
            let y1 = (px.iter().map(|q| q[1]).fold(f32::MIN, f32::max).ceil() as usize).min(size);
            for y in y0..y1 {
                for x in x0..x1 {
                    let (sx, sy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w1 = ((px[2][0] - px[0][0]) * (sy - px[0][1]) - (sx - px[0][0]) * (px[2][1] - px[0][1])) / -area;
                    let w2 = ((px[1][0] - px[0][0]) * (sy - px[0][1]) - (sx - px[0][0]) * (px[1][1] - px[0][1])) / area;
                    let w0 = 1.0 - w1 - w2;
                    if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                        continue;
                    }
                    let i = y * size + x;
                    let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                    pos[i] = m.pos[a] * w0 + m.pos[b] * w1 + m.pos[c] * w2;
                    nrm[i] = (m.vnorm[a] * w0 + m.vnorm[b] * w1 + m.vnorm[c] * w2).norm();
                    curv[i] = vcurv[a] * w0 + vcurv[b] * w1 + vcurv[c] * w2;
                    valid[i] = true;
                }
            }
        }
        if !valid.iter().any(|v| *v) {
            return None;
        }
        // baked detail: occlusion, tangent normal (also sharpens the curvature)
        let fetch = |k: MapKind| -> Option<Vec<[u8; 4]>> {
            let b = baked?;
            let img = &b.maps.iter().find(|m| m.0 == k)?.1;
            Some((0..n).map(|i| img[((i / size) * b.size / size) * b.size + (i % size) * b.size / size]).collect())
        };
        let ao = fetch(MapKind::Occlusion).map_or(vec![1.0; n], |a| a.iter().map(|p| p[0] as f32 / 255.0).collect());
        let base_nrm = fetch(MapKind::TangentNormal);
        if let Some(bn) = &base_nrm {
            let at = |x: usize, y: usize, c: usize| bn[y.min(size - 1) * size + x.min(size - 1)][c] as f32 / 127.5 - 1.0;
            for y in 1..size - 1 {
                for x in 1..size - 1 {
                    let i = y * size + x;
                    if valid[i] {
                        // divergence of the normal map: bumps out are convex
                        let d = (at(x + 1, y, 0) - at(x - 1, y, 0)) + (at(x, y - 1, 1) - at(x, y + 1, 1));
                        curv[i] = (curv[i] + d * 2.0).clamp(0.0, 1.0);
                    }
                }
            }
        }
        // seam padding: each empty texel near the islands reads from its nearest painted texel
        let mut src: Vec<u32> = (0..n as u32).map(|i| if valid[i as usize] { i } else { NONE }).collect();
        for _ in 0..PAD {
            let prev = src.clone();
            for y in 0..size {
                for x in 0..size {
                    let i = y * size + x;
                    if prev[i] != NONE {
                        continue;
                    }
                    for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
                        let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                        if nx >= 0 && ny >= 0 && (nx as usize) < size && (ny as usize) < size && prev[ny as usize * size + nx as usize] != NONE {
                            src[i] = prev[ny as usize * size + nx as usize];
                            break;
                        }
                    }
                }
            }
        }
        let (lo, hi) = m.bounds();
        let cell = ((hi - lo).len() / 96.0).max(1e-5);
        let mut grid: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new();
        for i in 0..n {
            if valid[i] {
                let p = pos[i];
                grid.entry(((p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32)).or_default().push(i as u32);
            }
        }
        Some(Surface { size, pos, nrm, src, curv, ao, base_nrm, cell, grid, key: mesh_key(m) })
    }

    /// Painted texels within `r` of `c` whose normal faces `to_eye` (pass zero to skip).
    pub fn texels_near(&self, c: V3, r: f32, to_eye: V3, out: &mut Vec<(u32, f32)>) {
        out.clear();
        let k = |v: f32| (v / self.cell).floor() as i32;
        for x in k(c.x - r)..=k(c.x + r) {
            for y in k(c.y - r)..=k(c.y + r) {
                for z in k(c.z - r)..=k(c.z + r) {
                    if let Some(v) = self.grid.get(&(x, y, z)) {
                        for &i in v {
                            let d = (self.pos[i as usize] - c).len();
                            if d < r && self.nrm[i as usize].dot(to_eye) > -0.05 {
                                out.push((i, d / r));
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Mean convexity per vertex mapped to 0..1 (0.5 = flat).
pub fn vertex_curvature(m: &Mesh) -> Vec<f32> {
    let nb = m.neighbors();
    (0..m.pos.len())
        .map(|i| {
            if nb[i].is_empty() {
                return 0.5;
            }
            let s: f32 = nb[i].iter().map(|&j| {
                let d = m.pos[i] - m.pos[j as usize];
                d.dot(m.vnorm[i]) / d.len().max(1e-9)
            }).sum::<f32>() / nb[i].len() as f32;
            (0.5 + s * 1.5).clamp(0.0, 1.0)
        })
        .collect()
}

// ---------------------------------------------------------------- noise

fn hash3(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6b343) ^ (y as u32).wrapping_mul(0xd8163841) ^ (z as u32).wrapping_mul(0xcb1ab31f) ^ seed.wrapping_mul(0x27d4eb2d);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1e995);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 65535.0
}

fn value_noise(p: V3, seed: u32) -> f32 {
    let (fx, fy, fz) = (p.x.floor(), p.y.floor(), p.z.floor());
    let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v, w) = (s(p.x - fx), s(p.y - fy), s(p.z - fz));
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c = |dx, dy, dz| hash3(ix + dx, iy + dy, iz + dz, seed);
    l(l(l(c(0, 0, 0), c(1, 0, 0), u), l(c(0, 1, 0), c(1, 1, 0), u), v), l(l(c(0, 0, 1), c(1, 0, 1), u), l(c(0, 1, 1), c(1, 1, 1), u), v), w)
}

/// Four-octave fractal noise, 0..1.
pub fn fbm(p: V3, seed: u32) -> f32 {
    let mut a = 0.5;
    let mut f = 1.0;
    let mut s = 0.0;
    for o in 0..4 {
        s += value_noise(p * f, seed + o) * a;
        f *= 2.03;
        a *= 0.5;
    }
    s / 0.9375
}

// ---------------------------------------------------------------- layers

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Blend {
    Normal,
    Multiply,
    Screen,
    Overlay,
    Add,
}
impl Blend {
    pub const ALL: [Blend; 5] = [Blend::Normal, Blend::Multiply, Blend::Screen, Blend::Overlay, Blend::Add];
}

/// Generated ("smart") masks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gen {
    None,
    Edges,
    Cavity,
    Occlusion,
    Top,
    Bottom,
    Noise,
}
impl Gen {
    pub const ALL: [Gen; 7] = [Gen::None, Gen::Edges, Gen::Cavity, Gen::Occlusion, Gen::Top, Gen::Bottom, Gen::Noise];
    pub fn label(self) -> &'static str {
        match self {
            Gen::None => "None",
            Gen::Edges => "Worn Edges",
            Gen::Cavity => "Cavities",
            Gen::Occlusion => "Occlusion (grime)",
            Gen::Top => "Top (dust)",
            Gen::Bottom => "Bottom (dirt)",
            Gen::Noise => "Noise",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mat {
    pub color: [f32; 3],
    pub rough: f32,
    pub metal: f32,
    /// 0.5 = flat.
    pub height: f32,
    pub color_var: f32,
    pub height_var: f32,
    pub scale: f32,
}
impl Default for Mat {
    fn default() -> Self {
        Mat { color: [0.7, 0.7, 0.7], rough: 0.5, metal: 0.0, height: 0.5, color_var: 0.0, height_var: 0.0, scale: 20.0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MaskGen {
    pub kind: Gen,
    pub level: f32,
    pub soft: f32,
    pub invert: bool,
    /// Break the mask up with noise (0 = off).
    pub breakup: f32,
    pub scale: f32,
}
impl Default for MaskGen {
    fn default() -> Self {
        MaskGen { kind: Gen::None, level: 0.5, soft: 0.15, invert: false, breakup: 0.0, scale: 12.0 }
    }
}

/// Per-texel paint: colour + alpha, and roughness / metal / height with their own alphas.
#[derive(Clone)]
pub struct Pixels {
    pub col: Vec<[u8; 4]>,
    pub mat: Vec<[u8; 4]>,
    pub mat_a: Vec<[u8; 4]>,
}

/// An RGBA8 image for image fill layers.
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[u8; 4]>,
    pub id: u64,
}
impl Img {
    pub fn decode(bytes: &[u8]) -> Option<Img> {
        let i = image::load_from_memory(bytes).ok()?.to_rgba8();
        let (w, h) = (i.width() as usize, i.height() as usize);
        let px: Vec<[u8; 4]> = i.pixels().map(|p| p.0).collect();
        let id = px.iter().step_by(97).fold(w as u64 * 31 + h as u64, |a, p| a.wrapping_mul(131).wrapping_add(u32::from_le_bytes(*p) as u64));
        Some(Img { w, h, px, id })
    }
    /// Wrapping lookup at (u, v), 0..1 per tile.
    fn at(&self, u: f32, v: f32) -> [f32; 3] {
        let x = ((u.rem_euclid(1.0)) * self.w as f32) as usize % self.w.max(1);
        let y = ((v.rem_euclid(1.0)) * self.h as f32) as usize % self.h.max(1);
        let p = self.px[y * self.w + x];
        [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]
    }
    /// Project from the three axes, blended by how much the surface faces each.
    fn triplanar(&self, p: V3, n: V3) -> [f32; 3] {
        let w = [n.x.abs().powi(4), n.y.abs().powi(4), n.z.abs().powi(4)];
        let s = (w[0] + w[1] + w[2]).max(1e-6);
        let (a, b, c) = (self.at(p.z, p.y), self.at(p.x, p.z), self.at(p.x, p.y));
        std::array::from_fn(|k| (a[k] * w[0] + b[k] * w[1] + c[k] * w[2]) / s)
    }
}

#[derive(Clone)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub blend: Blend,
    /// Channels this layer affects: colour, roughness, metal, height.
    pub chan: [bool; 4],
    /// Some = fill layer (one material everywhere), None = paint layer.
    pub fill: Option<Mat>,
    pub paint: Option<Pixels>,
    /// Painted mask, 255 = show. None = no painted mask.
    pub mask: Option<Vec<u8>>,
    pub gen: MaskGen,
    /// Fill layers: an image projected from three sides (triplanar), tinted by the fill colour.
    pub image: Option<std::sync::Arc<Img>>,
    cache: Option<(String, Vec<u8>, Vec<[u8; 4]>)>, // key, generated mask, fill rgb+height
}

impl Layer {
    pub fn paint(name: &str, n: usize) -> Layer {
        Layer {
            name: name.into(),
            visible: true,
            opacity: 1.0,
            blend: Blend::Normal,
            chan: [true; 4],
            fill: None,
            paint: Some(Pixels { col: vec![[0; 4]; n], mat: vec![[128, 0, 128, 0]; n], mat_a: vec![[0; 4]; n] }),
            mask: None,
            gen: MaskGen::default(),
            image: None,
            cache: None,
        }
    }
    pub fn fill(name: &str, m: Mat, gen: MaskGen) -> Layer {
        Layer { name: name.into(), visible: true, opacity: 1.0, blend: Blend::Normal, chan: [true; 4], fill: Some(m), paint: None, mask: None, gen, image: None, cache: None }
    }
    pub fn write(&self, w: &mut crate::project::W) {
        w.str(&self.name);
        w.u8(self.visible as u8);
        w.f32(self.opacity);
        w.u8(Blend::ALL.iter().position(|b| *b == self.blend).unwrap_or(0) as u8);
        self.chan.iter().for_each(|c| w.u8(*c as u8));
        match &self.fill {
            Some(m) => {
                w.u8(1);
                w.f32s(&[m.color[0], m.color[1], m.color[2], m.rough, m.metal, m.height, m.color_var, m.height_var, m.scale]);
            }
            None => w.u8(0),
        }
        match &self.paint {
            Some(p) => {
                w.u8(1);
                for v in [&p.col, &p.mat, &p.mat_a] {
                    w.bytes(&v.iter().flatten().copied().collect::<Vec<u8>>());
                }
            }
            None => w.u8(0),
        }
        match &self.mask {
            Some(m) => {
                w.u8(1);
                w.bytes(m);
            }
            None => w.u8(0),
        }
        let g = &self.gen;
        w.u8(Gen::ALL.iter().position(|k| *k == g.kind).unwrap_or(0) as u8);
        w.f32s(&[g.level, g.soft, g.breakup, g.scale]);
        w.u8(g.invert as u8);
        match &self.image {
            Some(i) => {
                w.u8(1);
                w.u32(i.w as u32);
                w.u32(i.h as u32);
                w.bytes(&i.px.iter().flatten().copied().collect::<Vec<u8>>());
            }
            None => w.u8(0),
        }
    }

    pub fn read(r: &mut crate::project::R) -> Result<Layer, String> {
        let name = r.str()?;
        let visible = r.u8()? != 0;
        let opacity = r.f32()?;
        let blend = Blend::ALL[(r.u8()? as usize).min(Blend::ALL.len() - 1)];
        let mut chan = [true; 4];
        for c in chan.iter_mut() {
            *c = r.u8()? != 0;
        }
        let fill = if r.u8()? == 1 {
            let v = r.f32s()?;
            if v.len() < 9 {
                return Err("Project file has a broken layer".into());
            }
            Some(Mat { color: [v[0], v[1], v[2]], rough: v[3], metal: v[4], height: v[5], color_var: v[6], height_var: v[7], scale: v[8] })
        } else {
            None
        };
        let quads = |b: Vec<u8>| b.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect::<Vec<_>>();
        let paint = if r.u8()? == 1 { Some(Pixels { col: quads(r.bytes()?), mat: quads(r.bytes()?), mat_a: quads(r.bytes()?) }) } else { None };
        let mask = if r.u8()? == 1 { Some(r.bytes()?) } else { None };
        let kind = Gen::ALL[(r.u8()? as usize).min(Gen::ALL.len() - 1)];
        let g = r.f32s()?;
        let invert = r.u8()? != 0;
        let gen = MaskGen { kind, level: g[0], soft: g[1], breakup: g[2], scale: g[3], invert };
        let image = if r.u8()? == 1 {
            let (w, h) = (r.u32()? as usize, r.u32()? as usize);
            let px: Vec<[u8; 4]> = r.bytes()?.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
            if px.len() != w * h {
                return Err("Project file has a broken image".into());
            }
            let id = (w * 7919 + h) as u64 ^ px.len() as u64;
            Some(std::sync::Arc::new(Img { w, h, px, id }))
        } else {
            None
        };
        Ok(Layer { name, visible, opacity, blend, chan, fill, paint, mask, gen, image, cache: None })
    }

    /// A paint layer holding an image (RGBA8, `size` x `size`): used to bring baked colour in
    /// as a hand-painted layer you can keep painting on.
    pub fn from_image(name: &str, px: &[[u8; 4]]) -> Layer {
        let mut l = Layer::paint(name, px.len());
        if let Some(p) = &mut l.paint {
            p.col = px.iter().map(|c| [c[0], c[1], c[2], 255]).collect();
        }
        l.chan = [true, false, false, false];
        l
    }

    /// Scale painted pixels and the painted mask to `size` x `size` (nearest texel).
    pub fn resample(&mut self, size: usize) {
        fn go<T: Copy>(v: &mut Vec<T>, size: usize) {
            let old = (v.len() as f32).sqrt() as usize;
            if old == size || old == 0 {
                return;
            }
            *v = (0..size * size).map(|i| v[((i / size) * old / size) * old + (i % size) * old / size]).collect();
        }
        if let Some(p) = &mut self.paint {
            go(&mut p.col, size);
            go(&mut p.mat, size);
            go(&mut p.mat_a, size);
        }
        if let Some(m) = &mut self.mask {
            go(m, size);
        }
        self.cache = None;
    }

    fn ensure_cache(&mut self, s: &Surface) {
        let key = format!("{:?}{:?}{}{:?}", self.fill, self.gen, s.key, self.image.as_ref().map(|i| i.id));
        if self.cache.as_ref().map_or(false, |c| c.0 == key) {
            return;
        }
        let n = s.size * s.size;
        let mut mask = Vec::new();
        if self.gen.kind != Gen::None {
            let g = &self.gen;
            mask = (0..n)
                .map(|i| {
                    let j = s.src[i];
                    if j == NONE {
                        return 0;
                    }
                    let j = j as usize;
                    let v = match g.kind {
                        Gen::Edges => (s.curv[j] - 0.5) * 2.0,
                        Gen::Cavity => (0.5 - s.curv[j]) * 2.0,
                        Gen::Occlusion => 1.0 - s.ao[j],
                        Gen::Top => s.nrm[j].y,
                        Gen::Bottom => -s.nrm[j].y,
                        Gen::Noise => fbm(s.pos[j] * g.scale, 7),
                        Gen::None => 1.0,
                    };
                    let mut v = v;
                    if g.breakup > 0.0 {
                        v += (fbm(s.pos[j] * g.scale, 3) - 0.5) * g.breakup * 2.0;
                    }
                    // `level` is coverage: higher shows the effect over more of the surface
                    let t = ((v - (1.0 - g.level)) / g.soft.max(0.01) + 0.5).clamp(0.0, 1.0);
                    let t = if g.invert { 1.0 - t } else { t };
                    (t * 255.0 + 0.5) as u8
                })
                .collect();
        }
        let mut fill = Vec::new();
        if let Some(m) = &self.fill {
            let to8 = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            fill = (0..n)
                .map(|i| {
                    let j = s.src[i];
                    if j == NONE {
                        return [0; 4];
                    }
                    let p = s.pos[j as usize] * m.scale;
                    let (cv, hv) = if m.color_var > 0.0 || m.height_var > 0.0 { (fbm(p, 11) - 0.5, fbm(p * 2.7, 23) - 0.5) } else { (0.0, 0.0) };
                    let k = 1.0 + cv * m.color_var * 2.0;
                    let base = match &self.image {
                        Some(img) => {
                            let t = img.triplanar(s.pos[j as usize] * (m.scale * 0.05), s.nrm[j as usize]);
                            [t[0] * m.color[0], t[1] * m.color[1], t[2] * m.color[2]]
                        }
                        None => m.color,
                    };
                    [to8(base[0] * k), to8(base[1] * k), to8(base[2] * k), to8(m.height + hv * m.height_var)]
                })
                .collect();
        }
        self.cache = Some((key, mask, fill));
    }
}

fn blend_c(mode: Blend, a: f32, b: f32) -> f32 {
    match mode {
        Blend::Normal => b,
        Blend::Multiply => a * b,
        Blend::Screen => 1.0 - (1.0 - a) * (1.0 - b),
        Blend::Overlay => if a < 0.5 { 2.0 * a * b } else { 1.0 - 2.0 * (1.0 - a) * (1.0 - b) },
        Blend::Add => (a + b).min(1.0),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PaintMode {
    Paint,
    Erase,
    Mask,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Brush {
    pub color: [f32; 3],
    pub rough: f32,
    pub metal: f32,
    pub height: f32,
    pub chan: [bool; 4],
    pub flow: f32,
    pub hardness: f32,
}
impl Default for Brush {
    fn default() -> Self {
        Brush { color: [0.8, 0.25, 0.15], rough: 0.45, metal: 0.0, height: 0.7, chan: [true, true, true, false], flow: 0.6, hardness: 0.5 }
    }
}

pub struct Painter {
    pub surf: Option<Surface>,
    pub layers: Vec<Layer>,
    pub active: usize,
    pub size: usize,
    pub bump: f32,
    height: Vec<f32>,
    scratch: Vec<(u32, f32)>,
}

impl Default for Painter {
    fn default() -> Self {
        Painter { surf: None, layers: Vec::new(), active: 0, size: 1024, bump: 4.0, height: Vec::new(), scratch: Vec::new() }
    }
}

pub fn base_layer() -> Layer {
    Layer::fill("Base", Mat { color: [0.62, 0.6, 0.58], rough: 0.55, ..Mat::default() }, MaskGen::default())
}

impl Painter {
    /// (Re)build the texel surface for `m`. Keeps the layers when the resolution is unchanged.
    pub fn rebuild(&mut self, m: &Mesh, baked: Option<&Baked>, tex: &mut TexBuf) -> bool {
        let Some(s) = Surface::build(m, self.size, baked) else {
            self.surf = None;
            return false;
        };
        let n = self.size * self.size;
        for l in self.layers.iter_mut() {
            l.resample(self.size);
        }
        if self.layers.is_empty() {
            self.layers.push(base_layer());
            self.active = 0;
        }
        self.active = self.active.min(self.layers.len() - 1);
        self.height = vec![0.5; n];
        self.surf = Some(s);
        if tex.size != self.size as u32 {
            tex.resize(self.size as u32);
        }
        self.composite_all(tex);
        true
    }

    pub fn composite_all(&mut self, tex: &mut TexBuf) {
        let s = self.size as u32;
        self.composite(tex, [0, 0, s, s]);
    }

    /// Recompute the output maps inside texel rectangle `r` (x0, y0, x1, y1).
    pub fn composite(&mut self, tex: &mut TexBuf, r: [u32; 4]) {
        let Some(s) = &self.surf else { return };
        if tex.size as usize != self.size {
            tex.resize(self.size as u32);
        }
        for l in self.layers.iter_mut() {
            l.ensure_cache(s);
        }
        let size = self.size;
        let to8 = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let (x0, y0, x1, y1) = (r[0] as usize, r[1] as usize, (r[2] as usize).min(size), (r[3] as usize).min(size));
        for y in y0..y1 {
            for x in x0..x1 {
                let i = y * size + x;
                let j = s.src[i];
                if j == NONE {
                    continue;
                }
                let j = j as usize;
                let (mut c, mut rough, mut metal, mut h) = ([0.5f32; 3], 0.5f32, 0.0f32, 0.5f32);
                for l in &self.layers {
                    if !l.visible || l.opacity <= 0.0 {
                        continue;
                    }
                    let cache = l.cache.as_ref().unwrap();
                    let mut k = l.opacity;
                    if !cache.1.is_empty() {
                        k *= cache.1[i] as f32 / 255.0;
                    }
                    if let Some(mask) = &l.mask {
                        k *= mask[j] as f32 / 255.0;
                    }
                    if k <= 0.0 {
                        continue;
                    }
                    let (lc, ca, lr, ra, lm, ma, lh, ha) = match (&l.fill, &l.paint) {
                        (Some(m), _) => {
                            let f = cache.2[i];
                            ([f[0] as f32 / 255.0, f[1] as f32 / 255.0, f[2] as f32 / 255.0], 1.0, m.rough, 1.0, m.metal, 1.0, f[3] as f32 / 255.0, 1.0)
                        }
                        (None, Some(p)) => {
                            let (pc, pm, pa) = (p.col[j], p.mat[j], p.mat_a[j]);
                            let f = |b: u8| b as f32 / 255.0;
                            ([f(pc[0]), f(pc[1]), f(pc[2])], f(pc[3]), f(pm[0]), f(pa[0]), f(pm[1]), f(pa[1]), f(pm[2]), f(pa[2]))
                        }
                        _ => continue,
                    };
                    if l.chan[0] && ca > 0.0 {
                        let a = ca * k;
                        for q in 0..3 {
                            c[q] += (blend_c(l.blend, c[q], lc[q]) - c[q]) * a;
                        }
                    }
                    if l.chan[1] {
                        rough += (lr - rough) * ra * k;
                    }
                    if l.chan[2] {
                        metal += (lm - metal) * ma * k;
                    }
                    if l.chan[3] {
                        h = if l.blend == Blend::Add { h + (lh - 0.5) * ha * k } else { h + (lh - h) * ha * k };
                    }
                }
                let o = i * 4;
                tex.col[o..o + 4].copy_from_slice(&[to8(c[0]), to8(c[1]), to8(c[2]), 255]);
                tex.orm[o..o + 4].copy_from_slice(&[to8(s.ao[j]), to8(rough), to8(metal), 255]);
                self.height[i] = h;
            }
        }
        // normals from height (one texel wider so neighbours of the edit see the change)
        let (nx0, ny0, nx1, ny1) = (x0.saturating_sub(1), y0.saturating_sub(1), (x1 + 1).min(size), (y1 + 1).min(size));
        let hgt = |x: usize, y: usize| self.height[y.min(size - 1) * size + x.min(size - 1)];
        for y in ny0..ny1 {
            for x in nx0..nx1 {
                let i = y * size + x;
                if s.src[i] == NONE {
                    continue;
                }
                let du = (hgt(x + 1, y) - hgt(x.saturating_sub(1), y)) * self.bump;
                let dv = (hgt(x, y.saturating_sub(1)) - hgt(x, y + 1)) * self.bump; // texture y runs down = -v
                let mut n = v3(-du, -dv, 1.0).norm();
                if let Some(b) = &s.base_nrm {
                    let p = b[s.src[i] as usize];
                    let bn = v3(p[0] as f32 / 127.5 - 1.0, p[1] as f32 / 127.5 - 1.0, p[2] as f32 / 127.5 - 1.0);
                    n = v3(n.x + bn.x, n.y + bn.y, n.z * bn.z.max(0.05)).norm(); // whiteout blend
                }
                tex.nrm[i * 4..i * 4 + 4].copy_from_slice(&[to8(n.x * 0.5 + 0.5), to8(n.y * 0.5 + 0.5), to8(n.z * 0.5 + 0.5), 255]);
            }
        }
        tex.mark([nx0 as u32, ny0 as u32, nx1 as u32, ny1 as u32]);
    }

    /// One brush dab at `c` (radius `r`, world units). Returns false if nothing was painted.
    pub fn dab(&mut self, tex: &mut TexBuf, c: V3, r: f32, to_eye: V3, b: &Brush, mode: PaintMode, invert: bool) -> bool {
        let Some(s) = &self.surf else { return false };
        let mut near = std::mem::take(&mut self.scratch);
        s.texels_near(c, r, to_eye, &mut near);
        let size = self.size;
        let Some(layer) = self.layers.get_mut(self.active) else { return false };
        if near.is_empty() {
            self.scratch = near;
            return false;
        }
        let hard = b.hardness.clamp(0.0, 0.98);
        let weight = |d: f32| if d <= hard { 1.0 } else { falloff((d - hard) / (1.0 - hard)) };
        let to8 = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let mix8 = |a: u8, b: f32, t: f32| to8(a as f32 / 255.0 + (b - a as f32 / 255.0) * t);
        let (mut bx0, mut by0, mut bx1, mut by1) = (usize::MAX, usize::MAX, 0, 0);
        let n = size * size;
        for &(i, d) in &near {
            let w = weight(d) * b.flow;
            let i = i as usize;
            match mode {
                PaintMode::Mask => {
                    let m = layer.mask.get_or_insert_with(|| vec![255; n]);
                    m[i] = mix8(m[i], if invert { 1.0 } else { 0.0 }, w);
                }
                PaintMode::Paint | PaintMode::Erase => {
                    let Some(p) = layer.paint.as_mut() else { continue };
                    if mode == PaintMode::Erase || invert {
                        p.col[i][3] = mix8(p.col[i][3], 0.0, w);
                        for k in 0..3 {
                            p.mat_a[i][k] = mix8(p.mat_a[i][k], 0.0, w);
                        }
                    } else {
                        if b.chan[0] {
                            let pc = &mut p.col[i];
                            for k in 0..3 {
                                pc[k] = mix8(pc[k], b.color[k], if pc[3] == 0 { 1.0 } else { w });
                            }
                            pc[3] = mix8(pc[3], 1.0, w);
                        }
                        for (k, (on, v)) in [(b.chan[1], b.rough), (b.chan[2], b.metal), (b.chan[3], b.height)].into_iter().enumerate() {
                            if on {
                                let a = p.mat_a[i][k];
                                p.mat[i][k] = mix8(p.mat[i][k], v, if a == 0 { 1.0 } else { w });
                                p.mat_a[i][k] = mix8(a, 1.0, w);
                            }
                        }
                    }
                }
            }
            let (x, y) = (i % size, i / size);
            bx0 = bx0.min(x);
            by0 = by0.min(y);
            bx1 = bx1.max(x + 1);
            by1 = by1.max(y + 1);
        }
        self.scratch = near;
        let p = PAD + 1;
        let r = [bx0.saturating_sub(p) as u32, by0.saturating_sub(p) as u32, (bx1 + p).min(size) as u32, (by1 + p).min(size) as u32];
        self.composite(tex, r);
        true
    }

    /// Composited base colour nearest to `c` (eyedropper).
    pub fn pick(&self, tex: &TexBuf, c: V3) -> Option<[f32; 3]> {
        let s = self.surf.as_ref()?;
        let mut near = Vec::new();
        s.texels_near(c, s.cell * 0.75, V3::default(), &mut near);
        let (i, _) = near.into_iter().min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())?;
        let o = i as usize * 4;
        Some([tex.col[o] as f32 / 255.0, tex.col[o + 1] as f32 / 255.0, tex.col[o + 2] as f32 / 255.0])
    }

    /// The maps to export: (file suffix, RGBA8 pixels).
    pub fn export_maps(&self, tex: &TexBuf) -> Vec<(&'static str, Vec<[u8; 4]>)> {
        let px = |v: &[u8], f: &dyn Fn(&[u8]) -> [u8; 4]| v.chunks(4).map(f).collect::<Vec<_>>();
        vec![
            ("basecolor", px(&tex.col, &|p| [p[0], p[1], p[2], 255])),
            ("roughness", px(&tex.orm, &|p| [p[1], p[1], p[1], 255])),
            ("metallic", px(&tex.orm, &|p| [p[2], p[2], p[2], 255])),
            ("ao", px(&tex.orm, &|p| [p[0], p[0], p[0], 255])),
            ("orm", px(&tex.orm, &|p| [p[0], p[1], p[2], 255])),
            ("normal", px(&tex.nrm, &|p| [p[0], p[1], p[2], 255])),
            ("height", self.height.iter().map(|h| { let v = (h.clamp(0.0, 1.0) * 255.0) as u8; [v, v, v, 255] }).collect()),
        ]
    }
}

// ---------------------------------------------------------------- smart materials

pub struct Smart {
    pub name: &'static str,
    pub layers: fn() -> Vec<Layer>,
}

fn mg(kind: Gen, level: f32, soft: f32, invert: bool, breakup: f32) -> MaskGen {
    MaskGen { kind, level, soft, invert, breakup, scale: 10.0 }
}
fn mat(c: [f32; 3], rough: f32, metal: f32) -> Mat {
    Mat { color: c, rough, metal, ..Mat::default() }
}

pub const SMART: &[Smart] = &[
    Smart { name: "Painted Steel (worn edges)", layers: || vec![
        Layer::fill("Steel", Mat { color_var: 0.08, ..mat([0.56, 0.57, 0.58], 0.32, 1.0) }, MaskGen::default()),
        Layer::fill("Paint", Mat { height: 0.55, ..mat([0.62, 0.1, 0.07], 0.45, 0.0) }, mg(Gen::Edges, 0.62, 0.12, true, 0.5)),
    ] },
    Smart { name: "Rusty Iron", layers: || vec![
        Layer::fill("Iron", Mat { color_var: 0.15, scale: 30.0, ..mat([0.36, 0.35, 0.34], 0.5, 1.0) }, MaskGen::default()),
        Layer::fill("Rust", Mat { color_var: 0.35, height: 0.56, height_var: 0.35, scale: 45.0, ..mat([0.42, 0.18, 0.07], 0.92, 0.0) }, mg(Gen::Occlusion, 0.55, 0.3, false, 0.7)),
    ] },
    Smart { name: "Gold", layers: || vec![Layer::fill("Gold", Mat { color_var: 0.05, ..mat([1.0, 0.76, 0.33], 0.22, 1.0) }, MaskGen::default())] },
    Smart { name: "Copper with Patina", layers: || vec![
        Layer::fill("Copper", mat([0.95, 0.62, 0.5], 0.3, 1.0), MaskGen::default()),
        Layer::fill("Patina", Mat { color_var: 0.25, height: 0.54, height_var: 0.2, scale: 35.0, ..mat([0.3, 0.62, 0.52], 0.85, 0.0) }, mg(Gen::Cavity, 0.55, 0.25, false, 0.5)),
    ] },
    Smart { name: "Glossy Plastic", layers: || vec![Layer::fill("Plastic", mat([0.75, 0.16, 0.12], 0.22, 0.0), MaskGen::default())] },
    Smart { name: "Rubber", layers: || vec![Layer::fill("Rubber", Mat { height_var: 0.05, scale: 120.0, ..mat([0.07, 0.07, 0.075], 0.85, 0.0) }, MaskGen::default())] },
    Smart { name: "Leather", layers: || vec![
        Layer::fill("Leather", Mat { color_var: 0.18, height_var: 0.45, scale: 70.0, ..mat([0.36, 0.19, 0.1], 0.62, 0.0) }, MaskGen::default()),
        Layer::fill("Dark creases", mat([0.12, 0.06, 0.03], 0.7, 0.0), mg(Gen::Cavity, 0.55, 0.2, false, 0.3)),
    ] },
    Smart { name: "Concrete", layers: || vec![Layer::fill("Concrete", Mat { color_var: 0.3, height_var: 0.3, scale: 28.0, ..mat([0.56, 0.55, 0.53], 0.92, 0.0) }, MaskGen::default())] },
    Smart { name: "Dust (top)", layers: || vec![Layer::fill("Dust", Mat { color_var: 0.1, scale: 40.0, ..mat([0.74, 0.7, 0.63], 0.95, 0.0) }, mg(Gen::Top, 0.65, 0.25, false, 0.6))] },
    Smart { name: "Grime (occlusion)", layers: || vec![Layer::fill("Grime", mat([0.13, 0.1, 0.07], 0.9, 0.0), mg(Gen::Occlusion, 0.6, 0.3, false, 0.4))] },
    Smart { name: "Bone / Ivory", layers: || vec![
        Layer::fill("Bone", Mat { color_var: 0.12, height_var: 0.08, scale: 30.0, ..mat([0.86, 0.8, 0.66], 0.55, 0.0) }, MaskGen::default()),
        Layer::fill("Stain", mat([0.45, 0.36, 0.22], 0.7, 0.0), mg(Gen::Cavity, 0.6, 0.25, false, 0.4)),
    ] },
    Smart { name: "Stone", layers: || vec![
        Layer::fill("Stone", Mat { color_var: 0.4, height_var: 0.45, scale: 18.0, ..mat([0.48, 0.47, 0.44], 0.88, 0.0) }, MaskGen::default()),
        Layer::fill("Moss", Mat { color_var: 0.3, scale: 25.0, ..mat([0.24, 0.36, 0.14], 0.95, 0.0) }, mg(Gen::Top, 0.5, 0.3, false, 0.8)),
    ] },
    Smart { name: "Fabric", layers: || vec![Layer::fill("Fabric", Mat { color_var: 0.1, height_var: 0.15, scale: 160.0, ..mat([0.25, 0.32, 0.55], 0.9, 0.0) }, MaskGen::default())] },
    Smart { name: "Car Paint", layers: || vec![
        Layer::fill("Paint", Mat { color_var: 0.03, ..mat([0.55, 0.04, 0.06], 0.18, 0.4) }, MaskGen::default()),
        Layer::fill("Chips", mat([0.6, 0.6, 0.62], 0.35, 1.0), mg(Gen::Edges, 0.7, 0.08, false, 0.7)),
    ] },
    Smart { name: "Skin", layers: || vec![
        Layer::fill("Skin", Mat { color_var: 0.15, height_var: 0.06, scale: 90.0, ..mat([0.86, 0.6, 0.5], 0.5, 0.0) }, MaskGen::default()),
        Layer::fill("Flush", mat([0.8, 0.35, 0.35], 0.5, 0.0), mg(Gen::Cavity, 0.55, 0.3, false, 0.5)),
    ] },
    Smart { name: "Edge Highlights", layers: || vec![Layer::fill("Edge wear", mat([0.85, 0.83, 0.8], 0.35, 0.0), mg(Gen::Edges, 0.65, 0.12, false, 0.5))] },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn unwrapped_sphere() -> Mesh {
        let mut m = quad_sphere(4);
        crate::uvbake::auto_seams(&mut m, 50.0);
        crate::uvbake::unwrap(&mut m, 60.0, 0.02, true);
        m
    }

    #[test]
    fn painting_changes_the_colour_map_and_erase_restores_it() {
        let m = unwrapped_sphere();
        let mut tex = TexBuf::default();
        let mut p = Painter { size: 128, ..Painter::default() };
        assert!(p.rebuild(&m, None, &mut tex));
        p.layers.push(Layer::paint("Paint", 128 * 128));
        p.active = 1;
        let top = v3(0.0, 1.0, 0.0);
        let before = tex.col.clone();
        let b = Brush { color: [1.0, 0.0, 0.0], flow: 1.0, hardness: 0.9, ..Brush::default() };
        assert!(p.dab(&mut tex, top, 0.3, top, &b, PaintMode::Paint, false));
        let changed = tex.col.chunks(4).zip(before.chunks(4)).filter(|(a, b)| a != b).count();
        assert!(changed > 20, "only {changed} texels changed");
        assert!(tex.col.chunks(4).any(|c| c[0] > 240 && c[1] < 20));
        p.dab(&mut tex, top, 0.3, top, &b, PaintMode::Erase, false);
        assert!(!tex.col.chunks(4).any(|c| c[0] > 240 && c[1] < 20), "erase removes the red");
    }

    #[test]
    fn resampling_keeps_paint_in_place() {
        let mut l = Layer::paint("p", 4 * 4);
        l.paint.as_mut().unwrap().col[4 * 4 - 1] = [255, 0, 0, 255]; // bottom-right texel
        l.resample(8);
        let c = &l.paint.as_ref().unwrap().col;
        assert_eq!(c.len(), 64);
        assert_eq!(c[63], [255, 0, 0, 255]);
        assert_eq!(c[0], [0, 0, 0, 0]);
    }

    #[test]
    fn smart_masks_and_materials_composite() {
        let m = unwrapped_sphere();
        let mut tex = TexBuf::default();
        let mut p = Painter { size: 64, ..Painter::default() };
        p.rebuild(&m, None, &mut tex);
        for s in SMART {
            p.layers = (s.layers)();
            p.composite_all(&mut tex);
        }
        p.layers = vec![Layer::fill("Gold", mat([1.0, 0.76, 0.33], 0.22, 1.0), MaskGen::default())];
        p.composite_all(&mut tex);
        let painted = tex.orm.chunks(4).filter(|o| o[2] > 250).count();
        assert!(painted > 64 * 64 / 4, "metal everywhere the mesh covers");
        assert!(fbm(v3(0.3, 0.2, 0.1), 1) >= 0.0 && fbm(v3(3.3, 2.2, 1.1), 1) <= 1.0);
    }
}
