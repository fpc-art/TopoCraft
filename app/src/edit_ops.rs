//! Polygon editing on any `Mesh`: vertex/edge/face selection and the modelling operations
//! (delete, merge, dissolve, extrude, inset, fill, bridge, flip). Topology changes drop UVs.
use crate::geom::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Elem {
    Vertex,
    Edge,
    Face,
}

#[derive(Clone, Default)]
pub struct Selection {
    pub verts: HashSet<u32>,
    pub edges: HashSet<(u32, u32)>,
    pub faces: HashSet<usize>,
}

impl Selection {
    pub fn clear(&mut self) {
        self.verts.clear();
        self.edges.clear();
        self.faces.clear();
    }
    pub fn len(&self, mode: Elem) -> usize {
        match mode {
            Elem::Vertex => self.verts.len(),
            Elem::Edge => self.edges.len(),
            Elem::Face => self.faces.len(),
        }
    }
    /// Every vertex the selection touches.
    pub fn touched_verts(&self, m: &Mesh, mode: Elem) -> HashSet<u32> {
        match mode {
            Elem::Vertex => self.verts.clone(),
            Elem::Edge => self.edges.iter().flat_map(|e| [e.0, e.1]).collect(),
            Elem::Face => self.faces.iter().filter(|&&f| f < m.faces.len()).flat_map(|&f| m.faces[f].iter().copied()).collect(),
        }
    }
    /// Faces fully covered by the selection.
    pub fn covered_faces(&self, m: &Mesh, mode: Elem) -> HashSet<usize> {
        match mode {
            Elem::Face => self.faces.iter().copied().filter(|&f| f < m.faces.len()).collect(),
            Elem::Vertex => (0..m.faces.len()).filter(|&f| m.faces[f].iter().all(|v| self.verts.contains(v))).collect(),
            Elem::Edge => (0..m.faces.len()).filter(|&f| face_edges(&m.faces[f]).all(|e| self.edges.contains(&e))).collect(),
        }
    }
    /// Drop anything that no longer exists in `m`.
    pub fn validate(&mut self, m: &Mesh) {
        let n = m.pos.len() as u32;
        self.verts.retain(|&v| v < n);
        self.edges.retain(|e| e.1 < n);
        self.faces.retain(|&f| f < m.faces.len());
    }
}

pub fn face_edges(f: &[u32]) -> impl Iterator<Item = (u32, u32)> + '_ {
    (0..f.len()).map(move |k| edge_key(f[k], f[(k + 1) % f.len()]))
}

fn finish(m: &mut Mesh) {
    m.clear_uv();
    m.compact();
}

/// Delete faces touched (vertex/edge mode) or selected (face mode).
pub fn delete(m: &mut Mesh, sel: &Selection, mode: Elem) -> usize {
    let del: HashSet<usize> = match mode {
        Elem::Face => sel.faces.clone(),
        Elem::Vertex => (0..m.faces.len()).filter(|&f| m.faces[f].iter().any(|v| sel.verts.contains(v))).collect(),
        Elem::Edge => (0..m.faces.len()).filter(|&f| face_edges(&m.faces[f]).any(|e| sel.edges.contains(&e))).collect(),
    };
    let n = del.len();
    m.delete_faces(&del);
    m.clear_uv();
    n
}

/// Collapse `verts` into one point at their centre.
pub fn merge_center(m: &mut Mesh, verts: &HashSet<u32>) -> bool {
    if verts.len() < 2 {
        return false;
    }
    let keep = *verts.iter().min().unwrap();
    let c = verts.iter().fold(V3::default(), |a, &v| a + m.pos[v as usize]) * (1.0 / verts.len() as f32);
    m.pos[keep as usize] = c;
    for f in m.faces.iter_mut() {
        for v in f.iter_mut() {
            if verts.contains(v) {
                *v = keep;
            }
        }
        f.dedup();
        while f.len() > 1 && f.first() == f.last() {
            f.pop();
        }
    }
    m.faces.retain(|f| f.len() >= 3);
    finish(m);
    true
}

