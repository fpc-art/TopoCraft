//! Small 3D math, the polygon mesh and a triangle grid for picking, snapping and baking.
use std::collections::{HashMap, HashSet};
use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}
impl V3 {
    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: V3) -> V3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn norm(self) -> V3 {
        let l = self.len();
        if l > 1e-12 { self * (1.0 / l) } else { v3(0.0, 1.0, 0.0) }
    }
    pub fn mirror_x(self) -> V3 {
        v3(-self.x, self.y, self.z)
    }
    pub fn min(self, o: V3) -> V3 {
        v3(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    pub fn max(self, o: V3) -> V3 {
        v3(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
    pub fn axis(self, i: usize) -> f32 {
        [self.x, self.y, self.z][i]
    }
}
impl Add for V3 { type Output = V3; fn add(self, o: V3) -> V3 { v3(self.x + o.x, self.y + o.y, self.z + o.z) } }
impl Sub for V3 { type Output = V3; fn sub(self, o: V3) -> V3 { v3(self.x - o.x, self.y - o.y, self.z - o.z) } }
impl Mul<f32> for V3 { type Output = V3; fn mul(self, s: f32) -> V3 { v3(self.x * s, self.y * s, self.z * s) } }
impl Neg for V3 { type Output = V3; fn neg(self) -> V3 { v3(-self.x, -self.y, -self.z) } }
impl AddAssign for V3 { fn add_assign(&mut self, o: V3) { *self = *self + o } }
impl SubAssign for V3 { fn sub_assign(&mut self, o: V3) { *self = *self - o } }

/// Brush falloff shared by every brush: 1 - smoothstep(x) = `1 - (3 - 2x) x^2`.
pub fn falloff(x: f32) -> f32 {
    if x >= 1.0 { 0.0 } else { 1.0 - (3.0 - 2.0 * x) * x * x }
}

pub fn edge_key(a: u32, b: u32) -> (u32, u32) {
    if a < b { (a, b) } else { (b, a) }
}

/// A polygon mesh. Faces are vertex loops (triangles, quads or n-gons).
/// UVs are optional: `uv` holds UV points and `fuv` names one per face corner.
#[derive(Clone, Default)]
pub struct Mesh {
    pub pos: Vec<V3>,
    pub faces: Vec<Vec<u32>>,
    pub col: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub fuv: Vec<Vec<u32>>,
    pub seams: HashSet<(u32, u32)>,
    // caches, rebuilt by `refresh`
    pub vnorm: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
    pub tri_face: Vec<u32>,
}

impl Mesh {
    pub fn has_uv(&self) -> bool {
        !self.faces.is_empty() && self.fuv.len() == self.faces.len()
    }
    pub fn clear_uv(&mut self) {
        self.uv.clear();
        self.fuv.clear();
    }

    /// Rebuild the fan triangulation and vertex normals.
    pub fn refresh(&mut self) {
        self.tris.clear();
        self.tri_face.clear();
        for (fi, f) in self.faces.iter().enumerate() {
            for k in 1..f.len().saturating_sub(1) {
                self.tris.push([f[0], f[k], f[k + 1]]);
                self.tri_face.push(fi as u32);
            }
        }
        self.update_normals();
    }

    pub fn update_normals(&mut self) {
        let mut n = vec![V3::default(); self.pos.len()];
        for t in &self.tris {
            let (a, b, c) = (self.pos[t[0] as usize], self.pos[t[1] as usize], self.pos[t[2] as usize]);
            let fnrm = (b - a).cross(c - a);
            for &i in t {
                n[i as usize] += fnrm;
            }
        }
        self.vnorm = n.into_iter().map(|v| v.norm()).collect();
    }

    pub fn face_normal(&self, f: usize) -> V3 {
        let face = &self.faces[f];
        let mut n = V3::default();
        for k in 0..face.len() {
            let a = self.pos[face[k] as usize];
            let b = self.pos[face[(k + 1) % face.len()] as usize];
            n += v3((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
        }
        n.norm()
    }
    /// Normal of a face that uses edge `e` (+Y if none does).
    pub fn face_normal_at_edge(&self, e: (u32, u32)) -> V3 {
        (0..self.faces.len())
            .find(|&f| {
                let face = &self.faces[f];
                (0..face.len()).any(|k| edge_key(face[k], face[(k + 1) % face.len()]) == e)
            })
            .map_or(v3(0.0, 1.0, 0.0), |f| self.face_normal(f))
    }

    pub fn face_center(&self, f: usize) -> V3 {
        let face = &self.faces[f];
        let mut c = V3::default();
        for &i in face {
            c += self.pos[i as usize];
        }
        c * (1.0 / face.len().max(1) as f32)
    }

    pub fn bounds(&self) -> (V3, V3) {
        let mut lo = v3(f32::MAX, f32::MAX, f32::MAX);
        let mut hi = v3(f32::MIN, f32::MIN, f32::MIN);
        for p in &self.pos {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        if self.pos.is_empty() { (V3::default(), V3::default()) } else { (lo, hi) }
    }

    pub fn neighbors(&self) -> Vec<Vec<u32>> {
        let mut nb: Vec<Vec<u32>> = vec![Vec::new(); self.pos.len()];
        for f in &self.faces {
            for k in 0..f.len() {
                let (a, b) = (f[k], f[(k + 1) % f.len()]);
                if !nb[a as usize].contains(&b) { nb[a as usize].push(b); }
                if !nb[b as usize].contains(&a) { nb[b as usize].push(a); }
            }
        }
        nb
    }

    /// Edge -> how many faces use it.
    pub fn edge_counts(&self) -> HashMap<(u32, u32), u32> {
        let mut m = HashMap::new();
        for f in &self.faces {
            for k in 0..f.len() {
                *m.entry(edge_key(f[k], f[(k + 1) % f.len()])).or_insert(0) += 1;
            }
        }
        m
    }

    pub fn boundary_verts(&self) -> Vec<bool> {
        let mut b = vec![false; self.pos.len()];
        for ((x, y), c) in self.edge_counts() {
            if c == 1 {
                b[x as usize] = true;
                b[y as usize] = true;
            }
        }
        b
    }

    pub fn quad_count(&self) -> usize {
        self.faces.iter().filter(|f| f.len() == 4).count()
    }
    pub fn tri_count(&self) -> usize {
        self.faces.iter().filter(|f| f.len() == 3).count()
    }
    pub fn edge_count(&self) -> usize {
        self.edge_counts().len()
    }

    /// Drop vertices no face uses; remaps seams, colours.
    pub fn compact(&mut self) {
        let mut used = vec![false; self.pos.len()];
        for f in &self.faces {
            for &i in f {
                used[i as usize] = true;
            }
        }
        let mut remap = vec![u32::MAX; self.pos.len()];
        let mut pos = Vec::new();
        let mut col = Vec::new();
        for (i, u) in used.iter().enumerate() {
            if *u {
                remap[i] = pos.len() as u32;
                pos.push(self.pos[i]);
                if let Some(c) = self.col.get(i) { col.push(*c); }
            }
        }
        for f in &mut self.faces {
            for i in f.iter_mut() {
                *i = remap[*i as usize];
            }
        }
        self.seams = self
            .seams
            .iter()
            .filter(|(a, b)| remap[*a as usize] != u32::MAX && remap[*b as usize] != u32::MAX)
            .map(|(a, b)| edge_key(remap[*a as usize], remap[*b as usize]))
            .collect();
        self.pos = pos;
        if col.len() == self.pos.len() { self.col = col } else { self.col.clear() }
        self.refresh();
    }

    pub fn delete_faces(&mut self, del: &HashSet<usize>) {
        let keep_uv = self.has_uv();
        let mut faces = Vec::new();
        let mut fuv = Vec::new();
        for (i, f) in self.faces.iter().enumerate() {
            if !del.contains(&i) {
                faces.push(f.clone());
                if keep_uv { fuv.push(self.fuv[i].clone()); }
            }
        }
        self.faces = faces;
        self.fuv = fuv;
        self.compact();
    }

    /// Laplacian relax relax: each free vertex
    /// becomes `0.5 * old + 0.5 * average(neighbours)`; `w[i]` scales the move (brush falloff).
    pub fn relax(&mut self, w: &[f32], pin_boundary: bool) {
        let nb = self.neighbors();
        let bnd = if pin_boundary { self.boundary_verts() } else { vec![false; self.pos.len()] };
        let old = self.pos.clone();
        for i in 0..self.pos.len() {
            if w[i] <= 0.0 || nb[i].is_empty() || bnd[i] {
                continue;
            }
            let mut avg = V3::default();
            for &j in &nb[i] {
                avg += old[j as usize];
            }
            avg = avg * (1.0 / nb[i].len() as f32);
            let target = old[i] * 0.5 + avg * 0.5;
            self.pos[i] = old[i] + (target - old[i]) * w[i].min(1.0);
        }
    }

    /// Each face split into quads: quads to 4, triangles to 3, n-gons to n.
    pub fn subdivide_quads(&mut self) {
        let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
        let mut faces = Vec::new();
        let old = std::mem::take(&mut self.faces);
        let has_col = self.col.len() == self.pos.len();
        let avg = |c: &[[f32; 3]], ids: &[u32]| -> [f32; 3] {
            let k = 1.0 / ids.len() as f32;
            ids.iter().fold([0.0; 3], |a, &i| { let x = c[i as usize]; [a[0] + x[0] * k, a[1] + x[1] * k, a[2] + x[2] * k] })
        };
        for f in &old {
            let c = {
                let mut s = V3::default();
                for &i in f { s += self.pos[i as usize]; }
                self.pos.push(s * (1.0 / f.len() as f32));
                if has_col {
                    let a = avg(&self.col, f);
                    self.col.push(a);
                }
                (self.pos.len() - 1) as u32
            };
            let n = f.len();
            let mut m = Vec::with_capacity(n);
            for k in 0..n {
                let (a, b) = (f[k], f[(k + 1) % n]);
                let key = edge_key(a, b);
                let id = *mid.entry(key).or_insert_with(|| {
                    self.pos.push((self.pos[a as usize] + self.pos[b as usize]) * 0.5);
                    if has_col {
                        let x = avg(&self.col, &[a, b]);
                        self.col.push(x);
                    }
                    (self.pos.len() - 1) as u32
                });
                m.push(id);
            }
            for k in 0..n {
                faces.push(vec![f[k], m[k], c, m[(k + n - 1) % n]]);
            }
        }
        // seams follow the split edges
        let mut seams = HashSet::new();
        for (a, b) in &self.seams {
            if let Some(&m) = mid.get(&(*a, *b)) {
                seams.insert(edge_key(*a, m));
                seams.insert(edge_key(m, *b));
            }
        }
        self.seams = seams;
        self.faces = faces;
        if !has_col {
            self.col.clear();
        }
        self.clear_uv();
        self.refresh();
    }

    /// Triangles split 1 -> 4 at edge midpoints (for adding sculpt detail).
    pub fn subdivide_tris(&mut self) {
        let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
        let old = std::mem::take(&mut self.faces);
        let has_col = self.col.len() == self.pos.len();
        let mut faces = Vec::new();
        for f in &old {
            if f.len() != 3 {
                faces.push(f.clone());
                continue;
            }
            let mut m = [0u32; 3];
            for k in 0..3 {
                let (a, b) = (f[k], f[(k + 1) % 3]);
                m[k] = *mid.entry(edge_key(a, b)).or_insert_with(|| {
                    self.pos.push((self.pos[a as usize] + self.pos[b as usize]) * 0.5);
                    if has_col {
                        let (ca, cb) = (self.col[a as usize], self.col[b as usize]);
                        self.col.push([(ca[0] + cb[0]) * 0.5, (ca[1] + cb[1]) * 0.5, (ca[2] + cb[2]) * 0.5]);
                    }
                    (self.pos.len() - 1) as u32
                });
            }
            faces.push(vec![f[0], m[0], m[2]]);
            faces.push(vec![f[1], m[1], m[0]]);
            faces.push(vec![f[2], m[2], m[1]]);
            faces.push(vec![m[0], m[1], m[2]]);
        }
        self.faces = faces;
        self.clear_uv();
        self.refresh();
    }

    pub fn triangulate(&mut self) {
        let mut faces = Vec::new();
        for f in &self.faces {
            for k in 1..f.len().saturating_sub(1) {
                faces.push(vec![f[0], f[k], f[k + 1]]);
            }
        }
        self.faces = faces;
        self.clear_uv();
        self.refresh();
    }

    /// Merge vertices closer than `dist`. Returns how many were merged.
    pub fn weld(&mut self, dist: f32) -> usize {
        let cell = dist.max(1e-7);
        let mut buckets: HashMap<(i64, i64, i64), Vec<u32>> = HashMap::new();
        let mut remap: Vec<u32> = (0..self.pos.len() as u32).collect();
        let mut merged = 0;
        for i in 0..self.pos.len() {
            let p = self.pos[i];
            let key = ((p.x / cell).floor() as i64, (p.y / cell).floor() as i64, (p.z / cell).floor() as i64);
            let mut found = None;
            'search: for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if let Some(list) = buckets.get(&(key.0 + dx, key.1 + dy, key.2 + dz)) {
                            for &j in list {
                                if (self.pos[j as usize] - p).len() <= dist {
                                    found = Some(j);
                                    break 'search;
                                }
                            }
                        }
                    }
                }
            }
            match found {
                Some(j) => {
                    remap[i] = j;
                    merged += 1;
                }
                None => buckets.entry(key).or_default().push(i as u32),
            }
        }
        if merged == 0 {
            return 0;
        }
        for f in &mut self.faces {
            for i in f.iter_mut() {
                *i = remap[*i as usize];
            }
            f.dedup();
            while f.len() > 1 && f.first() == f.last() {
                f.pop();
            }
        }
        self.seams = self.seams.iter().map(|(a, b)| edge_key(remap[*a as usize], remap[*b as usize])).filter(|(a, b)| a != b).collect();
        self.faces.retain(|f| f.len() >= 3);
        self.clear_uv();
        self.compact();
        merged
    }

    /// Remove faces with repeated corners or (almost) no area. Returns the count removed.
    pub fn remove_degenerate(&mut self) -> usize {
        let (lo, hi) = self.bounds();
        let eps = ((hi - lo).len() * 1e-5).powi(2);
        let mut del = HashSet::new();
        for fi in 0..self.faces.len() {
            let f = &self.faces[fi];
            let uniq: HashSet<_> = f.iter().collect();
            let mut area = 0.0;
            for k in 1..f.len().saturating_sub(1) {
                let (a, b, c) = (self.pos[f[0] as usize], self.pos[f[k] as usize], self.pos[f[k + 1] as usize]);
                area += (b - a).cross(c - a).len() * 0.5;
            }
            if uniq.len() < 3 || uniq.len() != f.len() || area < eps {
                del.insert(fi);
            }
        }
        let n = del.len();
        if n > 0 {
            self.delete_faces(&del);
        }
        n
    }

    /// Close each hole (boundary loop) with a fan around a new centre vertex.
    pub fn fill_holes(&mut self) -> usize {
        // boundary half-edges: directed edges with no twin
        let mut directed = HashSet::new();
        for f in &self.faces {
            for k in 0..f.len() {
                directed.insert((f[k], f[(k + 1) % f.len()]));
            }
        }
        let mut next: HashMap<u32, u32> = HashMap::new();
        for &(a, b) in &directed {
            if !directed.contains(&(b, a)) {
                // the hole runs the other way round
                next.insert(b, a);
            }
        }
        let mut filled = 0;
        let mut seen = HashSet::new();
        let mut starts: Vec<u32> = next.keys().copied().collect();
        starts.sort_unstable();
        for s in starts {
            if seen.contains(&s) {
                continue;
            }
            let mut lp = vec![s];
            seen.insert(s);
            let mut cur = s;
            let mut ok = false;
            for _ in 0..100_000 {
                let Some(&n) = next.get(&cur) else { break };
                if n == s {
                    ok = true;
                    break;
                }
                if !seen.insert(n) {
                    break;
                }
                lp.push(n);
                cur = n;
            }
            if !ok || lp.len() < 3 {
                continue;
            }
            let mut c = V3::default();
            for &i in &lp { c += self.pos[i as usize]; }
            c = c * (1.0 / lp.len() as f32);
            if lp.len() == 3 {
                self.faces.push(lp.clone());
            } else {
                self.pos.push(c);
                if !self.col.is_empty() {
                    let cc = self.col[lp[0] as usize];
                    self.col.push(cc);
                }
                let ci = (self.pos.len() - 1) as u32;
                for k in 0..lp.len() {
                    self.faces.push(vec![lp[k], lp[(k + 1) % lp.len()], ci]);
                }
            }
            filled += 1;
        }
        if filled > 0 {
            self.clear_uv();
            self.refresh();
        }
        filled
    }

    /// Make every face wind the same way as its neighbours, then point the whole shell outwards.
    /// Returns how many faces were flipped.
    pub fn fix_normals(&mut self) -> usize {
        let nf = self.faces.len();
        let mut edge_faces: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (fi, f) in self.faces.iter().enumerate() {
            for k in 0..f.len() {
                edge_faces.entry(edge_key(f[k], f[(k + 1) % f.len()])).or_default().push(fi);
            }
        }
        let has_dir = |f: &Vec<u32>, a: u32, b: u32| (0..f.len()).any(|k| f[k] == a && f[(k + 1) % f.len()] == b);
        let mut visited = vec![false; nf];
        let mut flipped = 0;
        for seed in 0..nf {
            if visited[seed] {
                continue;
            }
            visited[seed] = true;
            let mut shell = vec![seed];
            let mut stack = vec![seed];
            while let Some(fi) = stack.pop() {
                let f = self.faces[fi].clone();
                for k in 0..f.len() {
                    let (a, b) = (f[k], f[(k + 1) % f.len()]);
                    for &g in &edge_faces[&edge_key(a, b)] {
                        if visited[g] {
                            continue;
                        }
                        visited[g] = true;
                        if has_dir(&self.faces[g], a, b) {
                            self.faces[g].reverse();
                            if self.fuv.len() == nf { self.fuv[g].reverse(); }
                            flipped += 1;
                        }
                        shell.push(g);
                        stack.push(g);
                    }
                }
            }
            // signed volume of the shell; negative means it points inwards
            let mut vol = 0.0;
            for &fi in &shell {
                let f = &self.faces[fi];
                for k in 1..f.len().saturating_sub(1) {
                    let (a, b, c) = (self.pos[f[0] as usize], self.pos[f[k] as usize], self.pos[f[k + 1] as usize]);
                    vol += a.dot(b.cross(c));
                }
            }
            if vol < 0.0 {
                for &fi in &shell {
                    self.faces[fi].reverse();
                    if self.fuv.len() == nf { self.fuv[fi].reverse(); }
                }
                flipped += shell.len();
            }
        }
        self.refresh();
        flipped
    }
}

impl Mesh {
    /// Insert an edge loop across the quad ring that crosses edge `e`. Faces at the ring's ends that aren't quads get the new point added
    /// to their outline. Returns the new vertex ids.
    /// Midpoint loop across the quad ring of `e` (see `insert_loop_at`).
    pub fn insert_loop(&mut self, e: (u32, u32)) -> Vec<u32> {
        self.insert_loop_at(e, 0.5)
    }

    /// Where a loop across the quad ring of edge `e` (run from `e.0` to `e.1`) would cut, `t` of
    /// the way along each ring edge measured from `e.0`'s side: the split faces (face -> corner of
    /// its entry edge) and the new point on each ring edge.
    pub fn loop_cut(&self, e: (u32, u32), t: f32) -> (HashMap<usize, usize>, HashMap<(u32, u32), V3>) {
        let mut edge_faces: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (fi, f) in self.faces.iter().enumerate() {
            for k in 0..f.len() {
                edge_faces.entry(edge_key(f[k], f[(k + 1) % f.len()])).or_default().push(fi);
            }
        }
        let mut split: HashMap<usize, usize> = HashMap::new();
        let mut mids: HashMap<(u32, u32), V3> = HashMap::new();
        let Some(start_faces) = edge_faces.get(&edge_key(e.0, e.1)).cloned() else { return (split, mids) };
        let at = |a: u32, b: u32| self.pos[a as usize] + (self.pos[b as usize] - self.pos[a as usize]) * t;
        mids.insert(edge_key(e.0, e.1), at(e.0, e.1));
        for first in start_faces {
            // `cur` keeps its direction: its first point is always on e.0's side of the ring
            let (mut cur, mut f) = (e, first);
            loop {
                let face = &self.faces[f];
                if face.len() != 4 || split.contains_key(&f) {
                    break;
                }
                let key = edge_key(cur.0, cur.1);
                let Some(i) = (0..4).find(|&k| edge_key(face[k], face[(k + 1) % 4]) == key) else { break };
                split.insert(f, i);
                // face[i+3] neighbours face[i], face[i+2] neighbours face[i+1]
                let opp = if face[i] == cur.0 { (face[(i + 3) % 4], face[(i + 2) % 4]) } else { (face[(i + 2) % 4], face[(i + 3) % 4]) };
                let okey = edge_key(opp.0, opp.1);
                if okey == edge_key(e.0, e.1) {
                    break;
                }
                mids.entry(okey).or_insert_with(|| at(opp.0, opp.1));
                match edge_faces[&okey].iter().copied().find(|&g| g != f) {
                    Some(g) => {
                        cur = opp;
                        f = g;
                    }
                    None => break,
                }
            }
        }
        (split, mids)
    }

    /// The segments a loop cut would add (for a hover preview).
    pub fn loop_preview(&self, e: (u32, u32), t: f32) -> Vec<(V3, V3)> {
        let (split, mids) = self.loop_cut(e, t);
        split
            .iter()
            .filter_map(|(&f, &i)| {
                let v = |k: usize| self.faces[f][(i + k) % 4];
                Some((*mids.get(&edge_key(v(0), v(1)))?, *mids.get(&edge_key(v(2), v(3)))?))
            })
            .collect()
    }

    /// Cut a new edge loop across the quad ring of `e`, `t` of the way from `e.0`'s side.
    /// Returns the new points.
    pub fn insert_loop_at(&mut self, e: (u32, u32), t: f32) -> Vec<u32> {
        let (split, mids) = self.loop_cut(e, t);
        if split.is_empty() {
            return Vec::new();
        }
        let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
        for (r, p) in mids {
            self.pos.push(p);
            mid.insert(r, (self.pos.len() - 1) as u32);
        }
        let old = std::mem::take(&mut self.faces);
        for (fi, f) in old.into_iter().enumerate() {
            if let Some(&i) = split.get(&fi) {
                let v = |k: usize| f[(i + k) % 4];
                let m1 = mid[&edge_key(v(0), v(1))];
                let m2 = mid[&edge_key(v(2), v(3))];
                self.faces.push(vec![v(0), m1, m2, v(3)]);
                self.faces.push(vec![m1, v(1), v(2), m2]);
            } else {
                let mut out = Vec::with_capacity(f.len() + 1);
                for k in 0..f.len() {
                    out.push(f[k]);
                    if let Some(&m) = mid.get(&edge_key(f[k], f[(k + 1) % f.len()])) {
                        out.push(m);
                    }
                }
                self.faces.push(out);
            }
        }
        self.seams.retain(|s| !mid.contains_key(s));
        self.clear_uv();
        self.refresh();
        mid.into_values().collect()
    }


    /// Grow a quad out of open edge `e`, pointing away from the face it borders. Returns the two new vertex ids.
    pub fn extend_edge(&mut self, e: (u32, u32)) -> Option<[u32; 2]> {
        let fi = self.faces.iter().position(|f| (0..f.len()).any(|k| edge_key(f[k], f[(k + 1) % f.len()]) == e))?;
        let f = &self.faces[fi];
        let k = (0..f.len()).find(|&k| edge_key(f[k], f[(k + 1) % f.len()]) == e)?;
        let (a, b) = (f[k], f[(k + 1) % f.len()]);
        let (pa, pb) = (self.pos[a as usize], self.pos[b as usize]);
        let out = ((pa + pb) * 0.5 - self.face_center(fi)).norm() * (pb - pa).len();
        self.pos.push(pb + out);
        self.pos.push(pa + out);
        let (nb, na) = ((self.pos.len() - 2) as u32, (self.pos.len() - 1) as u32);
        // the neighbour runs a->b, so the new face runs b->a
        self.faces.push(vec![b, a, na, nb]);
        self.clear_uv();
        self.refresh();
        Some([na, nb])
    }

    /// The edge loop through `e`: keep going straight through vertices with four edges
    /// (the edge that shares no face with the one we came along). Stops at poles and borders.
    pub fn edge_loop(&self, e: (u32, u32)) -> Vec<(u32, u32)> {
        let nb = self.neighbors();
        let mut out = vec![e];
        let mut seen: HashSet<(u32, u32)> = out.iter().copied().collect();
        for (mut a, mut b) in [(e.0, e.1), (e.1, e.0)] {
            loop {
                if nb[b as usize].len() != 4 {
                    break;
                }
                let touching: Vec<&Vec<u32>> = self.faces.iter().filter(|f| f.contains(&a) && f.contains(&b)).collect();
                let cand: Vec<u32> = nb[b as usize].iter().copied().filter(|&c| c != a && !touching.iter().any(|f| f.contains(&c))).collect();
                if cand.len() != 1 {
                    break;
                }
                let k = edge_key(b, cand[0]);
                if !seen.insert(k) {
                    break;
                }
                out.push(k);
                a = b;
                b = cand[0];
            }
        }
        out
    }

    /// Merge vertex `drop` into `keep` ("Merge on Drop"); faces that collapse are removed.
    pub fn merge_verts(&mut self, keep: u32, drop: u32) {
        if keep == drop {
            return;
        }
        for f in &mut self.faces {
            for v in f.iter_mut() {
                if *v == drop {
                    *v = keep;
                }
            }
            f.dedup();
            while f.len() > 1 && f.first() == f.last() {
                f.pop();
            }
        }
        self.faces.retain(|f| f.len() >= 3);
        self.seams = self.seams.iter().map(|&(a, b)| edge_key(if a == drop { keep } else { a }, if b == drop { keep } else { b })).filter(|(a, b)| a != b).collect();
        self.clear_uv();
        self.compact();
    }
}

/// Health report used by the Sculpt tab's "fix" panel.
pub struct Health {
    pub holes_edges: usize,
    pub nonmanifold_edges: usize,
    pub degenerate: usize,
}
pub fn health(m: &Mesh) -> Health {
    let ec = m.edge_counts();
    let (lo, hi) = m.bounds();
    let eps = ((hi - lo).len() * 1e-5).powi(2);
    let degenerate = m
        .tris
        .iter()
        .filter(|t| {
            let (a, b, c) = (m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]);
            (b - a).cross(c - a).len() * 0.5 < eps
        })
        .count();
    Health {
        holes_edges: ec.values().filter(|c| **c == 1).count(),
        nonmanifold_edges: ec.values().filter(|c| **c > 2).count(),
        degenerate,
    }
}

// ---------------------------------------------------------------- triangle helpers

/// Ray/triangle (Möller–Trumbore), two-sided. Returns (t, u, v).
pub fn ray_tri(o: V3, d: V3, a: V3, b: V3, c: V3) -> Option<(f32, f32, f32)> {
    let e1 = b - a;
    let e2 = c - a;
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    Some((t, u, v))
}

/// Closest point on a triangle (Ericson), returned with its barycentric weights for b and c.
pub fn closest_on_tri(p: V3, a: V3, b: V3, c: V3) -> (V3, f32, f32) {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 { return (a, 0.0, 0.0); }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 { return (b, 1.0, 0.0); }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return (a + ab * v, v, 0.0);
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 { return (c, 0.0, 1.0); }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return (a + ac * w, 0.0, w);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (b + (c - b) * w, 1.0 - w, w);
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    (a + ab * v + ac * w, v, w)
}

/// A hit on the target surface.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub t: f32,
    pub p: V3,
    pub tri: u32,
    pub u: f32,
    pub v: f32,
}

