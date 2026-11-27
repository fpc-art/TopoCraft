//! Sculpt brushes on the target mesh: vertex hash grid for fast brush queries, local normal
//! updates, and a per-vertex mask that protects areas from every deforming brush.
use crate::geom::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Brush {
    Draw,
    Clay,
    Inflate,
    Smooth,
    Flatten,
    Pinch,
    Crease,
    Layer,
    Mask,
    /// Vertex colour paint (Ctrl blurs the colours instead).
    Paint,
    SnakeHook,
    Nudge,
    Twist,
}

/// Brush falloff shapes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Falloff {
    Smooth,
    Linear,
    Sharp,
    Flat,
}
impl Falloff {
    pub const ALL: [Falloff; 4] = [Falloff::Smooth, Falloff::Linear, Falloff::Sharp, Falloff::Flat];
    pub fn at(self, x: f32) -> f32 {
        if x >= 1.0 {
            return 0.0;
        }
        match self {
            Falloff::Smooth => falloff(x),
            Falloff::Linear => 1.0 - x,
            Falloff::Sharp => (1.0 - x).powi(3),
            Falloff::Flat => if x < 0.75 { 1.0 } else { falloff((x - 0.75) * 4.0) },
        }
    }
}

/// Uniform hash grid over vertex positions.
pub struct VertGrid {
    cell: f32,
    map: HashMap<(i32, i32, i32), Vec<u32>>,
}
impl VertGrid {
    pub fn build(pos: &[V3], cell: f32) -> VertGrid {
        let cell = cell.max(1e-6);
        let mut map: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new();
        for (i, p) in pos.iter().enumerate() {
            map.entry(Self::key(*p, cell)).or_default().push(i as u32);
        }
        VertGrid { cell, map }
    }
    fn key(p: V3, cell: f32) -> (i32, i32, i32) {
        ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32)
    }
    /// Vertices whose *current* position lies within `r` of `c`. `slack` covers how far
    /// vertices may have moved since the grid was built.
    pub fn query(&self, pos: &[V3], c: V3, r: f32, slack: f32, out: &mut Vec<u32>) {
        out.clear();
        let rr = r + slack;
        let (a, b) = (Self::key(c - v3(rr, rr, rr), self.cell), Self::key(c + v3(rr, rr, rr), self.cell));
        for x in a.0..=b.0 {
            for y in a.1..=b.1 {
                for z in a.2..=b.2 {
                    if let Some(v) = self.map.get(&(x, y, z)) {
                        out.extend(v.iter().copied().filter(|&i| (pos[i as usize] - c).len() < r));
                    }
                }
            }
        }
    }
}

/// State kept for one brush stroke.
pub struct Stroke {
    pub grid: VertGrid,
    pub nb: Vec<Vec<u32>>,
    pub vert_tris: Vec<Vec<u32>>,
    built_r: f32,
    moved: f32,
    /// Layer brush: starting positions/normals and how far each vertex has been raised.
    orig: Vec<V3>,
    orig_n: Vec<V3>,
    layer: HashMap<u32, f32>,
}

impl Stroke {
    pub fn new(m: &Mesh, r: f32) -> Stroke {
        let mut vert_tris = vec![Vec::new(); m.pos.len()];
        for (ti, t) in m.tris.iter().enumerate() {
            for &v in t {
                vert_tris[v as usize].push(ti as u32);
            }
        }
        Stroke { grid: VertGrid::build(&m.pos, r.max(1e-4)), nb: m.neighbors(), vert_tris, built_r: r, moved: 0.0, orig: m.pos.clone(), orig_n: m.vnorm.clone(), layer: HashMap::new() }
    }
}

pub struct DabParams {
    pub brush: Brush,
    pub radius: f32,
    pub strength: f32,
    pub negative: bool,
    /// Paint colour for `Brush::Paint`.
    pub color: [f32; 3],
    pub curve: Falloff,
    /// How far the pointer moved since the last dab, in world units (Snake Hook, Nudge).
    pub drag: V3,
}

