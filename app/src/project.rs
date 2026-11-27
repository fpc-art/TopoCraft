//! `.topocraft` project files: the sculpt, the retopo mesh (with UVs and seams), the baked maps
//! and the paint layers, in one compressed little-endian binary.
use crate::geom::*;
use crate::paint::Layer;
use crate::uvbake::{Baked, MapKind};

const MAGIC: &[u8; 10] = b"TOPOCRAFT\x01";

pub struct Project {
    pub target: Mesh,
    pub edit: Mesh,
    /// Import normalisation (offset, scale).
    pub xf: (V3, f32),
    pub baked: Option<Baked>,
    pub layers: Vec<Layer>,
    pub paint_size: usize,
}

#[derive(Default)]
pub struct W(pub Vec<u8>);
impl W {
    pub fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub fn bytes(&mut self, b: &[u8]) {
        self.u32(b.len() as u32);
        self.0.extend_from_slice(b);
    }
    pub fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
    }
    pub fn f32s(&mut self, v: &[f32]) {
        self.u32(v.len() as u32);
        for x in v {
            self.f32(*x);
        }
    }
}

pub struct R<'a> {
    pub d: &'a [u8],
    pub p: usize,
}
impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let s = self.d.get(self.p..self.p + n).ok_or("Project file is cut short")?;
        self.p += n;
        Ok(s)
    }
    pub fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    pub fn bytes(&mut self) -> Result<Vec<u8>, String> {
        let n = self.u32()? as usize;
        Ok(self.take(n)?.to_vec())
    }
    pub fn str(&mut self) -> Result<String, String> {
        Ok(String::from_utf8_lossy(&self.bytes()?).to_string())
    }
    pub fn f32s(&mut self) -> Result<Vec<f32>, String> {
        let n = self.u32()? as usize;
        let b = self.take(n * 4)?;
        Ok(b.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect())
    }
}

fn put_mesh(w: &mut W, m: &Mesh) {
    w.f32s(&m.pos.iter().flat_map(|p| [p.x, p.y, p.z]).collect::<Vec<_>>());
    w.u32(m.faces.len() as u32);
    for f in &m.faces {
        w.u32(f.len() as u32);
        f.iter().for_each(|&v| w.u32(v));
    }
    w.f32s(&m.col.iter().flatten().copied().collect::<Vec<_>>());
    w.f32s(&m.uv.iter().flatten().copied().collect::<Vec<_>>());
    w.u32(m.fuv.len() as u32);
    for f in &m.fuv {
        w.u32(f.len() as u32);
        f.iter().for_each(|&v| w.u32(v));
    }
    w.u32(m.seams.len() as u32);
    for (a, b) in &m.seams {
        w.u32(*a);
        w.u32(*b);
    }
}

fn get_mesh(r: &mut R) -> Result<Mesh, String> {
    let mut m = Mesh::default();
    m.pos = r.f32s()?.chunks_exact(3).map(|c| v3(c[0], c[1], c[2])).collect();
    let loops = |r: &mut R| -> Result<Vec<Vec<u32>>, String> {
        let n = r.u32()? as usize;
        (0..n).map(|_| {
            let k = r.u32()? as usize;
            (0..k).map(|_| r.u32()).collect()
        }).collect()
    };
    m.faces = loops(r)?;
    m.col = r.f32s()?.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    m.uv = r.f32s()?.chunks_exact(2).map(|c| [c[0], c[1]]).collect();
    m.fuv = loops(r)?;
    let ns = r.u32()? as usize;
    for _ in 0..ns {
        let (a, b) = (r.u32()?, r.u32()?);
        m.seams.insert(edge_key(a, b));
    }
    let n = m.pos.len() as u32;
    if m.faces.iter().flatten().any(|&v| v >= n) || m.fuv.iter().flatten().any(|&v| v as usize >= m.uv.len()) {
        return Err("Project file has a broken mesh".into());
    }
    if m.col.len() != m.pos.len() {
        m.col.clear();
    }
    if m.fuv.len() != m.faces.len() {
        m.clear_uv();
    }
    m.refresh();
    Ok(m)
}

