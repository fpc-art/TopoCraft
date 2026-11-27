//! Binary FBX reader (7.x): meshes with UVs, model transforms and embedded textures.
//! Enough for models exported by Blender, Maya and ZBrush.
use crate::geom::*;
use std::collections::HashMap;

#[derive(Debug, Clone)]
enum Prop {
    Int(i64),
    Float(f64),
    Str(Vec<u8>),
    Ints(Vec<i64>),
    Floats(Vec<f64>),
}

struct Node {
    name: String,
    props: Vec<Prop>,
    kids: Vec<Node>,
}

impl Node {
    fn kid(&self, name: &str) -> Option<&Node> {
        self.kids.iter().find(|k| k.name == name)
    }
    fn kids_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.kids.iter().filter(move |k| k.name == name)
    }
    fn floats(&self) -> Vec<f64> {
        match self.props.first() {
            Some(Prop::Floats(v)) => v.clone(),
            Some(Prop::Ints(v)) => v.iter().map(|&x| x as f64).collect(),
            _ => Vec::new(),
        }
    }
    fn ints(&self) -> Vec<i64> {
        match self.props.first() {
            Some(Prop::Ints(v)) => v.clone(),
            Some(Prop::Floats(v)) => v.iter().map(|&x| x as i64).collect(),
            _ => Vec::new(),
        }
    }
    fn str(&self, i: usize) -> String {
        match self.props.get(i) {
            Some(Prop::Str(s)) => String::from_utf8_lossy(s).to_string(),
            _ => String::new(),
        }
    }
    fn id(&self) -> i64 {
        match self.props.first() {
            Some(Prop::Int(v)) => *v,
            _ => 0,
        }
    }
}

struct Reader<'a> {
    d: &'a [u8],
    wide: bool,
}