/// Apply one dab at `c`. Returns the touched vertices (normals already updated).
pub fn dab(m: &mut Mesh, mask: &mut [f32], st: &mut Stroke, c: V3, p: &DabParams) -> Vec<u32> {
    let r = p.radius;
    if st.moved > st.built_r * 0.5 || r > st.built_r * 2.0 || r < st.built_r * 0.25 {
        st.grid = VertGrid::build(&m.pos, r);
        st.built_r = r;
        st.moved = 0.0;
    }
    let mut ids = Vec::new();
    st.grid.query(&m.pos, c, r, st.moved + r * 0.05, &mut ids);
    if ids.is_empty() {
        return ids;
    }
    let sign = if p.negative { -1.0 } else { 1.0 };
    let w: Vec<f32> = ids.iter().map(|&i| p.curve.at((m.pos[i as usize] - c).len() / r) * (1.0 - mask.get(i as usize).copied().unwrap_or(0.0))).collect();
    if p.brush == Brush::Paint {
        if m.col.len() != m.pos.len() {
            m.col = vec![[0.85; 3]; m.pos.len()];
        }
        let old: Vec<[f32; 3]> = if p.negative { ids.iter().map(|&i| m.col[i as usize]).collect() } else { Vec::new() };
        for (k, &i) in ids.iter().enumerate() {
            let t = (w[k] * p.strength).min(1.0);
            let goal = if p.negative {
                // blur: average of the neighbours
                let nb = &st.nb[i as usize];
                if nb.is_empty() { old[k] } else {
                    let s = nb.iter().fold([0.0; 3], |a, &j| { let c = m.col[j as usize]; [a[0] + c[0], a[1] + c[1], a[2] + c[2]] });
                    s.map(|x| x / nb.len() as f32)
                }
            } else {
                p.color
            };
            let c = &mut m.col[i as usize];
            for q in 0..3 {
                c[q] += (goal[q] - c[q]) * t;
            }
        }
        return ids;
    }
    if p.brush == Brush::Mask {
        for &i in &ids {
            let f = p.curve.at((m.pos[i as usize] - c).len() / r) * p.strength;
            if let Some(x) = mask.get_mut(i as usize) {
                *x = (*x + f * sign).clamp(0.0, 1.0);
            }
        }
        return ids;
    }
    let mut avg_n = V3::default();
    let mut avg_p = V3::default();
    let mut wsum = 0.0;
    for &i in &ids {
        let f = falloff((m.pos[i as usize] - c).len() / r);
        avg_n += m.vnorm[i as usize] * f;
        avg_p += m.pos[i as usize] * f;
        wsum += f;
    }
    if wsum <= 0.0 {
        return Vec::new();
    }
    let n = avg_n.norm();
    let plane = avg_p * (1.0 / wsum);
    let amount = r * 0.06 * p.strength;
    let before: Vec<V3> = ids.iter().map(|&i| m.pos[i as usize]).collect();
    match p.brush {
        Brush::Draw => {
            for (k, &i) in ids.iter().enumerate() {
                m.pos[i as usize] += n * (amount * w[k] * sign);
            }
        }
        Brush::Inflate => {
            for (k, &i) in ids.iter().enumerate() {
                let vn = m.vnorm[i as usize];
                m.pos[i as usize] += vn * (amount * w[k] * sign);
            }
        }
        Brush::Clay => {
            // pull everything under a plane lifted above the surface up to it (scrape when negative)
            let lift = plane + n * (r * 0.12 * p.strength * sign);
            for (k, &i) in ids.iter().enumerate() {
                let q = m.pos[i as usize];
                let d = (q - lift).dot(n);
                if d * sign < 0.0 {
                    m.pos[i as usize] = q - n * (d * w[k] * 0.5);
                }
            }
        }
        Brush::Flatten => {
            for (k, &i) in ids.iter().enumerate() {
                let q = m.pos[i as usize];
                let off = (q - plane).dot(n);
                m.pos[i as usize] = q - n * (off * w[k] * p.strength * 0.5);
            }
        }
        Brush::Pinch | Brush::Crease => {
            for (k, &i) in ids.iter().enumerate() {
                let q = m.pos[i as usize];
                let to_c = c - q;
                let along = to_c - n * to_c.dot(n);
                let (pinch, dig) = if p.brush == Brush::Crease { (0.12, -amount * 0.8) } else { (0.15 * sign, 0.0) };
                m.pos[i as usize] = q + along * (w[k] * p.strength * pinch) + n * (dig * w[k] * sign);
            }
        }
        Brush::Layer => {
            let h = r * 0.18 * p.strength;
            for (k, &i) in ids.iter().enumerate() {
                let Some((o, on)) = st.orig.get(i as usize).zip(st.orig_n.get(i as usize)) else { continue };
                let cur = st.layer.entry(i).or_insert(0.0);
                *cur = (*cur + w[k] * h * 0.25).min(h);
                m.pos[i as usize] = *o + *on * (*cur * sign);
            }
        }
        Brush::Smooth => {
            // relax brush: one pass at w * strength, then up to 15 t^2 extra passes
            let t = (2.0 * (p.strength - 0.5)).clamp(0.0, 1.0);
            let extra = 15.0 * t * t;
            let passes = 1 + extra.ceil() as usize;
            for pass in 0..passes {
                let scale = if pass == 0 { 1.0 } else { (extra - (pass - 1) as f32).min(1.0) };
                let old: Vec<V3> = ids.iter().map(|&i| m.pos[i as usize]).collect();
                for (k, &i) in ids.iter().enumerate() {
                    let nb = &st.nb[i as usize];
                    if nb.is_empty() {
                        continue;
                    }
                    let mut a = V3::default();
                    for &j in nb {
                        a += m.pos[j as usize];
                    }
                    a = a * (1.0 / nb.len() as f32);
                    let goal = old[k] * 0.5 + a * 0.5;
                    m.pos[i as usize] = old[k] + (goal - old[k]) * (w[k] * p.strength.max(0.2) * scale);
                }
            }
        }
        Brush::SnakeHook => {
            for (k, &i) in ids.iter().enumerate() {
                m.pos[i as usize] += p.drag * w[k].min(1.0);
            }
        }
        Brush::Nudge => {
            let t = p.drag - n * p.drag.dot(n);
            for (k, &i) in ids.iter().enumerate() {
                m.pos[i as usize] += t * (w[k] * p.strength);
            }
        }
        Brush::Twist => {
            for (k, &i) in ids.iter().enumerate() {
                let d = m.pos[i as usize] - c;
                let a = w[k] * p.strength * 0.12 * sign;
                let (ca, sa) = (a.cos(), a.sin());
                m.pos[i as usize] = c + d * ca + n.cross(d) * sa + n * (n.dot(d) * (1.0 - ca));
            }
        }
        Brush::Mask | Brush::Paint => {}
    }
    let mv = ids.iter().zip(&before).map(|(&i, b)| (m.pos[i as usize] - *b).len()).fold(0.0, f32::max);
    st.moved += mv;
    local_normals(m, &st.vert_tris, &ids);
    ids
}