/// Uniform grid of triangles over a mesh, for ray casts and closest-point queries.
pub struct TriGrid {
    lo: V3,
    cell: f32,
    n: [i32; 3],
    cells: Vec<Vec<u32>>,
}

impl TriGrid {
    pub fn build(m: &Mesh) -> TriGrid {
        let (lo0, hi0) = m.bounds();
        let ext = (hi0 - lo0).len().max(1e-3);
        let pad = v3(ext, ext, ext) * 0.01;
        let lo = lo0 - pad;
        let hi = hi0 + pad;
        let size = hi - lo;
        let maxe = size.x.max(size.y).max(size.z);
        let div = ((m.tris.len() as f32).cbrt() * 1.5).clamp(4.0, 128.0);
        let cell = maxe / div;
        let n = [
            ((size.x / cell).ceil() as i32).max(1),
            ((size.y / cell).ceil() as i32).max(1),
            ((size.z / cell).ceil() as i32).max(1),
        ];
        let mut cells = vec![Vec::new(); (n[0] * n[1] * n[2]) as usize];
        for (ti, t) in m.tris.iter().enumerate() {
            let (a, b, c) = (m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]);
            let tlo = a.min(b).min(c);
            let thi = a.max(b).max(c);
            let i0 = Self::idx_of(lo, cell, n, tlo);
            let i1 = Self::idx_of(lo, cell, n, thi);
            for z in i0[2]..=i1[2] {
                for y in i0[1]..=i1[1] {
                    for x in i0[0]..=i1[0] {
                        cells[(x + n[0] * (y + n[1] * z)) as usize].push(ti as u32);
                    }
                }
            }
        }
        TriGrid { lo, cell, n, cells }
    }

    fn idx_of(lo: V3, cell: f32, n: [i32; 3], p: V3) -> [i32; 3] {
        let q = (p - lo) * (1.0 / cell);
        [
            (q.x.floor() as i32).clamp(0, n[0] - 1),
            (q.y.floor() as i32).clamp(0, n[1] - 1),
            (q.z.floor() as i32).clamp(0, n[2] - 1),
        ]
    }

    fn cell(&self, x: i32, y: i32, z: i32) -> &[u32] {
        &self.cells[(x + self.n[0] * (y + self.n[1] * z)) as usize]
    }

    /// First hit along `o + d t` with `tmin < t < tmax` (3D DDA through the grid).
    pub fn raycast(&self, m: &Mesh, o: V3, d: V3, tmin: f32, tmax: f32) -> Option<Hit> {
        let hi = self.lo + v3(self.n[0] as f32, self.n[1] as f32, self.n[2] as f32) * self.cell;
        let mut t0 = tmin;
        let mut t1 = tmax;
        for i in 0..3 {
            let (oi, di) = (o.axis(i), d.axis(i));
            if di.abs() < 1e-12 {
                if oi < self.lo.axis(i) || oi > hi.axis(i) {
                    return None;
                }
            } else {
                let mut ta = (self.lo.axis(i) - oi) / di;
                let mut tb = (hi.axis(i) - oi) / di;
                if ta > tb { std::mem::swap(&mut ta, &mut tb); }
                t0 = t0.max(ta);
                t1 = t1.min(tb);
            }
        }
        if t0 > t1 {
            return None;
        }
        let start = o + d * t0;
        let mut c = Self::idx_of(self.lo, self.cell, self.n, start);
        let mut step = [0i32; 3];
        let mut tnext = [f32::INFINITY; 3];
        let mut tdelta = [f32::INFINITY; 3];
        for i in 0..3 {
            let di = d.axis(i);
            if di > 0.0 {
                step[i] = 1;
                let edge = self.lo.axis(i) + (c[i] + 1) as f32 * self.cell;
                tnext[i] = (edge - o.axis(i)) / di;
                tdelta[i] = self.cell / di;
            } else if di < 0.0 {
                step[i] = -1;
                let edge = self.lo.axis(i) + c[i] as f32 * self.cell;
                tnext[i] = (edge - o.axis(i)) / di;
                tdelta[i] = -self.cell / di;
            }
        }
        let mut best: Option<Hit> = None;
        loop {
            for &ti in self.cell(c[0], c[1], c[2]) {
                let t = m.tris[ti as usize];
                if let Some((tt, u, v)) = ray_tri(o, d, m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]) {
                    if tt > tmin && tt < tmax && best.map_or(true, |b| tt < b.t) {
                        best = Some(Hit { t: tt, p: o + d * tt, tri: ti, u, v });
                    }
                }
            }
            let ax = if tnext[0] < tnext[1] { if tnext[0] < tnext[2] { 0 } else { 2 } } else if tnext[1] < tnext[2] { 1 } else { 2 };
            if let Some(b) = best {
                if b.t <= tnext[ax] {
                    return best;
                }
            }
            if tnext[ax] > t1 {
                return best;
            }
            c[ax] += step[ax];
            if c[ax] < 0 || c[ax] >= self.n[ax] {
                return best;
            }
            tnext[ax] += tdelta[ax];
        }
    }

    /// Closest surface point to `p`, searching outwards cell ring by ring.
    pub fn closest(&self, m: &Mesh, p: V3) -> Option<Hit> {
        let c = Self::idx_of(self.lo, self.cell, self.n, p);
        let maxr = self.n[0].max(self.n[1]).max(self.n[2]);
        let mut best: Option<(f32, Hit)> = None;
        for r in 0..=maxr {
            if let Some((d, _)) = best {
                // everything outside ring r-1 is at least (r-1) cells away
                if d < (r as f32 - 1.0).max(0.0) * self.cell {
                    break;
                }
            }
            for z in (c[2] - r).max(0)..=(c[2] + r).min(self.n[2] - 1) {
                for y in (c[1] - r).max(0)..=(c[1] + r).min(self.n[1] - 1) {
                    for x in (c[0] - r).max(0)..=(c[0] + r).min(self.n[0] - 1) {
                        if (x - c[0]).abs() != r && (y - c[1]).abs() != r && (z - c[2]).abs() != r {
                            continue;
                        }
                        for &ti in self.cell(x, y, z) {
                            let t = m.tris[ti as usize];
                            let (q, u, v) = closest_on_tri(p, m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]);
                            let d = (q - p).len();
                            if best.as_ref().map_or(true, |b| d < b.0) {
                                best = Some((d, Hit { t: d, p: q, tri: ti, u, v }));
                            }
                        }
                    }
                }
            }
        }
        best.map(|b| b.1)
    }
}