/// Remove edges shared by two faces, joining the faces into one polygon.
pub fn dissolve_edges(m: &mut Mesh, edges: &HashSet<(u32, u32)>) -> usize {
    let mut done = 0;
    for &(a, b) in edges {
        let users: Vec<usize> = (0..m.faces.len()).filter(|&f| face_edges(&m.faces[f]).any(|e| e == (a, b))).collect();
        if users.len() != 2 {
            continue;
        }
        let (f1, f2) = (m.faces[users[0]].clone(), m.faces[users[1]].clone());
        // f1 runs x -> y along the edge; rotate it to start at y, f2 (which runs y -> x) to start at x
        let k = (0..f1.len()).find(|&k| edge_key(f1[k], f1[(k + 1) % f1.len()]) == (a, b)).unwrap();
        let (x, y) = (f1[k], f1[(k + 1) % f1.len()]);
        let rot = |f: &[u32], start: u32| -> Vec<u32> {
            let s = f.iter().position(|&v| v == start).unwrap();
            f[s..].iter().chain(&f[..s]).copied().collect()
        };
        let r1 = rot(&f1, y);
        let r2 = rot(&f2, x);
        if r2.last() != Some(&y) {
            continue; // inconsistent winding, leave it
        }
        let mut merged = r1;
        merged.extend_from_slice(&r2[1..r2.len() - 1]);
        let (lo, hi) = (users[0].min(users[1]), users[0].max(users[1]));
        m.faces.remove(hi);
        m.faces[lo] = merged;
        done += 1;
    }
    finish(m);
    done
}

fn region_normal(m: &Mesh, faces: &HashSet<usize>) -> HashMap<u32, V3> {
    let mut n: HashMap<u32, V3> = HashMap::new();
    for &f in faces {
        let fnrm = m.face_normal(f);
        for &v in &m.faces[f] {
            *n.entry(v).or_default() += fnrm;
        }
    }
    n.into_iter().map(|(k, v)| (k, v.norm())).collect()
}

/// Extrude a region of faces `dist` along its normals. Returns the moved (top) faces.
pub fn extrude(m: &mut Mesh, faces: &HashSet<usize>, dist: f32) -> HashSet<usize> {
    if faces.is_empty() {
        return HashSet::new();
    }
    let normals = region_normal(m, faces);
    let mut count: HashMap<(u32, u32), u32> = HashMap::new();
    for &f in faces {
        for e in face_edges(&m.faces[f]) {
            *count.entry(e).or_default() += 1;
        }
    }
    let mut twin: HashMap<u32, u32> = HashMap::new();
    for (&v, n) in &normals {
        m.pos.push(m.pos[v as usize] + *n * dist);
        twin.insert(v, (m.pos.len() - 1) as u32);
    }
    let mut sides = Vec::new();
    for &f in faces {
        let old = m.faces[f].clone();
        for k in 0..old.len() {
            let (a, b) = (old[k], old[(k + 1) % old.len()]);
            if count[&edge_key(a, b)] == 1 {
                sides.push(vec![a, b, twin[&b], twin[&a]]);
            }
        }
        m.faces[f] = old.iter().map(|v| twin[v]).collect();
    }
    m.faces.extend(sides);
    finish(m); // inner vertices of the region are left unused
    faces.clone()
}

/// Inset each face on its own; `amount` 0..1 of the way to its centre. Returns the inner faces.
pub fn inset(m: &mut Mesh, faces: &HashSet<usize>, amount: f32) -> HashSet<usize> {
    let mut inner = HashSet::new();
    let mut ring = Vec::new();
    for &f in faces {
        let old = m.faces[f].clone();
        let c = m.face_center(f);
        let ids: Vec<u32> = old
            .iter()
            .map(|&v| {
                let p = m.pos[v as usize];
                m.pos.push(p + (c - p) * amount.clamp(0.01, 0.95));
                (m.pos.len() - 1) as u32
            })
            .collect();
        for k in 0..old.len() {
            let k1 = (k + 1) % old.len();
            ring.push(vec![old[k], old[k1], ids[k1], ids[k]]);
        }
        m.faces[f] = ids;
        inner.insert(f);
    }
    m.faces.extend(ring);
    m.clear_uv();
    m.refresh();
    inner
}