impl<'a> Reader<'a> {
    fn u32(&self, at: usize) -> Result<u32, String> {
        self.d.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).ok_or("FBX: unexpected end of file".to_string())
    }
    fn uoff(&self, at: usize) -> Result<(u64, usize), String> {
        if self.wide {
            let b = self.d.get(at..at + 8).ok_or("FBX: unexpected end of file")?;
            Ok((u64::from_le_bytes(b.try_into().unwrap()), 8))
        } else {
            Ok((self.u32(at)? as u64, 4))
        }
    }

    /// Read the node at `at`; returns it and the offset after it (None for the null record).
    fn node(&self, at: usize) -> Result<(Option<Node>, usize), String> {
        let (end, s1) = self.uoff(at)?;
        let (nprops, s2) = self.uoff(at + s1)?;
        let (_plen, s3) = self.uoff(at + s1 + s2)?;
        let mut p = at + s1 + s2 + s3;
        let nlen = *self.d.get(p).ok_or("FBX: bad node")? as usize;
        p += 1;
        if end == 0 {
            return Ok((None, p + nlen));
        }
        let name = String::from_utf8_lossy(self.d.get(p..p + nlen).ok_or("FBX: bad name")?).to_string();
        p += nlen;
        let mut props = Vec::with_capacity(nprops as usize);
        for _ in 0..nprops {
            let (prop, q) = self.prop(p)?;
            props.push(prop);
            p = q;
        }
        let mut kids = Vec::new();
        let end = end as usize;
        while p < end {
            let (k, q) = self.node(p)?;
            p = q;
            match k {
                Some(k) => kids.push(k),
                None => break,
            }
        }
        Ok((Some(Node { name, props, kids }), end))
    }

    fn prop(&self, p: usize) -> Result<(Prop, usize), String> {
        let t = *self.d.get(p).ok_or("FBX: bad property")?;
        let p = p + 1;
        let get = |n: usize| self.d.get(p..p + n).ok_or("FBX: truncated property".to_string());
        Ok(match t {
            b'Y' => (Prop::Int(i16::from_le_bytes(get(2)?.try_into().unwrap()) as i64), p + 2),
            b'C' => (Prop::Int(get(1)?[0] as i64), p + 1),
            b'I' => (Prop::Int(i32::from_le_bytes(get(4)?.try_into().unwrap()) as i64), p + 4),
            b'L' => (Prop::Int(i64::from_le_bytes(get(8)?.try_into().unwrap())), p + 8),
            b'F' => (Prop::Float(f32::from_le_bytes(get(4)?.try_into().unwrap()) as f64), p + 4),
            b'D' => (Prop::Float(f64::from_le_bytes(get(8)?.try_into().unwrap())), p + 8),
            b'S' | b'R' => {
                let n = self.u32(p)? as usize;
                (Prop::Str(self.d.get(p + 4..p + 4 + n).ok_or("FBX: truncated string")?.to_vec()), p + 4 + n)
            }
            b'f' | b'd' | b'l' | b'i' | b'b' => {
                let count = self.u32(p)? as usize;
                let enc = self.u32(p + 4)?;
                let clen = self.u32(p + 8)? as usize;
                let raw = self.d.get(p + 12..p + 12 + clen).ok_or("FBX: truncated array")?;
                let data = if enc == 1 {
                    miniz_oxide::inflate::decompress_to_vec_zlib(raw).map_err(|e| format!("FBX: bad compressed array ({e:?})"))?
                } else {
                    raw.to_vec()
                };
                let w = match t { b'f' | b'i' => 4, b'd' | b'l' => 8, _ => 1 };
                if data.len() < count * w {
                    return Err("FBX: short array".into());
                }
                let c = data.chunks_exact(w).take(count);
                let prop = match t {
                    b'f' => Prop::Floats(c.map(|b| f32::from_le_bytes(b.try_into().unwrap()) as f64).collect()),
                    b'd' => Prop::Floats(c.map(|b| f64::from_le_bytes(b.try_into().unwrap())).collect()),
                    b'i' => Prop::Ints(c.map(|b| i32::from_le_bytes(b.try_into().unwrap()) as i64).collect()),
                    b'l' => Prop::Ints(c.map(|b| i64::from_le_bytes(b.try_into().unwrap())).collect()),
                    _ => Prop::Ints(c.map(|b| b[0] as i64).collect()),
                };
                (prop, p + 12 + clen)
            }
            _ => return Err(format!("FBX: unknown property type {}", t as char)),
        })
    }
}

/// An imported scene: one merged mesh (with UVs if the file had them) and embedded images.
pub struct Scene {
    pub mesh: Mesh,
    /// (file name, encoded image bytes)
    pub images: Vec<(String, Vec<u8>)>,
}

fn rot(deg: [f64; 3]) -> [[f64; 3]; 3] {
    let (x, y, z) = (deg[0].to_radians(), deg[1].to_radians(), deg[2].to_radians());
    let rx = [[1.0, 0.0, 0.0], [0.0, x.cos(), -x.sin()], [0.0, x.sin(), x.cos()]];
    let ry = [[y.cos(), 0.0, y.sin()], [0.0, 1.0, 0.0], [-y.sin(), 0.0, y.cos()]];
    let rz = [[z.cos(), -z.sin(), 0.0], [z.sin(), z.cos(), 0.0], [0.0, 0.0, 1.0]];
    let mul = |a: [[f64; 3]; 3], b: [[f64; 3]; 3]| -> [[f64; 3]; 3] { std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum())) };
    mul(rz, mul(ry, rx)) // FBX "XYZ" order: X first
}