/// Recompute normals of `ids` and their one-ring.
pub fn local_normals(m: &mut Mesh, vert_tris: &[Vec<u32>], ids: &[u32]) {
    let mut tris = HashSet::new();
    for &i in ids {
        if let Some(t) = vert_tris.get(i as usize) {
            tris.extend(t.iter().copied());
        }
    }
    let mut verts = HashSet::new();
    for &t in &tris {
        verts.extend(m.tris[t as usize].iter().copied());
    }
    for v in verts {
        let mut n = V3::default();
        for &t in &vert_tris[v as usize] {
            let t = m.tris[t as usize];
            let (a, b, c) = (m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]);
            n += (b - a).cross(c - a);
        }
        m.vnorm[v as usize] = n.norm();
    }
}

// ---------------------------------------------------------------- dynamic detail

/// Dynamic topology (split only): split every edge longer than `max_edge` among the
/// triangles near `c`, plus any triangle sharing a split edge, so detail appears where you
/// sculpt. The mesh must be all triangles. Colours and the mask follow. Returns true if it changed.
pub fn refine(m: &mut Mesh, mask: &mut Vec<f32>, c: V3, r: f32, max_edge: f32) -> bool {
    let near = |v: u32| (m.pos[v as usize] - c).len() < r * 1.2;
    let mut split: HashMap<(u32, u32), u32> = HashMap::new();
    let has_col = m.col.len() == m.pos.len();
    for f in &m.faces {
        if f.len() != 3 || !f.iter().any(|&v| near(v)) {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (f[k], f[(k + 1) % 3]);
            if (m.pos[a as usize] - m.pos[b as usize]).len() > max_edge {
                split.entry(edge_key(a, b)).or_insert(u32::MAX);
            }
        }
    }
    if split.is_empty() || m.pos.len() > 2_000_000 {
        return false;
    }
    for (e, id) in split.iter_mut() {
        let (a, b) = (e.0 as usize, e.1 as usize);
        m.pos.push((m.pos[a] + m.pos[b]) * 0.5);
        if has_col {
            let (x, y) = (m.col[a], m.col[b]);
            m.col.push([(x[0] + y[0]) * 0.5, (x[1] + y[1]) * 0.5, (x[2] + y[2]) * 0.5]);
        }
        mask.push((mask.get(a).copied().unwrap_or(0.0) + mask.get(b).copied().unwrap_or(0.0)) * 0.5);
        *id = (m.pos.len() - 1) as u32;
    }
    let old = std::mem::take(&mut m.faces);
    for f in old {
        if f.len() != 3 {
            m.faces.push(f);
            continue;
        }
        let mid: Vec<Option<u32>> = (0..3).map(|k| split.get(&edge_key(f[k], f[(k + 1) % 3])).copied()).collect();
        match mid.iter().filter(|x| x.is_some()).count() {
            0 => m.faces.push(f),
            3 => {
                let (a, b, cc) = (mid[0].unwrap(), mid[1].unwrap(), mid[2].unwrap());
                m.faces.push(vec![f[0], a, cc]);
                m.faces.push(vec![a, f[1], b]);
                m.faces.push(vec![cc, b, f[2]]);
                m.faces.push(vec![a, b, cc]);
            }
            _ => {
                // fan from the first new point round the polygon
                let mut poly = Vec::new();
                for k in 0..3 {
                    poly.push(f[k]);
                    if let Some(x) = mid[k] {
                        poly.push(x);
                    }
                }
                let s = poly.iter().position(|v| mid.contains(&Some(*v))).unwrap();
                poly.rotate_left(s);
                for k in 1..poly.len() - 1 {
                    m.faces.push(vec![poly[0], poly[k], poly[k + 1]]);
                }
            }
        }
    }
    m.refresh();
    true
}

