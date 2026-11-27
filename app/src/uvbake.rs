//! Unwrap (seams + planar charts), island packing, UV relax, and baking maps from the target.
use crate::geom::*;
use std::collections::{HashMap, HashSet};

/// Auto seams: mark edges whose two faces bend more than `angle_deg`.
pub fn auto_seams(m: &mut Mesh, angle_deg: f32) -> usize {
    let mut edge_faces: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (fi, f) in m.faces.iter().enumerate() {
        for k in 0..f.len() {
            edge_faces.entry(edge_key(f[k], f[(k + 1) % f.len()])).or_default().push(fi);
        }
    }
    let cos_lim = angle_deg.to_radians().cos();
    let mut n = 0;
    for (e, fs) in edge_faces {
        if fs.len() == 2 && m.face_normal(fs[0]).dot(m.face_normal(fs[1])) < cos_lim && m.seams.insert(e) {
            n += 1;
        }
    }
    n
}

/// Grow charts from every unassigned face across non-seam edges, while faces stay within the
/// cone `cos_lim` of the chart's average normal (pass -2 for no limit).
fn grow(m: &Mesh, ef: &HashMap<(u32, u32), Vec<usize>>, normals: &[V3], cos_lim: f32, chart: &mut [usize], charts: &mut Vec<Vec<usize>>) {
    for seed in 0..m.faces.len() {
        if chart[seed] != usize::MAX {
            continue;
        }
        let id = charts.len();
        chart[seed] = id;
        let mut list = vec![seed];
        let mut sum = normals[seed];
        let mut stack = vec![seed];
        while let Some(fi) = stack.pop() {
            let f = &m.faces[fi];
            for k in 0..f.len() {
                let e = edge_key(f[k], f[(k + 1) % f.len()]);
                if m.seams.contains(&e) {
                    continue;
                }
                for &g in &ef[&e] {
                    if chart[g] == usize::MAX && normals[g].dot(sum.norm()) >= cos_lim {
                        chart[g] = id;
                        sum += normals[g];
                        list.push(g);
                        stack.push(g);
                    }
                }
            }
        }
        charts.push(list);
    }
}

/// Boundary loops of a face set, as vertex rings that follow the faces' winding.
fn boundary_loops(m: &Mesh, faces: &[usize]) -> Vec<Vec<u32>> {
    let mut directed = HashSet::new();
    for &f in faces {
        let face = &m.faces[f];
        for k in 0..face.len() {
            directed.insert((face[k], face[(k + 1) % face.len()]));
        }
    }
    let mut next: HashMap<u32, u32> = HashMap::new();
    for &(a, b) in &directed {
        if !directed.contains(&(b, a)) {
            next.insert(a, b);
        }
    }
    let mut seen = HashSet::new();
    let mut starts: Vec<u32> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut loops = Vec::new();
    for s in starts {
        if seen.contains(&s) {
            continue;
        }
        let mut lp = vec![s];
        seen.insert(s);
        let mut cur = s;
        while let Some(&n) = next.get(&cur) {
            if n == s || !seen.insert(n) {
                break;
            }
            lp.push(n);
            cur = n;
        }
        if lp.len() >= 3 {
            loops.push(lp);
        }
    }
    loops
}

