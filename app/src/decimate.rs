//! Quadric-error decimation (Garland & Heckbert) and triangle-pair-to-quad merging.
//! Used for "Decimate" in Sculpt and as the first pass of Auto Retopo: unlike voxel remeshing it
//! keeps thin parts (wings, ears, fingers) because it only ever removes edges.
use crate::geom::*;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};

#[derive(Clone, Copy, Default)]
struct Quad([f64; 10]); // symmetric 4x4: a2 ab ac ad b2 bc bd c2 cd d2

impl Quad {
    fn plane(n: V3, d: f32, w: f64) -> Quad {
        let (a, b, c, d) = (n.x as f64, n.y as f64, n.z as f64, d as f64);
        Quad([a * a * w, a * b * w, a * c * w, a * d * w, b * b * w, b * c * w, b * d * w, c * c * w, c * d * w, d * d * w])
    }
    fn add(&mut self, o: &Quad) {
        for i in 0..10 {
            self.0[i] += o.0[i];
        }
    }
    fn err(&self, p: V3) -> f64 {
        let (x, y, z) = (p.x as f64, p.y as f64, p.z as f64);
        let q = &self.0;
        q[0] * x * x + 2.0 * q[1] * x * y + 2.0 * q[2] * x * z + 2.0 * q[3] * x + q[4] * y * y + 2.0 * q[5] * y * z + 2.0 * q[6] * y + q[7] * z * z + 2.0 * q[8] * z + q[9]
    }
}