// ---------------------------------------------------------------- remesh

/// Voxel remesh: sample the signed distance to `m` on a grid `res` cells across its longest
/// side and extract the surface with naive surface nets (one point per surface cell, one quad per
/// crossing grid edge), then pull the points back onto the original surface. Gives an even,
/// closed, all-quad mesh; closes holes and merges overlapping parts.
pub fn remesh(m: &Mesh, grid: &TriGrid, res: usize) -> Option<Mesh> {
    if m.tris.is_empty() {
        return None;
    }
    let (lo0, hi0) = m.bounds();
    let ext = hi0 - lo0;
    let h = ext.x.max(ext.y).max(ext.z) / res.max(8) as f32;
    let lo = lo0 - v3(h, h, h) * 2.5;
    let n = [((ext.x / h) as usize + 6), ((ext.y / h) as usize + 6), ((ext.z / h) as usize + 6)];
    let idx = |x: usize, y: usize, z: usize| x + n[0] * (y + n[1] * z);
    let at = |x: usize, y: usize, z: usize| lo + v3(x as f32, y as f32, z as f32) * h;
    let total = n[0] * n[1] * n[2];
    // narrow band: grid points near any triangle get a real signed distance
    let mut band = vec![false; total];
    for t in &m.tris {
        let (a, b, c) = (m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]);
        let (tlo, thi) = (a.min(b).min(c) - v3(h, h, h) * 1.5, a.max(b).max(c) + v3(h, h, h) * 1.5);
        let g = |p: V3| [((p.x - lo.x) / h).floor().max(0.0) as usize, ((p.y - lo.y) / h).floor().max(0.0) as usize, ((p.z - lo.z) / h).floor().max(0.0) as usize];
        let (i0, i1) = (g(tlo), g(thi));
        for z in i0[2]..=(i1[2] + 1).min(n[2] - 1) {
            for y in i0[1]..=(i1[1] + 1).min(n[1] - 1) {
                for x in i0[0]..=(i1[0] + 1).min(n[0] - 1) {
                    band[idx(x, y, z)] = true;
                }
            }
        }
    }
    let mut val = vec![0f32; total];
    // outside = reachable from the corner without crossing the band
    let mut outside = vec![false; total];
    let mut stack = vec![0usize];
    outside[0] = true;
    while let Some(i) = stack.pop() {
        let (x, y, z) = (i % n[0], (i / n[0]) % n[1], i / (n[0] * n[1]));
        let mut push = |x: usize, y: usize, z: usize| {
            let j = idx(x, y, z);
            if !band[j] && !outside[j] {
                outside[j] = true;
                stack.push(j);
            }
        };
        if x > 0 { push(x - 1, y, z) }
        if y > 0 { push(x, y - 1, z) }
        if z > 0 { push(x, y, z - 1) }
        if x + 1 < n[0] { push(x + 1, y, z) }
        if y + 1 < n[1] { push(x, y + 1, z) }
        if z + 1 < n[2] { push(x, y, z + 1) }
    }
    for z in 0..n[2] {
        for y in 0..n[1] {
            for x in 0..n[0] {
                let i = idx(x, y, z);
                val[i] = if band[i] {
                    let p = at(x, y, z);
                    match grid.closest(m, p) {
                        Some(hit) => {
                            let t = m.tris[hit.tri as usize];
                            let fnrm = (m.pos[t[1] as usize] - m.pos[t[0] as usize]).cross(m.pos[t[2] as usize] - m.pos[t[0] as usize]);
                            let d = hit.t.max(h * 1e-3);
                            if (p - hit.p).dot(fnrm) >= 0.0 { d } else { -d }
                        }
                        None => h,
                    }
                } else if outside[i] {
                    h * 4.0
                } else {
                    -h * 4.0
                };
            }
        }
    }
    // one point per cell the surface passes through
    let mut cell_vert = vec![u32::MAX; total];
    let mut out = Mesh::default();
    const CORNERS: [[usize; 3]; 8] = [[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0], [0, 0, 1], [1, 0, 1], [0, 1, 1], [1, 1, 1]];
    const EDGES: [[usize; 2]; 12] = [[0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7]];
    for z in 0..n[2] - 1 {
        for y in 0..n[1] - 1 {
            for x in 0..n[0] - 1 {
                let v: Vec<f32> = CORNERS.iter().map(|c| val[idx(x + c[0], y + c[1], z + c[2])]).collect();
                if v.iter().all(|&d| d > 0.0) || v.iter().all(|&d| d <= 0.0) {
                    continue;
                }
                let mut sum = V3::default();
                let mut k = 0.0;
                for e in EDGES {
                    let (a, b) = (v[e[0]], v[e[1]]);
                    if (a > 0.0) != (b > 0.0) {
                        let t = a / (a - b);
                        let (ca, cb) = (CORNERS[e[0]], CORNERS[e[1]]);
                        let pa = at(x + ca[0], y + ca[1], z + ca[2]);
                        let pb = at(x + cb[0], y + cb[1], z + cb[2]);
                        sum += pa + (pb - pa) * t;
                        k += 1.0;
                    }
                }
                out.pos.push(sum * (1.0 / k));
                cell_vert[idx(x, y, z)] = (out.pos.len() - 1) as u32;
            }
        }
    }
    // one quad per grid edge the surface crosses, around the edge's four cells
    let cv = |x: usize, y: usize, z: usize| cell_vert[idx(x, y, z)];
    for z in 1..n[2] - 1 {
        for y in 1..n[1] - 1 {
            for x in 1..n[0] - 1 {
                let a = val[idx(x, y, z)];
                for axis in 0..3 {
                    let (bx, by, bz) = [(x + 1, y, z), (x, y + 1, z), (x, y, z + 1)][axis];
                    let b = val[idx(bx, by, bz)];
                    if (a > 0.0) == (b > 0.0) {
                        continue;
                    }
                    // the two other axes, ordered so (u x v) = this axis
                    let q = match axis {
                        0 => [cv(x, y - 1, z - 1), cv(x, y, z - 1), cv(x, y, z), cv(x, y - 1, z)],
                        1 => [cv(x - 1, y, z - 1), cv(x - 1, y, z), cv(x, y, z), cv(x, y, z - 1)],
                        _ => [cv(x - 1, y - 1, z), cv(x, y - 1, z), cv(x, y, z), cv(x - 1, y, z)],
                    };
                    if q.contains(&u32::MAX) {
                        continue;
                    }
                    let mut f = q.to_vec();
                    if a > 0.0 {
                        f.reverse(); // the surface faces from inside (a) to outside (b)
                    }
                    out.faces.push(f);
                }
            }
        }
    }
    if out.faces.is_empty() {
        return None;
    }
    out.compact();
    // settle the points onto the original surface
    let w = vec![0.5; out.pos.len()];
    out.relax(&w, false);
    for p in out.pos.iter_mut() {
        if let Some(hit) = grid.closest(m, *p) {
            *p = hit.p;
        }
    }
    out.refresh();
    if out.col.is_empty() && m.col.len() == m.pos.len() {
        out.col = out.pos.iter().map(|p| grid.closest(m, *p).map_or([0.8; 3], |hit| {
            let t = m.tris[hit.tri as usize];
            let c = |i: u32| m.col[i as usize];
            let (w0, w1, w2) = (1.0 - hit.u - hit.v, hit.u, hit.v);
            std::array::from_fn(|k| c(t[0])[k] * w0 + c(t[1])[k] * w1 + c(t[2])[k] * w2)
        })).collect();
    }
    Some(out)
}