/// Flatten a disk-like face set (Tutte embedding): its longest border goes round a circle by
/// arc length, every inner point sits at the average of its neighbours. Fold-free for a
/// single-border island; scaled to the island's 3D area. None when the set has no border.
fn flatten_disk(m: &Mesh, faces: &[usize]) -> Option<HashMap<u32, [f32; 2]>> {
    let loops = boundary_loops(m, faces);
    let len = |lp: &Vec<u32>| (0..lp.len()).map(|k| (m.pos[lp[k] as usize] - m.pos[lp[(k + 1) % lp.len()] as usize]).len()).sum::<f32>();
    let border = loops.iter().max_by(|a, b| len(a).partial_cmp(&len(b)).unwrap())?;
    let total = len(border).max(1e-9);
    let mut uv: HashMap<u32, [f32; 2]> = HashMap::new();
    let mut acc = 0.0;
    for k in 0..border.len() {
        let a = std::f32::consts::TAU * acc / total;
        uv.insert(border[k], [a.cos(), a.sin()]);
        acc += (m.pos[border[k] as usize] - m.pos[border[(k + 1) % border.len()] as usize]).len();
    }
    let mut nb: HashMap<u32, HashSet<u32>> = HashMap::new();
    for &f in faces {
        let face = &m.faces[f];
        for k in 0..face.len() {
            let (a, b) = (face[k], face[(k + 1) % face.len()]);
            nb.entry(a).or_default().insert(b);
            nb.entry(b).or_default().insert(a);
        }
    }
    let fixed: HashSet<u32> = border.iter().copied().collect();
    let mut inner: Vec<u32> = nb.keys().copied().filter(|v| !fixed.contains(v)).collect();
    inner.sort_unstable();
    for &v in &inner {
        uv.insert(v, [0.0, 0.0]);
    }
    for _ in 0..4000 {
        let mut moved = 0.0f32;
        for &v in &inner {
            let n = &nb[&v];
            let mut s = [0.0f32; 2];
            for j in n {
                let q = uv[j];
                s[0] += q[0];
                s[1] += q[1];
            }
            let q = [s[0] / n.len() as f32, s[1] / n.len() as f32];
            let old = uv[&v];
            moved = moved.max((q[0] - old[0]).abs() + (q[1] - old[1]).abs());
            uv.insert(v, q);
        }
        if moved < 1e-6 {
            break;
        }
    }
    // the circle border distorts big islands: let the border go free and relax towards each
    // triangle's true shape
    let safe = uv.clone();
    arap(m, faces, &mut uv, 80);
    if folded(m, faces, &uv) > 0 {
        uv = safe; // relaxation folded part of the island over: keep the fold-free layout
    }
    // keep the faces' winding counter-clockwise in UV, and match the 3D area
    let (mut a2, mut a3) = (0.0f32, 0.0f32);
    for &f in faces {
        let face = &m.faces[f];
        for k in 1..face.len() - 1 {
            let (p, q, r) = (uv[&face[0]], uv[&face[k]], uv[&face[k + 1]]);
            a2 += 0.5 * ((q[0] - p[0]) * (r[1] - p[1]) - (r[0] - p[0]) * (q[1] - p[1]));
            let (x, y, z) = (m.pos[face[0] as usize], m.pos[face[k] as usize], m.pos[face[k + 1] as usize]);
            a3 += 0.5 * (y - x).cross(z - x).len();
        }
    }
    let s = (a3 / a2.abs().max(1e-12)).sqrt();
    let flip = if a2 < 0.0 { -1.0 } else { 1.0 };
    for q in uv.values_mut() {
        *q = [q[0] * s * flip, q[1] * s];
    }
    Some(uv)
}

/// How many triangles face the other way from the island's overall winding.
fn folded(m: &Mesh, faces: &[usize], uv: &HashMap<u32, [f32; 2]>) -> usize {
    let mut areas = Vec::new();
    for &f in faces {
        let face = &m.faces[f];
        for k in 1..face.len() - 1 {
            let (p, q, r) = (uv[&face[0]], uv[&face[k]], uv[&face[k + 1]]);
            areas.push((q[0] - p[0]) * (r[1] - p[1]) - (r[0] - p[0]) * (q[1] - p[1]));
        }
    }
    let pos = areas.iter().filter(|a| **a > 0.0).count();
    pos.min(areas.len() - pos)
}

/// As-rigid-as-possible flattening (local/global, Jacobi): every triangle is rotated to best
/// fit its current UV shape, then every point moves to where its triangles want it. The border
/// is free, so islands open up naturally instead of being forced into a circle.
fn arap(m: &Mesh, faces: &[usize], uv: &mut HashMap<u32, [f32; 2]>, iters: usize) {
    // triangles with their rest shape flattened in 2D
    let mut tris: Vec<([u32; 3], [[f32; 2]; 3])> = Vec::new();
    for &f in faces {
        let face = &m.faces[f];
        for k in 1..face.len() - 1 {
            let t = [face[0], face[k], face[k + 1]];
            let (a, b, c) = (m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]);
            let ab = (b - a).len();
            if ab < 1e-12 {
                continue;
            }
            let ex = (b - a) * (1.0 / ab);
            let n = (b - a).cross(c - a);
            if n.len() < 1e-14 {
                continue;
            }
            let ey = n.norm().cross(ex);
            tris.push((t, [[0.0, 0.0], [ab, 0.0], [(c - a).dot(ex), (c - a).dot(ey)]]));
        }
    }
    if tris.is_empty() {
        return;
    }
    // the Tutte layout is far too small or large; start at the right scale
    let (mut a2, mut a3) = (0.0f32, 0.0f32);
    for (t, x) in &tris {
        let (p, q, r) = (uv[&t[0]], uv[&t[1]], uv[&t[2]]);
        a2 += 0.5 * ((q[0] - p[0]) * (r[1] - p[1]) - (r[0] - p[0]) * (q[1] - p[1]));
        a3 += 0.5 * (x[1][0] * x[2][1] - x[2][0] * x[1][1]);
    }
    let s = (a3 / a2.abs().max(1e-12)).sqrt();
    let flip = if a2 < 0.0 { -1.0 } else { 1.0 };
    for q in uv.values_mut() {
        *q = [q[0] * s * flip, q[1] * s];
    }
    let mut acc: HashMap<u32, ([f32; 2], f32)> = HashMap::new();
    let mut rot = vec![(1.0f32, 0.0f32); tris.len()];
    for _ in 0..iters {
        // local step: best rotation per triangle (2D polar decomposition)
        for (i, (t, x)) in tris.iter().enumerate() {
            let (mut s00, mut s01, mut s10, mut s11) = (0.0, 0.0, 0.0, 0.0);
            for k in 0..3 {
                let (a, b) = (k, (k + 1) % 3);
                let du = [uv[&t[a]][0] - uv[&t[b]][0], uv[&t[a]][1] - uv[&t[b]][1]];
                let dx = [x[a][0] - x[b][0], x[a][1] - x[b][1]];
                s00 += du[0] * dx[0];
                s01 += du[0] * dx[1];
                s10 += du[1] * dx[0];
                s11 += du[1] * dx[1];
            }
            let ang = (s10 - s01).atan2(s00 + s11);
            rot[i] = (ang.cos(), ang.sin());
        }
        // global step: each point goes where its rotated triangles put it
        acc.clear();
        for (i, (t, x)) in tris.iter().enumerate() {
            let (c, s) = rot[i];
            for k in 0..3 {
                for j in [(k + 1) % 3, (k + 2) % 3] {
                    let dx = [x[k][0] - x[j][0], x[k][1] - x[j][1]];
                    let want = [uv[&t[j]][0] + c * dx[0] - s * dx[1], uv[&t[j]][1] + s * dx[0] + c * dx[1]];
                    let e = acc.entry(t[k]).or_insert(([0.0; 2], 0.0));
                    e.0[0] += want[0];
                    e.0[1] += want[1];
                    e.1 += 1.0;
                }
            }
        }
        for (v, (sum, n)) in &acc {
            let q = uv.get_mut(v).unwrap();
            let target = [sum[0] / n, sum[1] / n];
            q[0] += (target[0] - q[0]) * 0.8;
            q[1] += (target[1] - q[1]) * 0.8;
        }
    }
}

