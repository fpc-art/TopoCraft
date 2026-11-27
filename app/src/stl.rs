//! STL import (binary and text) and binary STL export, for 3D printing and other tools.
use crate::geom::*;

pub fn parse(d: &[u8]) -> Result<Mesh, String> {
    let mut m = Mesh::default();
    let text = d.starts_with(b"solid") && d.windows(5).take(2000).any(|w| w == b"facet");
    if text {
        let s = String::from_utf8_lossy(d);
        let mut tri = Vec::new();
        for line in s.lines() {
            let mut it = line.split_whitespace();
            if it.next() == Some("vertex") {
                let v: Vec<f32> = it.filter_map(|x| x.parse().ok()).collect();
                if v.len() == 3 {
                    tri.push(v3(v[0], v[1], v[2]));
                }
                if tri.len() == 3 {
                    let b = m.pos.len() as u32;
                    m.pos.extend(tri.drain(..));
                    m.faces.push(vec![b, b + 1, b + 2]);
                }
            }
        }
    } else {
        if d.len() < 84 {
            return Err("STL file is too short".into());
        }
        let n = u32::from_le_bytes(d[80..84].try_into().unwrap()) as usize;
        if d.len() < 84 + n * 50 {
            return Err("STL file is cut short".into());
        }
        for i in 0..n {
            let o = 84 + i * 50 + 12;
            let f = |k: usize| f32::from_le_bytes(d[o + k * 4..o + k * 4 + 4].try_into().unwrap());
            let b = m.pos.len() as u32;
            for c in 0..3 {
                m.pos.push(v3(f(c * 3), f(c * 3 + 1), f(c * 3 + 2)));
            }
            m.faces.push(vec![b, b + 1, b + 2]);
        }
    }
    if m.faces.is_empty() {
        return Err("No triangles in the STL file".into());
    }
    m.refresh();
    // STL repeats every corner: join them
    let (lo, hi) = m.bounds();
    m.weld((hi - lo).len() * 1e-6);
    Ok(m)
}

/// Binary STL of `m`'s triangles, mapped back with `(p / scale) + offset`.
pub fn write(m: &Mesh, offset: V3, scale: f32) -> Vec<u8> {
    let mut out = vec![0u8; 80];
    out[..21].copy_from_slice(b"TopoCraft binary STL ");
    out.extend_from_slice(&(m.tris.len() as u32).to_le_bytes());
    let back = |p: V3| p * (1.0 / scale) + offset;
    for t in &m.tris {
        let (a, b, c) = (back(m.pos[t[0] as usize]), back(m.pos[t[1] as usize]), back(m.pos[t[2] as usize]));
        let n = (b - a).cross(c - a).norm();
        for v in [n, a, b, c] {
            for x in [v.x, v.y, v.z] {
                out.extend_from_slice(&x.to_le_bytes());
            }
        }
        out.extend_from_slice(&[0, 0]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_round_trip_rewelds_corners() {
        let mut s = quad_sphere(3);
        s.triangulate();
        let back = parse(&write(&s, V3::default(), 1.0)).unwrap();
        assert_eq!(back.tris.len(), s.tris.len());
        assert_eq!(back.pos.len(), s.pos.len(), "shared corners are joined again");
        let txt = b"solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n";
        assert_eq!(parse(txt).unwrap().faces.len(), 1);
    }
}
