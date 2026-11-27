//! Wavefront OBJ read/write (positions, optional vertex colours, UVs, polygon faces).
use crate::geom::*;

pub fn parse(text: &str) -> Result<Mesh, String> {
    let mut m = Mesh::default();
    let mut vt: Vec<[f32; 2]> = Vec::new();
    let mut cols: Vec<[f32; 3]> = Vec::new();
    let mut all_uv = true;
    let mut fuv: Vec<Vec<u32>> = Vec::new();
    for line in text.lines() {
        let mut it = line.split_whitespace();
        match it.next() {
            Some("v") => {
                let n: Vec<f32> = it.filter_map(|s| s.parse().ok()).collect();
                if n.len() < 3 {
                    return Err(format!("bad vertex line: {line}"));
                }
                m.pos.push(v3(n[0], n[1], n[2]));
                if n.len() >= 6 {
                    cols.push([n[3], n[4], n[5]]);
                }
            }
            Some("vt") => {
                let n: Vec<f32> = it.filter_map(|s| s.parse().ok()).collect();
                vt.push([n.first().copied().unwrap_or(0.0), n.get(1).copied().unwrap_or(0.0)]);
            }
            Some("f") => {
                let mut f = Vec::new();
                let mut fu = Vec::new();
                for tok in it {
                    let mut parts = tok.split('/');
                    let resolve = |s: Option<&str>, len: usize| -> Option<u32> {
                        let i: i64 = s?.parse().ok()?;
                        let idx = if i < 0 { len as i64 + i } else { i - 1 };
                        (idx >= 0 && (idx as usize) < len).then_some(idx as u32)
                    };
                    let v = resolve(parts.next(), m.pos.len()).ok_or_else(|| format!("bad face index in: {line}"))?;
                    f.push(v);
                    match resolve(parts.next(), vt.len()) {
                        Some(t) => fu.push(t),
                        None => all_uv = false,
                    }
                }
                if f.len() >= 3 {
                    m.faces.push(f);
                    fuv.push(fu);
                }
            }
            _ => {}
        }
    }
    if m.faces.is_empty() {
        return Err("the file has no faces".into());
    }
    if cols.len() == m.pos.len() {
        m.col = cols;
    }
    if all_uv && !vt.is_empty() {
        m.uv = vt;
        m.fuv = fuv;
    }
    m.refresh();
    Ok(m)
}

/// Write the mesh, mapping scene positions back to file space: `file = scene * scale + offset`.
pub fn write(m: &Mesh, offset: V3, scale: f32) -> String {
    let mut s = String::from("# TopoCraft export\n");
    let has_col = m.col.len() == m.pos.len();
    for (i, p) in m.pos.iter().enumerate() {
        let q = *p * scale + offset;
        if has_col {
            let c = m.col[i];
            s += &format!("v {} {} {} {:.4} {:.4} {:.4}\n", q.x, q.y, q.z, c[0], c[1], c[2]);
        } else {
            s += &format!("v {} {} {}\n", q.x, q.y, q.z);
        }
    }
    let uv = m.has_uv();
    if uv {
        for t in &m.uv {
            s += &format!("vt {} {}\n", t[0], t[1]);
        }
    }
    for (fi, f) in m.faces.iter().enumerate() {
        s += "f";
        for (k, v) in f.iter().enumerate() {
            if uv {
                s += &format!(" {}/{}", v + 1, m.fuv[fi][k] + 1);
            } else {
                s += &format!(" {}", v + 1);
            }
        }
        s += "\n";
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn round_trip_quads_with_uvs() {
        let src = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nf 1/1 2/2 3/3 4/4\n";
        let m = super::parse(src).unwrap();
        assert_eq!(m.faces, vec![vec![0, 1, 2, 3]]);
        assert!(m.has_uv());
        let back = super::parse(&super::write(&m, crate::geom::V3::default(), 1.0)).unwrap();
        assert_eq!(back.faces, m.faces);
        assert_eq!(back.uv, m.uv);
    }
}