/// Unwrap and pack. `from_seams`: islands are cut only by your seams and flattened whole
/// (islands with no border fall back to angle charts); otherwise charts are grown automatically
/// while faces stay within `cone_deg`, and projected flat. Returns the island count.
pub fn unwrap(m: &mut Mesh, cone_deg: f32, margin: f32, from_seams: bool) -> usize {
    let nf = m.faces.len();
    if nf == 0 {
        return 0;
    }
    let mut ef: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (fi, f) in m.faces.iter().enumerate() {
        for k in 0..f.len() {
            ef.entry(edge_key(f[k], f[(k + 1) % f.len()])).or_default().push(fi);
        }
    }
    let normals: Vec<V3> = (0..nf).map(|f| m.face_normal(f)).collect();
    let cos_lim = cone_deg.to_radians().cos();
    let mut chart = vec![usize::MAX; nf];
    let mut charts: Vec<Vec<usize>> = Vec::new();
    let mut flat: Vec<Option<HashMap<u32, [f32; 2]>>> = Vec::new();
    if from_seams {
        grow(m, &ef, &normals, -2.0, &mut chart, &mut charts);
        let mut kept = Vec::new();
        for list in charts.drain(..) {
            match flatten_disk(m, &list) {
                Some(uv) => {
                    for &f in &list {
                        chart[f] = kept.len();
                    }
                    kept.push(list);
                    flat.push(Some(uv));
                }
                None => list.iter().for_each(|&f| chart[f] = usize::MAX),
            }
        }
        charts = kept;
    }
    grow(m, &ef, &normals, cos_lim, &mut chart, &mut charts);
    flat.resize_with(charts.len(), || None);
    m.uv.clear();
    m.fuv = vec![Vec::new(); nf];
    for (ci, list) in charts.iter().enumerate() {
        let mut n = V3::default();
        for &f in list {
            n += normals[f];
        }
        let n = n.norm();
        let helper = if n.y.abs() < 0.9 { v3(0.0, 1.0, 0.0) } else { v3(1.0, 0.0, 0.0) };
        let tu = helper.cross(n).norm();
        let tv = n.cross(tu);
        let mut local: HashMap<u32, u32> = HashMap::new();
        for &f in list {
            let corners: Vec<u32> = m.faces[f]
                .iter()
                .map(|&vi| {
                    *local.entry(vi).or_insert_with(|| {
                        let p = m.pos[vi as usize];
                        m.uv.push(match &flat[ci] {
                            Some(uv) => uv[&vi],
                            None => [p.dot(tu), p.dot(tv)],
                        });
                        (m.uv.len() - 1) as u32
                    })
                })
                .collect();
            m.fuv[f] = corners;
        }
    }
    pack(m, margin);
    charts.len()
}