struct Entry {
    cost: f64,
    a: u32,
    b: u32,
    stamp: (u32, u32),
}
impl PartialEq for Entry {
    fn eq(&self, o: &Self) -> bool {
        self.cost == o.cost
    }
}
impl Eq for Entry {}
impl PartialOrd for Entry {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Entry {
    fn cmp(&self, o: &Self) -> Ordering {
        o.cost.partial_cmp(&self.cost).unwrap_or(Ordering::Equal) // min-heap
    }
}

/// Reduce `m` (triangulated) to about `target_tris` triangles. Vertex colours are carried.
pub fn decimate(m: &Mesh, target_tris: usize) -> Mesh {
    let mut pos = m.pos.clone();
    let mut col = if m.col.len() == m.pos.len() { m.col.clone() } else { Vec::new() };
    let mut tris: Vec<[u32; 3]> = m.tris.clone();
    let mut alive = vec![true; tris.len()];
    let nv = pos.len();
    let mut vt: Vec<Vec<u32>> = vec![Vec::new(); nv];
    for (t, tri) in tris.iter().enumerate() {
        for &v in tri {
            vt[v as usize].push(t as u32);
        }
    }
    let mut q = vec![Quad::default(); nv];
    let (lo, hi) = m.bounds();
    let scale = (hi - lo).len().max(1e-6);
    for tri in &tris {
        let (a, b, c) = (pos[tri[0] as usize], pos[tri[1] as usize], pos[tri[2] as usize]);
        let n = (b - a).cross(c - a);
        let area = n.len() as f64;
        if area < 1e-20 {
            continue;
        }
        let n = n.norm();
        let pq = Quad::plane(n, -n.dot(a), area);
        for &v in tri {
            q[v as usize].add(&pq);
        }
    }
    // keep open borders in place: a steep plane through each border edge
    let mut ecount: HashMap<(u32, u32), (u32, u32)> = HashMap::new();
    for (t, tri) in tris.iter().enumerate() {
        for k in 0..3 {
            let e = edge_key(tri[k], tri[(k + 1) % 3]);
            let ent = ecount.entry(e).or_insert((0, t as u32));
            ent.0 += 1;
        }
    }
    for (&(a, b), &(c, t)) in &ecount {
        if c == 1 {
            let tri = tris[t as usize];
            let (pa, pb) = (pos[a as usize], pos[b as usize]);
            let fnrm = (pos[tri[1] as usize] - pos[tri[0] as usize]).cross(pos[tri[2] as usize] - pos[tri[0] as usize]).norm();
            let n = (pb - pa).cross(fnrm).norm();
            let w = ((pb - pa).len() as f64).powi(2) * 1000.0 / (scale as f64);
            let pq = Quad::plane(n, -n.dot(pa), w.max(1e-6));
            q[a as usize].add(&pq);
            q[b as usize].add(&pq);
        }
    }
    let mut stamp = vec![0u32; nv];
    let mut heap = BinaryHeap::new();
    let best = |q: &[Quad], pos: &[V3], a: u32, b: u32| -> (f64, V3) {
        let mut qq = q[a as usize];
        qq.add(&q[b as usize]);
        let (pa, pb) = (pos[a as usize], pos[b as usize]);
        [pa, pb, (pa + pb) * 0.5].into_iter().map(|p| (qq.err(p), p)).min_by(|x, y| x.0.partial_cmp(&y.0).unwrap()).unwrap()
    };
    for &(a, b) in ecount.keys() {
        let (c, _) = best(&q, &pos, a, b);
        heap.push(Entry { cost: c, a, b, stamp: (0, 0) });
    }
    let mut live = tris.len();
    let mut remap: Vec<u32> = (0..nv as u32).collect();
    while live > target_tris {
        let Some(e) = heap.pop() else { break };
        let (a, b) = (e.a, e.b);
        if remap[a as usize] != a || remap[b as usize] != b || (stamp[a as usize], stamp[b as usize]) != e.stamp {
            continue;
        }
        let (_, p) = best(&q, &pos, a, b);
        // reject collapses that fold a neighbouring triangle over
        let mut ok = true;
        for &v in &[a, b] {
            for &t in &vt[v as usize] {
                if !alive[t as usize] {
                    continue;
                }
                let tri = tris[t as usize];
                if tri.contains(&a) && tri.contains(&b) {
                    continue;
                }
                let old_n = (pos[tri[1] as usize] - pos[tri[0] as usize]).cross(pos[tri[2] as usize] - pos[tri[0] as usize]);
                let np: Vec<V3> = tri.iter().map(|&x| if x == a || x == b { p } else { pos[x as usize] }).collect();
                let new_n = (np[1] - np[0]).cross(np[2] - np[0]);
                if old_n.norm().dot(new_n.norm()) < 0.25 || new_n.len() < 1e-12 {
                    ok = false;
                    break;
                }
            }
            if !ok {
                break;
            }
        }
        if !ok {
            continue;
        }
        // collapse b into a
        pos[a as usize] = p;
        if !col.is_empty() {
            let (ca, cb) = (col[a as usize], col[b as usize]);
            col[a as usize] = [(ca[0] + cb[0]) * 0.5, (ca[1] + cb[1]) * 0.5, (ca[2] + cb[2]) * 0.5];
        }
        let qb = q[b as usize];
        q[a as usize].add(&qb);
        remap[b as usize] = a;
        let moved = std::mem::take(&mut vt[b as usize]);
        for t in moved {
            if !alive[t as usize] {
                continue;
            }
            let tri = &mut tris[t as usize];
            for x in tri.iter_mut() {
                if *x == b {
                    *x = a;
                }
            }
            if tri[0] == tri[1] || tri[1] == tri[2] || tri[0] == tri[2] {
                alive[t as usize] = false;
                live -= 1;
            } else {
                vt[a as usize].push(t);
            }
        }
        vt[a as usize].retain(|&t| alive[t as usize]);
        vt[a as usize].dedup();
        stamp[a as usize] += 1;
        // fresh costs for the edges around a
        let ring: HashSet<u32> = vt[a as usize].iter().flat_map(|&t| tris[t as usize]).filter(|&x| x != a).collect();
        for n in ring {
            let (c, _) = best(&q, &pos, a, n);
            heap.push(Entry { cost: c, a: a.min(n), b: a.max(n), stamp: if a < n { (stamp[a as usize], stamp[n as usize]) } else { (stamp[n as usize], stamp[a as usize]) } });
        }
    }
    let mut out = Mesh { pos, col, ..Default::default() };
    out.faces = tris.iter().zip(&alive).filter(|(_, a)| **a).map(|(t, _)| t.to_vec()).collect();
    out.compact();
    out
}

/// Join triangle pairs into quads where the result is close to a rectangle.
pub fn quadify(m: &mut Mesh) -> usize {
    let tri_faces: Vec<usize> = (0..m.faces.len()).filter(|&f| m.faces[f].len() == 3).collect();
    let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for &f in &tri_faces {
        let t = &m.faces[f];
        for k in 0..3 {
            by_edge.entry(edge_key(t[k], t[(k + 1) % 3])).or_default().push(f);
        }
    }
    let mut cands: Vec<(f32, usize, usize, Vec<u32>)> = Vec::new();
    for (e, fs) in &by_edge {
        if fs.len() != 2 {
            continue;
        }
        let (f1, f2) = (fs[0], fs[1]);
        let t1 = &m.faces[f1];
        let t2 = &m.faces[f2];
        let o1 = *t1.iter().find(|&&v| v != e.0 && v != e.1).unwrap();
        let o2 = *t2.iter().find(|&&v| v != e.0 && v != e.1).unwrap();
        // quad in t1's winding: start at o1, go round t1 inserting o2 opposite
        let k = t1.iter().position(|&v| v == o1).unwrap();
        let quad = vec![o1, t1[(k + 1) % 3], o2, t1[(k + 2) % 3]];
        let p: Vec<V3> = quad.iter().map(|&v| m.pos[v as usize]).collect();
        // squareness: corner angles near 90 degrees, and the two halves nearly coplanar
        let mut bad = 0.0;
        for i in 0..4 {
            let a = (p[(i + 3) % 4] - p[i]).norm();
            let b = (p[(i + 1) % 4] - p[i]).norm();
            bad += a.dot(b).abs();
        }
        let n1 = m.face_normal(f1);
        let n2 = m.face_normal(f2);
        bad += (1.0 - n1.dot(n2)) * 4.0;
        if bad < 1.6 {
            cands.push((bad, f1, f2, quad));
        }
    }
    cands.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let mut used = HashSet::new();
    let mut new_faces = Vec::new();
    for (_, f1, f2, quad) in cands {
        if used.contains(&f1) || used.contains(&f2) {
            continue;
        }
        used.insert(f1);
        used.insert(f2);
        new_faces.push(quad);
    }
    let n = new_faces.len();
    let mut faces: Vec<Vec<u32>> = (0..m.faces.len()).filter(|f| !used.contains(f)).map(|f| m.faces[f].clone()).collect();
    faces.extend(new_faces);
    m.faces = faces;
    m.clear_uv();
    m.refresh();
    n
}

/// Auto retopology, all quads: decimate to about a third of `faces` triangles, pair triangles
/// into quads, split every face into quads once (triangles give 3, quads 4), then even the
/// points out while keeping them on the original surface.
pub fn auto_retopo(target: &Mesh, grid: &TriGrid, faces: usize) -> Mesh {
    let mut m = decimate(target, (faces / 3).max(8));
    m.col.clear();
    quadify(&mut m);
    m.subdivide_quads();
    let w = vec![0.6; m.pos.len()];
    for _ in 0..4 {
        m.relax(&w, true);
        for p in m.pos.iter_mut() {
            if let Some(h) = grid.closest(target, *p) {
                *p = h.p;
            }
        }
    }
    m.refresh();
    m.fix_normals();
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimate_keeps_the_shape_and_hits_the_budget() {
        let mut s = quad_sphere(16);
        s.triangulate();
        let d = decimate(&s, 300);
        assert!(d.tris.len() <= 320 && d.tris.len() > 150, "{} tris", d.tris.len());
        assert!(d.pos.iter().all(|p| (p.len() - 1.0).abs() < 0.08));
        assert_eq!(health(&d).holes_edges, 0, "still closed");
    }

    #[test]
    fn quadify_pairs_a_split_square() {
        let mut m = Mesh { pos: vec![v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(1.0, 0.0, -1.0), v3(0.0, 0.0, -1.0)], faces: vec![vec![0, 1, 2], vec![0, 2, 3]], ..Default::default() };
        m.refresh();
        assert_eq!(quadify(&mut m), 1);
        assert_eq!(m.faces.len(), 1);
        assert_eq!(m.faces[0].len(), 4);
    }
}