/// Make one face through `verts`, ordered around their centre and wound to match the surface.
pub fn fill(m: &mut Mesh, verts: &HashSet<u32>) -> bool {
    if verts.len() < 3 {
        return false;
    }
    let vs: Vec<u32> = verts.iter().copied().collect();
    let c = vs.iter().fold(V3::default(), |a, &v| a + m.pos[v as usize]) * (1.0 / vs.len() as f32);
    let mut n = vs.iter().fold(V3::default(), |a, &v| a + m.vnorm.get(v as usize).copied().unwrap_or_default());
    if n.len() < 1e-6 {
        // loose points: use the plane through them
        n = (m.pos[vs[1] as usize] - m.pos[vs[0] as usize]).cross(m.pos[vs[2] as usize] - m.pos[vs[0] as usize]);
    }
    let n = n.norm();
    let helper = if n.y.abs() < 0.9 { v3(0.0, 1.0, 0.0) } else { v3(1.0, 0.0, 0.0) };
    let tu = helper.cross(n).norm();
    let tv = n.cross(tu);
    let mut face = vs;
    face.sort_by(|&a, &b| {
        let ang = |i: u32| {
            let d = m.pos[i as usize] - c;
            d.dot(tv).atan2(d.dot(tu))
        };
        ang(a).partial_cmp(&ang(b)).unwrap()
    });
    m.faces.push(face);
    m.clear_uv();
    m.refresh();
    let fi = m.faces.len() - 1;
    if m.face_normal(fi).dot(n) < 0.0 {
        m.faces[fi].reverse();
        m.refresh();
    }
    true
}

/// A quad between two edges.
pub fn bridge(m: &mut Mesh, e1: (u32, u32), e2: (u32, u32)) -> bool {
    let p = |v: u32| m.pos[v as usize];
    let (a1, b1) = e1;
    let (mut a2, mut b2) = e2;
    if (p(a1) - p(a2)).len() + (p(b1) - p(b2)).len() > (p(a1) - p(b2)).len() + (p(b1) - p(a2)).len() {
        std::mem::swap(&mut a2, &mut b2);
    }
    let set: HashSet<u32> = [a1, b1, a2, b2].into_iter().collect();
    if set.len() < 3 {
        return false;
    }
    let mut f = vec![a1, b1, b2, a2];
    f.dedup();
    m.faces.push(f);
    m.clear_uv();
    m.refresh();
    let fi = m.faces.len() - 1;
    let nrm = m.faces[fi].iter().fold(V3::default(), |a, &v| a + m.vnorm[v as usize]);
    // match the neighbours: a shared edge must run the other way in this face
    let open: HashSet<(u32, u32)> = m.faces[..fi].iter().flat_map(|f| (0..f.len()).map(move |k| (f[k], f[(k + 1) % f.len()]))).collect();
    let ours: Vec<(u32, u32)> = (0..m.faces[fi].len()).map(|k| (m.faces[fi][k], m.faces[fi][(k + 1) % m.faces[fi].len()])).collect();
    if ours.iter().any(|e| open.contains(e)) || (ours.iter().all(|&(a, b)| !open.contains(&(b, a))) && m.face_normal(fi).dot(nrm) < 0.0) {
        m.faces[fi].reverse();
    }
    m.refresh();
    true
}

/// Knife: split each hit edge at its point, then split every face the cut crosses in two.
/// `hits` are (edge, new point, position along the cut). Returns how many faces were split.
pub fn knife_cut(m: &mut Mesh, hits: &[((u32, u32), V3, f32)]) -> usize {
    let mut new_of: HashMap<(u32, u32), u32> = HashMap::new();
    let mut order: HashMap<u32, f32> = HashMap::new();
    for &(e, p, u) in hits {
        if !new_of.contains_key(&e) {
            m.pos.push(p);
            let v = (m.pos.len() - 1) as u32;
            new_of.insert(e, v);
            order.insert(v, u);
        }
    }
    for f in m.faces.iter_mut() {
        let mut out = Vec::with_capacity(f.len() + 2);
        for k in 0..f.len() {
            out.push(f[k]);
            if let Some(&v) = new_of.get(&edge_key(f[k], f[(k + 1) % f.len()])) {
                out.push(v);
            }
        }
        *f = out;
    }
    let mut todo = std::mem::take(&mut m.faces);
    let mut done = Vec::new();
    let mut cuts = 0;
    while let Some(f) = todo.pop() {
        let mut on: Vec<usize> = (0..f.len()).filter(|&k| order.contains_key(&f[k])).collect();
        on.sort_by(|&a, &b| order[&f[a]].partial_cmp(&order[&f[b]]).unwrap());
        // consecutive cut points (along the knife) that are not already joined by an edge
        let pair = on.windows(2).map(|w| (w[0].min(w[1]), w[0].max(w[1]))).find(|&(i, j)| j - i > 1 && !(i == 0 && j == f.len() - 1));
        match pair {
            Some((i, j)) => {
                let mut b: Vec<u32> = f[j..].to_vec();
                b.extend_from_slice(&f[..=i]);
                todo.push(f[i..=j].to_vec());
                todo.push(b);
                cuts += 1;
            }
            None => done.push(f),
        }
    }
    m.faces = done;
    m.seams.retain(|s| !new_of.contains_key(s));
    m.clear_uv();
    m.refresh();
    cuts
}