/// Faces grouped by connected UV points.
pub fn islands(m: &Mesh) -> Vec<Vec<usize>> {
    if !m.has_uv() {
        return Vec::new();
    }
    let mut parent: Vec<usize> = (0..m.uv.len()).collect();
    fn find(p: &mut Vec<usize>, mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    for f in &m.fuv {
        for k in 1..f.len() {
            let (a, b) = (find(&mut parent, f[0] as usize), find(&mut parent, f[k] as usize));
            parent[a] = b;
        }
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for (fi, f) in m.fuv.iter().enumerate() {
        if let Some(&c) = f.first() {
            let r = find(&mut parent, c as usize);
            groups.entry(r).or_default().push(fi);
        }
    }
    let mut out: Vec<Vec<usize>> = groups.into_values().collect();
    out.sort_by_key(|g| g[0]);
    out
}

/// Shelf-pack islands into the 0..1 square with `margin` gaps, keeping relative scale.
/// Islands taller than wide are turned 90 degrees first.
pub fn pack(m: &mut Mesh, margin: f32) {
    let isl = islands(m);
    struct Box2 { pts: Vec<u32>, lo: [f32; 2], w: f32, h: f32 }
    let mut boxes = Vec::new();
    for faces in &isl {
        let pts: Vec<u32> = faces.iter().flat_map(|&f| m.fuv[f].iter().copied()).collect::<HashSet<_>>().into_iter().collect();
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for &p in &pts {
            let q = m.uv[p as usize];
            lo = [lo[0].min(q[0]), lo[1].min(q[1])];
            hi = [hi[0].max(q[0]), hi[1].max(q[1])];
        }
        let (mut w, mut h) = (hi[0] - lo[0], hi[1] - lo[1]);
        if h > w {
            for &p in &pts {
                let q = m.uv[p as usize];
                m.uv[p as usize] = [q[1], -q[0]];
            }
            lo = [lo[1], -hi[0]];
            std::mem::swap(&mut w, &mut h);
        }
        boxes.push(Box2 { pts, lo, w, h });
    }
    if boxes.is_empty() {
        return;
    }
    boxes.sort_by(|a, b| b.h.partial_cmp(&a.h).unwrap_or(std::cmp::Ordering::Equal));
    let area: f32 = boxes.iter().map(|b| b.w * b.h).sum();
    let maxw = boxes.iter().map(|b| b.w).fold(0.0, f32::max);
    let gap = margin * area.sqrt();
    // try a few shelf widths and keep the squarest result
    let mut best: Option<(f32, Vec<[f32; 2]>)> = None;
    for k in 0..12 {
        let width = (area.sqrt() * (0.9 + 0.1 * k as f32)).max(maxw + gap);
        let (mut x, mut y, mut row_h) = (gap, gap, 0.0f32);
        let mut places = Vec::new();
        let mut used_w = 0.0f32;
        for b in &boxes {
            if x + b.w + gap > width + gap && x > gap {
                x = gap;
                y += row_h + gap;
                row_h = 0.0;
            }
            places.push([x, y]);
            x += b.w + gap;
            used_w = used_w.max(x);
            row_h = row_h.max(b.h);
        }
        let side = used_w.max(y + row_h + gap);
        if best.as_ref().map_or(true, |b| side < b.0) {
            best = Some((side, places));
        }
    }
    let (side, places) = best.unwrap();
    let s = 1.0 / side.max(1e-9);
    for (b, at) in boxes.iter().zip(places) {
        for &p in &b.pts {
            let q = m.uv[p as usize];
            m.uv[p as usize] = [(q[0] - b.lo[0] + at[0]) * s, (q[1] - b.lo[1] + at[1]) * s];
        }
    }
}

/// "Relax UV Vertices": inner UV points move half way to their UV neighbours' average;
/// island borders stay put.
pub fn relax_uv(m: &mut Mesh, passes: usize) {
    if !m.has_uv() {
        return;
    }
    let mut nb: Vec<HashSet<u32>> = vec![HashSet::new(); m.uv.len()];
    let mut ecount: HashMap<(u32, u32), u32> = HashMap::new();
    for f in &m.fuv {
        for k in 0..f.len() {
            let (a, b) = (f[k], f[(k + 1) % f.len()]);
            nb[a as usize].insert(b);
            nb[b as usize].insert(a);
            *ecount.entry(edge_key(a, b)).or_insert(0) += 1;
        }
    }
    let mut border = vec![false; m.uv.len()];
    for ((a, b), c) in ecount {
        if c == 1 {
            border[a as usize] = true;
            border[b as usize] = true;
        }
    }
    for _ in 0..passes {
        let old = m.uv.clone();
        for i in 0..m.uv.len() {
            if border[i] || nb[i].is_empty() {
                continue;
            }
            let mut s = [0.0f32; 2];
            for &j in &nb[i] {
                s[0] += old[j as usize][0];
                s[1] += old[j as usize][1];
            }
            let n = nb[i].len() as f32;
            m.uv[i] = [old[i][0] * 0.5 + s[0] / n * 0.5, old[i][1] * 0.5 + s[1] / n * 0.5];
        }
    }
}

// ---------------------------------------------------------------- baking

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MapKind {
    TangentNormal,
    WorldNormal,
    Color,
    Occlusion,
    GeoNormal,
    Height,
    Position,
    Curvature,
}
impl MapKind {
    pub fn label(self) -> &'static str {
        match self {
            MapKind::TangentNormal => "Normal Map (Tangent)",
            MapKind::WorldNormal => "World Normal",
            MapKind::Color => "Diffuse (Color)",
            MapKind::Occlusion => "Occlusion",
            MapKind::GeoNormal => "Geo Normal",
            MapKind::Height => "Height",
            MapKind::Position => "Position",
            MapKind::Curvature => "Curvature",
        }
    }
    pub fn suffix(self) -> &'static str {
        match self {
            MapKind::TangentNormal => "normal",
            MapKind::WorldNormal => "worldnormal",
            MapKind::Color => "color",
            MapKind::Occlusion => "ao",
            MapKind::GeoNormal => "geonormal",
            MapKind::Height => "height",
            MapKind::Position => "position",
            MapKind::Curvature => "curvature",
        }
    }
}