pub fn parse(d: &[u8]) -> Result<Scene, String> {
    if d.len() < 27 || &d[..18] != b"Kaydara FBX Binary" {
        return Err("Only binary FBX files can be read (export as FBX binary)".into());
    }
    let version = u32::from_le_bytes(d[23..27].try_into().unwrap());
    let r = Reader { d, wide: version >= 7500 };
    let mut top = Vec::new();
    let mut p = 27;
    while p < d.len() {
        let (n, q) = r.node(p)?;
        match n {
            Some(n) => top.push(n),
            None => break,
        }
        p = q;
    }
    let objects = top.iter().find(|n| n.name == "Objects").ok_or("FBX: no objects")?;
    // geometry -> model links, for transforms
    let mut parent: HashMap<i64, i64> = HashMap::new();
    if let Some(c) = top.iter().find(|n| n.name == "Connections") {
        for k in c.kids_named("C") {
            if let (Some(Prop::Int(a)), Some(Prop::Int(b))) = (k.props.get(1), k.props.get(2)) {
                parent.entry(*a).or_insert(*b);
            }
        }
    }
    let mut models: HashMap<i64, [[f64; 3]; 3]> = HashMap::new();
    for m in objects.kids_named("Model") {
        let (mut t, mut rdeg, mut s) = ([0.0; 3], [0.0; 3], [1.0; 3]);
        if let Some(p70) = m.kid("Properties70") {
            for pr in p70.kids_named("P") {
                let v = |i: usize| match pr.props.get(i) { Some(Prop::Float(x)) => *x, Some(Prop::Int(x)) => *x as f64, _ => 0.0 };
                match pr.str(0).as_str() {
                    "Lcl Translation" => t = [v(4), v(5), v(6)],
                    "Lcl Rotation" => rdeg = [v(4), v(5), v(6)],
                    "Lcl Scaling" => s = [v(4), v(5), v(6)],
                    _ => {}
                }
            }
        }
        let rm = rot(rdeg);
        // columns scaled; translation kept in a 4th "row" packed below via a side map
        let m3: [[f64; 3]; 3] = std::array::from_fn(|r| std::array::from_fn(|c| rm[r][c] * s[c]));
        models.insert(m.id(), m3);
        models.insert(-m.id(), [t, [0.0; 3], [0.0; 3]]);
    }
    let mut out = Mesh::default();
    for g in objects.kids_named("Geometry") {
        let (Some(vn), Some(pn)) = (g.kid("Vertices"), g.kid("PolygonVertexIndex")) else { continue };
        let v = vn.floats();
        let idx = pn.ints();
        let base = out.pos.len() as u32;
        let model = parent.get(&g.id()).copied();
        let (m3, t) = match model.and_then(|m| Some((models.get(&m)?, models.get(&-m)?))) {
            Some((m3, t)) => (*m3, t[0]),
            None => ([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], [0.0; 3]),
        };
        for c in v.chunks_exact(3) {
            let q: [f64; 3] = std::array::from_fn(|r| m3[r][0] * c[0] + m3[r][1] * c[1] + m3[r][2] * c[2] + t[r]);
            out.pos.push(v3(q[0] as f32, q[1] as f32, q[2] as f32));
        }
        // polygons: a negative index ends a polygon (stored as -(i + 1))
        let mut polys: Vec<Vec<u32>> = Vec::new();
        let mut cur = Vec::new();
        for &i in &idx {
            if i < 0 {
                cur.push((-i - 1) as u32 + base);
                polys.push(std::mem::take(&mut cur));
            } else {
                cur.push(i as u32 + base);
            }
        }
        // UVs (first layer), per polygon corner
        let uv_layer = g.kids_named("LayerElementUV").next();
        let corner_uv: Option<Vec<[f32; 2]>> = uv_layer.and_then(|l| {
            let uv = l.kid("UV")?.floats();
            let map = l.kid("MappingInformationType").map(|n| n.str(0)).unwrap_or_default();
            let refk = l.kid("ReferenceInformationType").map(|n| n.str(0)).unwrap_or_default();
            let uvi = l.kid("UVIndex").map(|n| n.ints());
            let pts: Vec<[f32; 2]> = uv.chunks_exact(2).map(|c| [c[0] as f32, c[1] as f32]).collect();
            let n = idx.len();
            let get = |k: usize| -> [f32; 2] {
                let j = if refk == "IndexToDirect" { uvi.as_ref().and_then(|u| u.get(k)).copied().unwrap_or(0) as usize } else { k };
                pts.get(j).copied().unwrap_or([0.0; 2])
            };
            match map.as_str() {
                "ByPolygonVertex" => Some((0..n).map(get).collect()),
                "ByVertice" | "ByVertex" => Some(idx.iter().map(|&i| get(if i < 0 { (-i - 1) as usize } else { i as usize })).collect()),
                _ => None,
            }
        });
        let had_uv = out.has_uv() || out.faces.is_empty();
        let mut k = 0;
        for f in polys {
            let n = f.len();
            if let (Some(cu), true) = (&corner_uv, had_uv) {
                let ids: Vec<u32> = (0..n).map(|j| {
                    out.uv.push(cu[k + j]);
                    (out.uv.len() - 1) as u32
                }).collect();
                out.fuv.push(ids);
            }
            k += n;
            if n >= 3 {
                out.faces.push(f);
            } else if out.fuv.len() > out.faces.len() {
                out.fuv.pop();
            }
        }
        if out.fuv.len() != out.faces.len() {
            out.clear_uv();
        }
    }
    if out.faces.is_empty() {
        return Err("FBX: no polygon meshes found".into());
    }
    out.refresh();
    let mut images = Vec::new();
    for v in objects.kids_named("Video") {
        if let Some(Prop::Str(bytes)) = v.kid("Content").and_then(|c| c.props.first()) {
            if bytes.len() > 16 {
                let name = v.kid("RelativeFilename").or(v.kid("Filename")).map(|n| n.str(0)).unwrap_or_default();
                let name = name.rsplit(['/', '\\']).next().unwrap_or("").to_string();
                if !images.iter().any(|(n, _): &(String, Vec<u8>)| *n == name) {
                    images.push((name, bytes.clone()));
                }
            }
        }
    }
    Ok(Scene { mesh: out, images })
}