/// Interpolate a per-vertex value at a hit.
pub fn interp_v3(m: &Mesh, vals: &[V3], h: &Hit) -> V3 {
    let t = m.tris[h.tri as usize];
    vals[t[0] as usize] * (1.0 - h.u - h.v) + vals[t[1] as usize] * h.u + vals[t[2] as usize] * h.v
}

// ---------------------------------------------------------------- built-in shapes

/// Cube-sphere quad cage with `n` x `n` quads per side (unit radius).
pub fn quad_sphere(n: usize) -> Mesh {
    let mut m = Mesh::default();
    let mut index: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let n = n.max(1);
    let key = |p: V3| ((p.x * 1e4).round() as i64, (p.y * 1e4).round() as i64, (p.z * 1e4).round() as i64);
    let dirs = [(0usize, 1usize, 2usize, 1.0f32), (0, 1, 2, -1.0), (1, 2, 0, 1.0), (1, 2, 0, -1.0), (2, 0, 1, 1.0), (2, 0, 1, -1.0)];
    for (ua, va, wa, s) in dirs {
        let mut ids = vec![vec![0u32; n + 1]; n + 1];
        for j in 0..=n {
            for i in 0..=n {
                let mut c = [0f32; 3];
                c[ua] = -1.0 + 2.0 * i as f32 / n as f32;
                c[va] = -1.0 + 2.0 * j as f32 / n as f32;
                c[wa] = s;
                let p = v3(c[0], c[1], c[2]);
                let id = *index.entry(key(p)).or_insert_with(|| {
                    m.pos.push(p.norm());
                    (m.pos.len() - 1) as u32
                });
                ids[j][i] = id;
            }
        }
        for j in 0..n {
            for i in 0..n {
                m.faces.push(vec![ids[j][i], ids[j][i + 1], ids[j + 1][i + 1], ids[j + 1][i]]);
            }
        }
    }
    m.refresh();
    m.fix_normals();
    m
}