// ---------------------------------------------------------------- base shapes

/// Quads on a (u, v) grid mapped through `f`, closing the u and/or v direction when wrapped.
pub fn grid_surface(nu: usize, nv: usize, wrap_u: bool, wrap_v: bool, f: impl Fn(f32, f32) -> V3) -> Mesh {
    let (cu, cv) = (if wrap_u { nu } else { nu + 1 }, if wrap_v { nv } else { nv + 1 });
    let mut m = Mesh::default();
    for j in 0..cv {
        for i in 0..cu {
            m.pos.push(f(i as f32 / nu as f32, j as f32 / nv as f32));
        }
    }
    let id = |i: usize, j: usize| ((j % cv) * cu + (i % cu)) as u32;
    for j in 0..nv {
        for i in 0..nu {
            m.faces.push(vec![id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)]);
        }
    }
    m.refresh();
    m
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Primitive {
    Sphere,
    Cube,
    Cylinder,
    Torus,
    Plane,
}
impl Primitive {
    pub const ALL: [Primitive; 5] = [Primitive::Sphere, Primitive::Cube, Primitive::Cylinder, Primitive::Torus, Primitive::Plane];
    pub fn label(self) -> &'static str {
        match self {
            Primitive::Sphere => "Sphere",
            Primitive::Cube => "Cube",
            Primitive::Cylinder => "Cylinder",
            Primitive::Torus => "Torus",
            Primitive::Plane => "Plane",
        }
    }
}