/// Open border loops, each ordered so an existing face runs `l[i] -> l[i + 1]`.
pub fn border_loops(m: &Mesh) -> Vec<Vec<u32>> {
    let counts = m.edge_counts();
    let mut next: HashMap<u32, u32> = HashMap::new();
    for f in &m.faces {
        for k in 0..f.len() {
            let (a, b) = (f[k], f[(k + 1) % f.len()]);
            if counts.get(&edge_key(a, b)) == Some(&1) {
                next.insert(a, b);
            }
        }
    }
    let mut seen = HashSet::new();
    let mut loops = Vec::new();
    for &s in next.keys() {
        if seen.contains(&s) {
            continue;
        }
        let mut l = vec![s];
        seen.insert(s);
        let mut v = s;
        while let Some(&n) = next.get(&v) {
            if n == s || seen.contains(&n) || l.len() > next.len() {
                break;
            }
            l.push(n);
            seen.insert(n);
            v = n;
        }
        if l.len() >= 3 && next.get(l.last().unwrap()) == Some(&s) {
            loops.push(l);
        }
    }
    loops
}

/// Close a border loop with quads: a ring of quads just inside the border, then a star of
/// quads to the centre (a triangle where the count is odd). `place` puts new points on the
/// surface. Returns the new points.
pub fn patch_fill(m: &mut Mesh, l: &[u32], place: &dyn Fn(V3) -> V3) -> Vec<u32> {
    let n = l.len();
    let mut new = Vec::new();
    if n == 3 || n == 4 {
        m.faces.push(l.iter().rev().copied().collect());
        m.clear_uv();
        m.refresh();
        return new;
    }
    let c = l.iter().fold(V3::default(), |a, &v| a + m.pos[v as usize]) * (1.0 / n as f32);
    let inner: Vec<u32> = l
        .iter()
        .map(|&v| {
            m.pos.push(place(c + (m.pos[v as usize] - c) * 0.55));
            new.push((m.pos.len() - 1) as u32);
            (m.pos.len() - 1) as u32
        })
        .collect();
    m.pos.push(place(c));
    let ci = (m.pos.len() - 1) as u32;
    new.push(ci);
    for i in 0..n {
        let j = (i + 1) % n;
        m.faces.push(vec![l[j], l[i], inner[i], inner[j]]);
    }
    let mut i = 0;
    while i + 2 <= n {
        let (a, b, d) = (inner[i], inner[(i + 1) % n], inner[(i + 2) % n]);
        if i + 2 == n {
            m.faces.push(vec![ci, inner[0], b, a]);
        } else {
            m.faces.push(vec![ci, d, b, a]);
        }
        i += 2;
    }
    if n % 2 == 1 {
        m.faces.push(vec![ci, inner[0], inner[n - 1]]);
    }
    m.clear_uv();
    m.refresh();
    new
}

pub fn flip(m: &mut Mesh, faces: &HashSet<usize>) {
    for &f in faces {
        m.faces[f].reverse();
        if m.has_uv() {
            m.fuv[f].reverse();
        }
    }
    m.refresh();
}

/// Add every element touching the selection.
pub fn grow(m: &Mesh, sel: &mut Selection, mode: Elem) {
    let touched = sel.touched_verts(m, mode);
    for (fi, f) in m.faces.iter().enumerate() {
        if f.iter().any(|v| touched.contains(v)) {
            match mode {
                Elem::Vertex => sel.verts.extend(f.iter().copied()),
                Elem::Edge => sel.edges.extend(face_edges(f)),
                Elem::Face => {
                    sel.faces.insert(fi);
                }
            }
        }
    }
}