pub struct BakeSettings {
    pub resolution: usize,
    pub normal: bool,
    pub color: bool,
    pub occlusion: bool,
    /// Cage distance as a share of the target's size.
    pub cage: f32,
    pub samples: usize,
    pub padding: usize,
    /// How far occlusion rays look, as a share of the target's size ("Occlusion Distance").
    pub ao_distance: f32,
    /// Smoothing passes over the occlusion result ("Denoise").
    pub denoise: usize,
    /// DirectX-style normal maps (green channel down).
    pub flip_green: bool,
    /// Samples per texel side: 1 = none, 2 = 4x anti-aliasing.
    pub supersample: usize,
    /// Also bake height, position and curvature.
    pub extra: bool,
}

impl Default for BakeSettings {
    fn default() -> Self {
        BakeSettings { resolution: 512, normal: true, color: true, occlusion: true, cage: 0.04, samples: 16, padding: 4, ao_distance: 0.35, denoise: 2, flip_green: false, supersample: 1, extra: true }
    }
}

pub struct Baked {
    pub size: usize,
    pub maps: Vec<(MapKind, Vec<[u8; 4]>)>,
}

/// Run `f(start, chunk)` over `out` split into chunks, on every core on desktop (one thread on
/// the web, which has no threads without special server headers).
pub fn par_fill<T: Send>(out: &mut [T], f: impl Fn(usize, &mut [T]) + Sync) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 32);
        let chunk = out.len().div_ceil(threads * 4).max(1);
        let f = &f;
        let jobs: std::sync::Mutex<Vec<(usize, &mut [T])>> = std::sync::Mutex::new(out.chunks_mut(chunk).enumerate().map(|(i, c)| (i * chunk, c)).collect());
        std::thread::scope(|sc| {
            for _ in 0..threads {
                sc.spawn(|| loop {
                    let job = jobs.lock().unwrap().pop();
                    match job {
                        Some((start, c)) => f(start, c),
                        None => break,
                    }
                });
            }
        });
    }
    #[cfg(target_arch = "wasm32")]
    f(0, out);
}

/// Ambient occlusion per target vertex: share of `samples` hemisphere rays that escape.
pub fn vertex_occlusion(t: &Mesh, g: &TriGrid, samples: usize, distance: f32) -> Vec<f32> {
    let (lo, hi) = t.bounds();
    let reach = (hi - lo).len() * distance.max(1e-3);
    let eps = (hi - lo).len() * 1e-3;
    let n = samples.max(1);
    // Fibonacci hemisphere around +Z, rotated per vertex
    let dirs: Vec<V3> = (0..n)
        .map(|i| {
            let z = 1.0 - (i as f32 + 0.5) / n as f32;
            let r = (1.0 - z * z).max(0.0).sqrt();
            let a = i as f32 * 2.399_963;
            v3(r * a.cos(), r * a.sin(), z)
        })
        .collect();
    let mut out = vec![0f32; t.pos.len()];
    par_fill(&mut out, |start, chunk| {
        for (k, o) in chunk.iter_mut().enumerate() {
            let (p, nn) = (t.pos[start + k], t.vnorm[start + k]);
            let helper = if nn.y.abs() < 0.9 { v3(0.0, 1.0, 0.0) } else { v3(1.0, 0.0, 0.0) };
            let tu = helper.cross(nn).norm();
            let tv = nn.cross(tu);
            let o0 = p + nn * eps;
            let open = dirs.iter().filter(|d| g.raycast(t, o0, tu * d.x + tv * d.y + nn * d.z, 0.0, reach).is_none()).count();
            *o = open as f32 / n as f32;
        }
    });
    out
}