/// A quad base mesh about one unit across, `detail` controls the quad count.
pub fn primitive(p: Primitive, detail: usize) -> Mesh {
    use std::f32::consts::TAU;
    let d = detail.max(2);
    let mut m = match p {
        Primitive::Sphere => quad_sphere(d),
        Primitive::Cube => {
            let mut m = quad_sphere(d);
            // push the cube-sphere back onto the cube
            for q in m.pos.iter_mut() {
                let a = q.x.abs().max(q.y.abs()).max(q.z.abs());
                *q = *q * (0.8 / a);
            }
            m
        }
        Primitive::Cylinder => {
            let (nu, nv) = (d * 4, d * 2);
            let mut m = grid_surface(nu, nv, true, false, |u, v| v3((u * TAU).cos() * 0.6, v * 2.0 - 1.0, -(u * TAU).sin() * 0.6));
            // caps as n-gons
            let ring = |j: usize| (0..nu).map(|i| (j * nu + i) as u32).collect::<Vec<u32>>();
            let mut bottom = ring(0);
            bottom.reverse();
            m.faces.push(bottom);
            m.faces.push(ring(nv));
            m
        }
        Primitive::Torus => grid_surface(d * 4, d * 2, true, true, |u, v| {
            let (a, b) = (u * TAU, v * TAU);
            let rr = 0.7 + 0.28 * b.cos();
            v3(rr * a.cos(), 0.28 * b.sin(), -rr * a.sin())
        }),
        Primitive::Plane => grid_surface(d * 2, d * 2, false, false, |u, v| v3(u * 2.0 - 1.0, 0.0, 1.0 - v * 2.0)),
    };
    m.refresh();
    m.fix_normals();
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draw_raises_and_mask_protects() {
        let mut m = primitive(Primitive::Sphere, 8);
        let top = (0..m.pos.len()).max_by(|&a, &b| m.pos[a].y.partial_cmp(&m.pos[b].y).unwrap()).unwrap();
        let c = m.pos[top];
        let mut mask = vec![0.0; m.pos.len()];
        let mut st = Stroke::new(&m, 0.4);
        let p = DabParams { brush: Brush::Draw, radius: 0.4, strength: 1.0, negative: false, color: [1.0; 3], curve: Falloff::Smooth, drag: V3::default() };
        dab(&mut m, &mut mask, &mut st, c, &p);
        assert!(m.pos[top].y > c.y, "draw lifts the surface");
        let mut mask = vec![1.0; m.pos.len()];
        let before = m.pos[top];
        dab(&mut m, &mut mask, &mut st, c, &p);
        assert_eq!(m.pos[top], before, "a fully masked vertex does not move");
    }

    #[test]
    fn refine_splits_long_edges_and_stays_closed() {
        let mut m = primitive(Primitive::Sphere, 3);
        m.triangulate();
        let n = m.tris.len();
        let mut mask = vec![0.0; m.pos.len()];
        let top = v3(0.0, 1.0, 0.0);
        assert!(refine(&mut m, &mut mask, top, 0.6, 0.1));
        assert!(m.tris.len() > n);
        assert_eq!(mask.len(), m.pos.len());
        let h = health(&m);
        assert_eq!((h.holes_edges, h.nonmanifold_edges), (0, 0), "no cracks between split and unsplit triangles");
    }

    #[test]
    fn remesh_makes_a_closed_even_quad_sphere() {
        let mut m = primitive(Primitive::Sphere, 6);
        m.triangulate();
        let g = TriGrid::build(&m);
        let r = remesh(&m, &g, 24).expect("remesh");
        let h = health(&r);
        assert_eq!((h.holes_edges, h.nonmanifold_edges), (0, 0), "closed and manifold");
        assert!(r.faces.iter().all(|f| f.len() == 4));
        assert!(r.pos.iter().all(|p| (p.len() - 1.0).abs() < 0.08), "points sit on the sphere");
        // outward facing
        let f = (0..r.faces.len()).max_by(|&a, &b| r.face_center(a).y.partial_cmp(&r.face_center(b).y).unwrap()).unwrap();
        assert!(r.face_normal(f).y > 0.5);
    }

    #[test]
    fn primitives_are_closed_where_they_should_be() {
        for p in [Primitive::Sphere, Primitive::Cube, Primitive::Torus, Primitive::Cylinder] {
            let m = primitive(p, 4);
            assert_eq!(health(&m).holes_edges, 0, "{p:?} has holes");
        }
        assert!(health(&primitive(Primitive::Plane, 4)).holes_edges > 0);
    }
}