pub fn select_all(m: &Mesh, sel: &mut Selection, mode: Elem) {
    match mode {
        Elem::Vertex => sel.verts = (0..m.pos.len() as u32).collect(),
        Elem::Edge => sel.edges = m.edge_counts().into_keys().collect(),
        Elem::Face => sel.faces = (0..m.faces.len()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane() -> Mesh {
        crate::sculpt::grid_surface(2, 2, false, false, |u, v| v3(u, 0.0, -v))
    }

    #[test]
    fn extrude_adds_side_quads_and_stays_manifold() {
        let mut m = crate::sculpt::primitive(crate::sculpt::Primitive::Cube, 2);
        let top: HashSet<usize> = (0..m.faces.len()).filter(|&f| m.face_normal(f).y > 0.9).collect();
        let n = m.faces.len();
        extrude(&mut m, &top, 0.3);
        assert_eq!(m.faces.len(), n + 4 * 2, "a 2x2 top region has 8 border edges");
        let h = health(&m);
        assert_eq!((h.holes_edges, h.nonmanifold_edges), (0, 0));
    }

    #[test]
    fn patch_fill_closes_a_hole_with_quads() {
        let mut m = crate::sculpt::primitive(crate::sculpt::Primitive::Cube, 2);
        let top: HashSet<usize> = (0..m.faces.len()).filter(|&f| m.face_normal(f).y > 0.9).collect();
        m.delete_faces(&top);
        let loops = border_loops(&m);
        assert_eq!(loops.len(), 1);
        assert_eq!(loops[0].len(), 8);
        patch_fill(&mut m, &loops[0].clone(), &|p| p);
        let h = health(&m);
        assert_eq!((h.holes_edges, h.nonmanifold_edges), (0, 0));
        assert!(m.faces.iter().all(|f| f.len() == 4), "an even border fills with quads only");
    }

    #[test]
    fn knife_splits_the_faces_it_crosses() {
        let mut m = plane();
        // cut across the first row of quads, crossing the three edges that run along -z
        let hits: Vec<((u32, u32), V3, f32)> = [(0u32, 3u32), (1, 4), (2, 5)]
            .iter()
            .enumerate()
            .map(|(k, &(a, b))| (edge_key(a, b), (m.pos[a as usize] + m.pos[b as usize]) * 0.5, k as f32))
            .collect();
        assert_eq!(knife_cut(&mut m, &hits), 2);
        assert_eq!(m.faces.len(), 6);
        assert!(m.faces.iter().all(|f| f.len() == 4), "each quad splits into two quads");
        let h = health(&m);
        assert_eq!(h.nonmanifold_edges, 0);
    }

    #[test]
    fn loop_at_quarter_sits_nearer_the_start_side() {
        let mut m = plane();
        let e = (0u32, 1u32); // runs along +x on the first row
        let new = m.insert_loop_at(e, 0.25);
        assert_eq!(new.len(), 3);
        assert!(new.iter().all(|&v| (m.pos[v as usize].x - 0.125).abs() < 1e-5), "every cut point a quarter along its edge from the start side");
        assert_eq!(m.faces.len(), 6);
    }

    #[test]
    fn inset_dissolve_merge_fill() {
        let mut m = plane();
        let f: HashSet<usize> = [0].into_iter().collect();
        inset(&mut m, &f, 0.3);
        assert_eq!(m.faces.len(), 4 + 4);
        let mut m = plane();
        let shared = edge_key(1, 4);
        assert_eq!(dissolve_edges(&mut m, &[shared].into_iter().collect()), 1);
        assert_eq!(m.faces.len(), 3);
        assert!(m.faces.iter().any(|f| f.len() == 6));
        let mut m = plane();
        merge_center(&mut m, &[0u32, 1].into_iter().collect());
        assert_eq!(m.faces.len(), 4, "the corner quad becomes a triangle");
        let mut m = Mesh { pos: vec![v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(1.0, 0.0, -1.0), v3(0.0, 0.0, -1.0)], ..Default::default() };
        m.refresh();
        assert!(fill(&mut m, &[0u32, 1, 2, 3].into_iter().collect()));
        assert_eq!(m.faces[0].len(), 4);
    }
}