/// Split every face into quads (centre + edge midpoints) `levels` times, carrying UVs along,
/// so a texture can be turned into vertex colours without losing much detail.
pub fn subdivide_keep_uv(m: &Mesh, levels: usize) -> Mesh {
    let mut cur = m.clone();
    if !cur.has_uv() {
        for _ in 0..levels {
            cur.subdivide_quads();
        }
        return cur;
    }
    for _ in 0..levels {
        let mut out = Mesh { pos: cur.pos.clone(), ..Default::default() };
        let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
        for (f, face) in cur.faces.iter().enumerate() {
            let n = face.len();
            let uvs: Vec<[f32; 2]> = cur.fuv[f].iter().map(|&i| cur.uv[i as usize]).collect();
            let c = face.iter().fold(V3::default(), |a, &v| a + cur.pos[v as usize]) * (1.0 / n as f32);
            out.pos.push(c);
            let ci = (out.pos.len() - 1) as u32;
            let cuv = uvs.iter().fold([0.0, 0.0], |a, q| [a[0] + q[0] / n as f32, a[1] + q[1] / n as f32]);
            let ms: Vec<u32> = (0..n)
                .map(|k| {
                    let (a, b) = (face[k], face[(k + 1) % n]);
                    *mid.entry(edge_key(a, b)).or_insert_with(|| {
                        out.pos.push((cur.pos[a as usize] + cur.pos[b as usize]) * 0.5);
                        (out.pos.len() - 1) as u32
                    })
                })
                .collect();
            let muv: Vec<[f32; 2]> = (0..n).map(|k| {
                let (a, b) = (uvs[k], uvs[(k + 1) % n]);
                [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]
            }).collect();
            for k in 0..n {
                let prev = (k + n - 1) % n;
                out.faces.push(vec![face[k], ms[k], ci, ms[prev]]);
                let base = out.uv.len() as u32;
                out.uv.extend_from_slice(&[uvs[k], muv[k], cuv, muv[prev]]);
                out.fuv.push(vec![base, base + 1, base + 2, base + 3]);
            }
        }
        out.refresh();
        cur = out;
    }
    cur
}