const KINDS: [MapKind; 8] = [MapKind::TangentNormal, MapKind::WorldNormal, MapKind::Color, MapKind::Occlusion, MapKind::GeoNormal, MapKind::Height, MapKind::Position, MapKind::Curvature];

pub fn save(p: &Project) -> Vec<u8> {
    let mut w = W::default();
    put_mesh(&mut w, &p.target);
    put_mesh(&mut w, &p.edit);
    w.f32s(&[p.xf.0.x, p.xf.0.y, p.xf.0.z, p.xf.1]);
    match &p.baked {
        Some(b) => {
            w.u32(b.size as u32);
            w.u32(b.maps.len() as u32);
            for (k, px) in &b.maps {
                w.u8(KINDS.iter().position(|x| x == k).unwrap_or(0) as u8);
                w.bytes(&px.iter().flatten().copied().collect::<Vec<u8>>());
            }
        }
        None => w.u32(0),
    }
    w.u32(p.paint_size as u32);
    w.u32(p.layers.len() as u32);
    for l in &p.layers {
        l.write(&mut w);
    }
    let mut out = MAGIC.to_vec();
    out.extend(miniz_oxide::deflate::compress_to_vec(&w.0, 6));
    out
}

pub fn load(bytes: &[u8]) -> Result<Project, String> {
    if !bytes.starts_with(MAGIC) {
        return Err("Not a TopoCraft project".into());
    }
    let data = miniz_oxide::inflate::decompress_to_vec(&bytes[MAGIC.len()..]).map_err(|_| "Project file is damaged".to_string())?;
    let mut r = R { d: &data, p: 0 };
    let target = get_mesh(&mut r)?;
    let edit = get_mesh(&mut r)?;
    let x = r.f32s()?;
    let xf = (v3(x[0], x[1], x[2]), x[3]);
    let size = r.u32()? as usize;
    let baked = if size == 0 {
        None
    } else {
        let n = r.u32()? as usize;
        let mut maps = Vec::new();
        for _ in 0..n {
            let k = KINDS[(r.u8()? as usize).min(KINDS.len() - 1)];
            let px = r.bytes()?;
            if px.len() != size * size * 4 {
                return Err("Project file has a broken map".into());
            }
            maps.push((k, px.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect()));
        }
        Some(Baked { size, maps })
    };
    let paint_size = r.u32()? as usize;
    let nl = r.u32()? as usize;
    let layers = (0..nl).map(|_| Layer::read(&mut r)).collect::<Result<Vec<_>, _>>()?;
    Ok(Project { target, edit, xf, baked, layers, paint_size })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_meshes_maps_and_layers() {
        let mut target = quad_sphere(4);
        target.col = vec![[0.2, 0.4, 0.6]; target.pos.len()];
        let mut edit = quad_sphere(2);
        crate::uvbake::auto_seams(&mut edit, 50.0);
        crate::uvbake::unwrap(&mut edit, 60.0, 0.02, true);
        let baked = Some(Baked { size: 2, maps: vec![(MapKind::Color, vec![[1, 2, 3, 4]; 4])] });
        let mut l = Layer::paint("p", 16);
        l.paint.as_mut().unwrap().col[5] = [9, 8, 7, 255];
        let p = Project { target, edit, xf: (v3(1.0, 2.0, 3.0), 0.5), baked, layers: vec![crate::paint::base_layer(), l], paint_size: 4 };
        let q = load(&save(&p)).unwrap();
        assert_eq!(q.target.pos.len(), p.target.pos.len());
        assert_eq!(q.target.col.len(), q.target.pos.len());
        assert!(q.edit.has_uv());
        assert_eq!(q.edit.seams.len(), p.edit.seams.len());
        assert_eq!(q.baked.unwrap().maps[0].1[3], [1, 2, 3, 4]);
        assert_eq!(q.layers.len(), 2);
        assert_eq!(q.layers[1].paint.as_ref().unwrap().col[5], [9, 8, 7, 255]);
        assert_eq!(q.xf.1, 0.5);
        assert!(load(b"nope").is_err());
    }
}