/// Bake the enabled domains from `target` onto `low`'s UV layout.
pub fn bake(low: &Mesh, target: &Mesh, grid: &TriGrid, s: &BakeSettings) -> Result<Baked, String> {
    if !low.has_uv() {
        return Err("The edit mesh has no UVs yet. Unwrap it first.".into());
    }
    if target.tris.is_empty() {
        return Err("There is no target mesh to bake from.".into());
    }
    if !(s.normal || s.color || s.occlusion) {
        return Err("No bake domains are enabled. Turn on Normal, Color or Occlusion.".into());
    }
    let out_res = s.resolution.clamp(16, 8192);
    let ss = s.supersample.clamp(1, 4);
    let res = out_res * ss;
    let (lo, hi) = target.bounds();
    let cage = (hi - lo).len() * s.cage;
    let mut ao = if s.occlusion { vertex_occlusion(target, grid, s.samples, s.ao_distance) } else { Vec::new() };
    if !ao.is_empty() && s.denoise > 0 {
        let nb = target.neighbors();
        for _ in 0..s.denoise {
            let old = ao.clone();
            for (i, a) in ao.iter_mut().enumerate() {
                if !nb[i].is_empty() {
                    let avg: f32 = nb[i].iter().map(|&j| old[j as usize]).sum::<f32>() / nb[i].len() as f32;
                    *a = old[i] * 0.5 + avg * 0.5;
                }
            }
        }
    }
    let tcol: Vec<V3> = if target.col.len() == target.pos.len() {
        target.col.iter().map(|c| v3(c[0], c[1], c[2])).collect()
    } else {
        vec![v3(0.8, 0.8, 0.8); target.pos.len()]
    };
    let ao_v: Vec<V3> = ao.iter().map(|a| v3(*a, *a, *a)).collect();
    let n = res * res;
    let mut tn = vec![[128u8, 128, 255, 255]; n];
    let mut wn = vec![[128u8, 128, 128, 255]; n];
    let mut gn = vec![[128u8, 128, 128, 255]; n];
    let mut cl = vec![[200u8, 200, 200, 255]; n];
    let mut oc = vec![[255u8, 255, 255, 255]; n];
    let mut mask = vec![false; n];
    let to8 = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;

    // 1. which low-poly triangle covers each texel (and where)
    let mut cover: Vec<(u32, f32, f32)> = vec![(u32::MAX, 0.0, 0.0); n];
    let mut frames: Vec<(V3, V3)> = Vec::with_capacity(low.tris.len());
    for (ti, tri) in low.tris.iter().enumerate() {
        let f = low.tri_face[ti] as usize;
        let face = &low.faces[f];
        // map the fan triangle's corners back to face-corner UVs
        let corner = |vi: u32| face.iter().position(|&x| x == vi).unwrap_or(0);
        let uvs: Vec<[f32; 2]> = tri.iter().map(|&vi| low.uv[low.fuv[f][corner(vi)] as usize]).collect();
        let p: Vec<V3> = tri.iter().map(|&vi| low.pos[vi as usize]).collect();
        // tangent frame from UV derivatives
        let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
        let (du1, dv1, du2, dv2) = (uvs[1][0] - uvs[0][0], uvs[1][1] - uvs[0][1], uvs[2][0] - uvs[0][0], uvs[2][1] - uvs[0][1]);
        let det = du1 * dv2 - du2 * dv1;
        let r = if det.abs() < 1e-12 { 0.0 } else { 1.0 / det };
        frames.push(((e1 * dv2 - e2 * dv1) * r, (e2 * du1 - e1 * du2) * r));
        let px: Vec<[f32; 2]> = uvs.iter().map(|q| [q[0] * res as f32, (1.0 - q[1]) * res as f32]).collect();
        let x0 = px.iter().map(|q| q[0]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let x1 = (px.iter().map(|q| q[0]).fold(f32::MIN, f32::max).ceil() as usize).min(res);
        let y0 = px.iter().map(|q| q[1]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let y1 = (px.iter().map(|q| q[1]).fold(f32::MIN, f32::max).ceil() as usize).min(res);
        let area = (px[1][0] - px[0][0]) * (px[2][1] - px[0][1]) - (px[2][0] - px[0][0]) * (px[1][1] - px[0][1]);
        if area.abs() < 1e-9 {
            continue;
        }
        for y in y0..y1 {
            for x in x0..x1 {
                let (sx, sy) = (x as f32 + 0.5, y as f32 + 0.5);
                let w1 = ((px[2][0] - px[0][0]) * (sy - px[0][1]) - (sx - px[0][0]) * (px[2][1] - px[0][1])) / -area;
                let w2 = ((px[1][0] - px[0][0]) * (sy - px[0][1]) - (sx - px[0][0]) * (px[1][1] - px[0][1])) / area;
                if 1.0 - w1 - w2 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                    continue;
                }
                cover[y * res + x] = (ti as u32, w1, w2);
            }
        }
    }
    // 2. every covered texel looks up the high-poly surface, in parallel
    #[derive(Clone, Copy)]
    struct Texel {
        tn: [u8; 4],
        wn: [u8; 4],
        gn: [u8; 4],
        cl: [u8; 4],
        oc: [u8; 4],
        hg: [u8; 4],
        ps: [u8; 4],
        hit: bool,
    }
    let blank = Texel { tn: [128, 128, 255, 255], wn: [128, 128, 128, 255], gn: [128, 128, 128, 255], cl: [200, 200, 200, 255], oc: [255; 4], hg: [128, 128, 128, 255], ps: [0, 0, 0, 255], hit: false };
    let mut texels = vec![blank; n];
    let ext = (hi - lo) * 1.0;
    par_fill(&mut texels, |start, chunk| {
        for (k, out) in chunk.iter_mut().enumerate() {
            let (ti, w1, w2) = cover[start + k];
            if ti == u32::MAX {
                continue;
            }
            let tri = low.tris[ti as usize];
            let w0 = 1.0 - w1 - w2;
            let pos = low.pos[tri[0] as usize] * w0 + low.pos[tri[1] as usize] * w1 + low.pos[tri[2] as usize] * w2;
            let nrm = (low.vnorm[tri[0] as usize] * w0 + low.vnorm[tri[1] as usize] * w1 + low.vnorm[tri[2] as usize] * w2).norm();
            // cast from outside the cage inwards, fall back to the nearest surface point
            let ray = grid.raycast(target, pos + nrm * cage, -nrm, 0.0, cage * 2.0);
            let dist = ray.map(|h| cage - h.t);
            let Some(h) = ray.or_else(|| grid.closest(target, pos)) else { continue };
            out.hit = true;
            let hn = interp_v3(target, &target.vnorm, &h).norm();
            out.wn = [to8(hn.x * 0.5 + 0.5), to8(hn.y * 0.5 + 0.5), to8(hn.z * 0.5 + 0.5), 255];
            out.gn = [to8(nrm.x * 0.5 + 0.5), to8(nrm.y * 0.5 + 0.5), to8(nrm.z * 0.5 + 0.5), 255];
            let (tang, bita) = frames[ti as usize];
            let t = (tang - nrm * nrm.dot(tang)).norm();
            let sign = if nrm.cross(t).dot(bita) < 0.0 { -1.0 } else { 1.0 };
            let b = nrm.cross(t) * sign;
            let g = if s.flip_green { -hn.dot(b) } else { hn.dot(b) };
            out.tn = [to8(hn.dot(t) * 0.5 + 0.5), to8(g * 0.5 + 0.5), to8(hn.dot(nrm) * 0.5 + 0.5), 255];
            let c = interp_v3(target, &tcol, &h);
            out.cl = [to8(c.x), to8(c.y), to8(c.z), 255];
            if !ao_v.is_empty() {
                let a = interp_v3(target, &ao_v, &h).x;
                out.oc = [to8(a), to8(a), to8(a), 255];
            }
            // height: how far the detail stands out from the low-poly surface (0.5 = on it)
            let hv = to8(0.5 + dist.unwrap_or(0.0) / (cage * 2.0));
            out.hg = [hv, hv, hv, 255];
            let q = h.p - lo;
            out.ps = [to8(q.x / ext.x.max(1e-6)), to8(q.y / ext.y.max(1e-6)), to8(q.z / ext.z.max(1e-6)), 255];
        }
    });
    for (i, t) in texels.iter().enumerate() {
        mask[i] = t.hit;
        tn[i] = t.tn;
        wn[i] = t.wn;
        gn[i] = t.gn;
        cl[i] = t.cl;
        oc[i] = t.oc;
    }
    // curvature from how the world normal turns across the texture (convex bright, cavities dark)
    let curv: Vec<[u8; 4]> = (0..n)
        .map(|i| {
            if !mask[i] {
                return [128, 128, 128, 255];
            }
            let (x, y) = (i % res, i / res);
            let at = |xx: usize, yy: usize| {
                let j = yy.min(res - 1) * res + xx.min(res - 1);
                let p = if mask[j] { tn[j] } else { tn[i] };
                [p[0] as f32 / 127.5 - 1.0, p[1] as f32 / 127.5 - 1.0]
            };
            let d = (at(x + 1, y)[0] - at(x.saturating_sub(1), y)[0]) + (at(x, y.saturating_sub(1))[1] - at(x, y + 1)[1]);
            let v = to8(0.5 + d * 2.0);
            [v, v, v, 255]
        })
        .collect();
    let mut maps = Vec::new();
    if s.normal {
        maps.push((MapKind::TangentNormal, tn));
        maps.push((MapKind::WorldNormal, wn));
    }
    if s.color {
        maps.push((MapKind::Color, cl));
    }
    if s.occlusion {
        maps.push((MapKind::Occlusion, oc));
    }
    maps.push((MapKind::GeoNormal, gn));
    if s.extra {
        maps.push((MapKind::Height, texels.iter().map(|t| t.hg).collect()));
        maps.push((MapKind::Position, texels.iter().map(|t| t.ps).collect()));
        maps.push((MapKind::Curvature, curv));
    }
    for (_, img) in maps.iter_mut() {
        dilate(img, &mask, res, s.padding * ss);
        if ss > 1 {
            *img = downsample(img, res, ss);
        }
    }
    Ok(Baked { size: out_res, maps })
}

/// Box-filter a `res` x `res` image down by `ss` on each side.
fn downsample(img: &[[u8; 4]], res: usize, ss: usize) -> Vec<[u8; 4]> {
    let out = res / ss;
    let mut v = vec![[0u8; 4]; out * out];
    for y in 0..out {
        for x in 0..out {
            let mut acc = [0u32; 4];
            for dy in 0..ss {
                for dx in 0..ss {
                    let p = img[(y * ss + dy) * res + x * ss + dx];
                    for k in 0..4 {
                        acc[k] += p[k] as u32;
                    }
                }
            }
            let n = (ss * ss) as u32;
            v[y * out + x] = [(acc[0] / n) as u8, (acc[1] / n) as u8, (acc[2] / n) as u8, (acc[3] / n) as u8];
        }
    }
    v
}

/// Grow baked texels outwards `passes` pixels so seams don't show background.
fn dilate(img: &mut [[u8; 4]], mask: &[bool], res: usize, passes: usize) {
    let mut m = mask.to_vec();
    for _ in 0..passes {
        let mut next = m.clone();
        let src = img.to_vec();
        for y in 0..res {
            for x in 0..res {
                let i = y * res + x;
                if m[i] {
                    continue;
                }
                let mut acc = [0u32; 4];
                let mut c = 0;
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= res as i32 || ny >= res as i32 {
                        continue;
                    }
                    let j = ny as usize * res + nx as usize;
                    if m[j] {
                        for k in 0..4 {
                            acc[k] += src[j][k] as u32;
                        }
                        c += 1;
                    }
                }
                if c > 0 {
                    img[i] = [(acc[0] / c) as u8, (acc[1] / c) as u8, (acc[2] / c) as u8, (acc[3] / c) as u8];
                    next[i] = true;
                }
            }
        }
        m = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seams_unwrap_flattens_an_open_cap_without_folds() {
        let mut m = quad_sphere(4);
        let keep: Vec<Vec<u32>> = (0..m.faces.len()).filter(|&f| m.face_center(f).y > 0.0).map(|f| m.faces[f].clone()).collect();
        m.faces = keep;
        m.compact();
        assert_eq!(unwrap(&mut m, 60.0, 0.02, true), 1);
        for f in &m.fuv {
            let (p, q, r) = (m.uv[f[0] as usize], m.uv[f[1] as usize], m.uv[f[2] as usize]);
            let area = (q[0] - p[0]) * (r[1] - p[1]) - (r[0] - p[0]) * (q[1] - p[1]);
            assert!(area > 0.0, "folded face");
        }
        // a closed shape with no seams falls back to angle charts
        let mut s = quad_sphere(3);
        assert!(unwrap(&mut s, 60.0, 0.02, true) >= 6);
    }

    #[test]
    fn unwrap_pack_and_bake_cover_texels() {
        let target = sample_target();
        let grid = TriGrid::build(&target);
        let mut low = quad_sphere(4);
        for p in low.pos.iter_mut() {
            if let Some(h) = grid.closest(&target, *p * 2.0) {
                *p = h.p;
            }
        }
        low.refresh();
        let n = unwrap(&mut low, 60.0, 0.02, false);
        assert!(n >= 6);
        for q in &low.uv {
            assert!(q[0] >= -1e-4 && q[0] <= 1.0001 && q[1] >= -1e-4 && q[1] <= 1.0001);
        }
        let s = BakeSettings { resolution: 64, samples: 4, padding: 2, supersample: 2, ..Default::default() };
        let b = bake(&low, &target, &grid, &s).unwrap();
        assert_eq!(b.maps.len(), 8, "normal, world, colour, AO, geo + height, position, curvature");
        assert!(b.maps.iter().all(|m| m.1.len() == 64 * 64));
        let tn = &b.maps[0].1;
        // tangent normals should mostly point "up" (blue) on a smooth-ish target
        let blue = tn.iter().filter(|p| p[2] > 180).count();
        assert!(blue > tn.len() / 3, "blue {} of {}", blue, tn.len());
    }
}