/// The built-in sample target: a dense, lumpy, coloured creature-like blob.
pub fn sample_target() -> Mesh {
    let mut m = quad_sphere(36);
    m.triangulate();
    for p in m.pos.iter_mut() {
        let d = *p;
        let mut r = 1.0 + 0.08 * (d.x * 5.0).sin() * (d.y * 4.0).cos() + 0.05 * (d.z * 7.0 + d.y * 3.0).sin();
        let head = v3(0.0, 0.85, 0.25).norm();
        r += 0.35 * (1.0 - (1.0 - d.dot(head)).min(1.0) * 2.5).max(0.0).powi(2);
        for ear in [v3(0.55, 0.8, 0.0).norm(), v3(-0.55, 0.8, 0.0).norm()] {
            r += 0.45 * (1.0 - (1.0 - d.dot(ear)) * 18.0).max(0.0).powi(2);
        }
        *p = v3(d.x * 0.9, d.y * 1.05, d.z * 0.8) * r;
    }
    let (lo, hi) = m.bounds();
    m.col = m
        .pos
        .iter()
        .map(|p| {
            let h = ((p.y - lo.y) / (hi.y - lo.y).max(1e-6)).clamp(0.0, 1.0);
            let stripe = 0.5 + 0.5 * (p.y * 9.0 + (p.x * 3.0).sin()).sin();
            let warm = [0.93, 0.62, 0.42];
            let cream = [0.98, 0.9, 0.76];
            let t = (h * 0.7 + stripe * 0.3).clamp(0.0, 1.0);
            [warm[0] + (cream[0] - warm[0]) * t, warm[1] + (cream[1] - warm[1]) * t, warm[2] + (cream[2] - warm[2]) * t]
        })
        .collect();
    m.refresh();
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_ray_and_closest_hit_sphere() {
        let m = sample_target();
        let g = TriGrid::build(&m);
        let h = g.raycast(&m, v3(0.0, 0.0, 10.0), v3(0.0, 0.0, -1.0), 0.0, 100.0).expect("ray hits");
        assert!(h.p.z > 0.3 && h.p.z < 1.5, "front hit {:?}", h.p);
        let c = g.closest(&m, v3(0.0, 0.0, 5.0)).unwrap();
        assert!((c.p - h.p).len() < 0.2);
    }

    #[test]
    fn fixes_close_holes_and_orient() {
        let mut m = quad_sphere(3);
        assert_eq!(health(&m).holes_edges, 0);
        let mut del = HashSet::new();
        del.insert(0);
        m.delete_faces(&del);
        assert!(health(&m).holes_edges > 0);
        assert_eq!(m.fill_holes(), 1);
        assert_eq!(health(&m).holes_edges, 0);
        m.faces[0].reverse();
        assert!(m.fix_normals() >= 1);
        m.subdivide_quads();
        assert_eq!(m.quad_count(), m.faces.len());
    }

    #[test]
    fn loop_extend_and_merge() {
        let mut m = quad_sphere(2); // 24 quads, ring around the sphere has 8 quads
        let e = edge_key(m.faces[0][0], m.faces[0][1]);
        let added = m.insert_loop(e);
        assert_eq!(added.len(), 8);
        assert_eq!(m.faces.len(), 32);
        assert!(m.faces.iter().all(|f| f.len() == 4));
        assert_eq!(health(&m).holes_edges, 0);

        let mut q = Mesh::default();
        q.pos = vec![v3(0., 0., 0.), v3(1., 0., 0.), v3(1., 1., 0.), v3(0., 1., 0.)];
        q.faces = vec![vec![0, 1, 2, 3]];
        q.refresh();
        let [na, nb] = q.extend_edge((1, 2)).unwrap();
        assert!(q.pos[na as usize].x > 1.5 && q.pos[nb as usize].x > 1.5);
        assert_eq!(health(&q).nonmanifold_edges, 0);
        assert_eq!(q.edge_counts()[&(1, 2)], 2);
        q.merge_verts(1, na);
        // the new quad loses a corner and becomes a triangle
        assert_eq!(q.faces.len(), 2);
        assert_eq!(q.faces[1].len(), 3);
    }

    #[test]
    fn edge_loop_goes_round_the_middle() {
        let m = quad_sphere(4);
        let e = m.edge_counts().into_keys().find(|&(a, b)| m.pos[a as usize].y.abs() < 1e-4 && m.pos[b as usize].y.abs() < 1e-4).unwrap();
        assert_eq!(m.edge_loop(e).len(), 16);
    }

    #[test]
    fn relax_matches_half_blend() {
        let mut m = Mesh::default();
        m.pos = vec![v3(0., 0., 0.), v3(2., 0., 0.), v3(1., 2., 0.), v3(1., 0.5, 1.0)];
        m.faces = vec![vec![0, 1, 3], vec![1, 2, 3], vec![2, 0, 3]];
        m.refresh();
        m.relax(&[1.0; 4], false);
        // vertex 3: neighbour average z = 0, so it moves half way down to z = 0.5
        assert!((m.pos[3].z - 0.5).abs() < 1e-5);
    }
}