/// Colour each vertex from `img` at its UV (the first corner that uses it).
pub fn colors_from_texture(m: &Mesh, img: &image::RgbaImage) -> Vec<[f32; 3]> {
    let mut col = vec![[0.8f32; 3]; m.pos.len()];
    if !m.has_uv() {
        return col;
    }
    let (w, h) = (img.width() as f32, img.height() as f32);
    let mut seen = vec![false; m.pos.len()];
    for (f, face) in m.faces.iter().enumerate() {
        for (k, &v) in face.iter().enumerate() {
            if seen[v as usize] {
                continue;
            }
            seen[v as usize] = true;
            let uv = m.uv[m.fuv[f][k] as usize];
            let x = ((uv[0].rem_euclid(1.0)) * w).min(w - 1.0) as u32;
            let y = (((1.0 - uv[1]).rem_euclid(1.0)) * h).min(h - 1.0) as u32;
            let p = img.get_pixel(x, y).0;
            // stored linear-ish 0..1 as the app's other vertex colours (sRGB values)
            col[v as usize] = [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0];
        }
    }
    col
}

/// The colour map among the embedded images (by name), else the first one.
pub fn color_image(images: &[(String, Vec<u8>)]) -> Option<image::RgbaImage> {
    let is_col = |n: &str| {
        let n = n.to_ascii_lowercase();
        ["color", "colour", "albedo", "diffuse", "basecolor", "base_color"].iter().any(|k| n.contains(k))
    };
    let pick = images.iter().find(|(n, _)| is_col(n)).or_else(|| images.iter().find(|(n, _)| !n.to_ascii_lowercase().contains("normal")))?;
    image::load_from_memory(&pick.1).ok().map(|i| i.to_rgba8())
}

/// A model file (FBX or OBJ) as a sculpt target: textured models get the texture as vertex
/// colours, subdividing once first when the mesh is light so the paint keeps its detail.
pub fn import_model(bytes: &[u8]) -> Result<Mesh, String> {
    if bytes.starts_with(b"Kaydara FBX Binary") {
        let s = parse(bytes)?;
        let img = color_image(&s.images);
        let mut m = s.mesh;
        if let Some(img) = img {
            if m.faces.len() < 80_000 {
                m = subdivide_keep_uv(&m, 1);
            }
            m.col = colors_from_texture(&m, &img);
        }
        Ok(m)
    } else if is_stl(bytes) {
        crate::stl::parse(bytes)
    } else {
        crate::obj::parse(&String::from_utf8_lossy(bytes))
    }
}

fn is_stl(d: &[u8]) -> bool {
    let text = d.starts_with(b"solid") && d.windows(5).take(2000).any(|w| w == b"facet");
    let binary = d.len() >= 84 && 84 + u32::from_le_bytes(d[80..84].try_into().unwrap()) as usize * 50 == d.len();
    text || binary
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run with TOPOCRAFT_FBX=path/to/file.fbx cargo test fbx -- --ignored --nocapture
    #[test]
    #[ignore]
    fn reads_a_real_file() {
        let Ok(path) = std::env::var("TOPOCRAFT_FBX") else { return };
        let s = parse(&std::fs::read(path).unwrap()).unwrap();
        let (lo, hi) = s.mesh.bounds();
        println!("verts {} faces {} uv {} tris {} bounds {:?} {:?}", s.mesh.pos.len(), s.mesh.faces.len(), s.mesh.has_uv(), s.mesh.tris.len(), lo, hi);
        for (n, b) in &s.images {
            println!("image {n} {} bytes", b.len());
        }
        assert!(!s.mesh.faces.is_empty());
    }
}
