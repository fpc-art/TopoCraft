//! Builds a ready-made project from a textured model: the full TopoCraft pipeline run once
//! (sculpt colours from the texture, auto retopo, seams, unwrap, bake, paint layer from the bake).
//! `topocraft --make-demo model.fbx out.topocraft` uses it to make the startup scene.
use crate::geom::*;
use crate::paint::{self, Layer};
use crate::project::Project;
use crate::uvbake::{self, BakeSettings, MapKind};

/// Centre a model and fit it to a ~2.5 unit box; returns (offset, scale) for exporting back.
pub fn normalize(m: &mut Mesh) -> (V3, f32) {
    let (lo, hi) = m.bounds();
    let c = (lo + hi) * 0.5;
    let k = 2.5 / (hi - lo).len().max(1e-6);
    for p in m.pos.iter_mut() {
        *p = (*p - c) * k;
    }
    (c, k)
}

/// Turn a model so its mirror plane is X = 0 (what the symmetry tools use): if it is more
/// symmetric across Z than across X, rotate it a quarter turn about Y. Returns true if turned.
pub fn orient_symmetric(m: &mut Mesh) -> bool {
    if m.tris.is_empty() {
        return false;
    }
    let grid = TriGrid::build(m);
    let (lo, hi) = m.bounds();
    let c = (lo + hi) * 0.5;
    let step = (m.pos.len() / 400).max(1);
    let err = |axis: usize| -> f32 {
        m.pos.iter().step_by(step).map(|p| {
            let mut q = *p - c;
            if axis == 0 { q.x = -q.x } else { q.z = -q.z }
            grid.closest(m, q + c).map_or(1.0, |h| h.t)
        }).sum()
    };
    if err(2) < err(0) * 0.6 {
        // -90 degrees about Y: +X becomes +Z, so a face looking along +X ends up facing the camera
        for p in m.pos.iter_mut() {
            *p = v3(-p.z, p.y, p.x);
        }
        m.refresh();
        return true;
    }
    false
}

pub fn build(model: &[u8], retopo_faces: usize, tex: usize, log: &mut dyn FnMut(&str)) -> Result<Project, String> {
    let mut target = crate::fbx::import_model(model)?;
    target.triangulate();
    if orient_symmetric(&mut target) {
        log("turned the model so its mirror plane is X");
    }
    let xf = normalize(&mut target);
    target.triangulate();
    log(&format!("sculpt: {} tris, colours {}", target.tris.len(), target.col.len() == target.pos.len()));
    let grid = TriGrid::build(&target);
    let mut edit = crate::decimate::auto_retopo(&target, &grid, retopo_faces);
    log(&format!("retopo: {} faces ({} quads)", edit.faces.len(), edit.quad_count()));
    // angle-grown charts: no island wraps far round the model, so nothing is squeezed
    let islands = uvbake::unwrap(&mut edit, 55.0, 0.015, false);
    log(&format!("unwrap: {islands} islands"));
    let s = BakeSettings { resolution: tex, supersample: 2, samples: 24, extra: false, ..BakeSettings::default() };
    let baked = uvbake::bake(&edit, &target, &grid, &s)?;
    log(&format!("bake: {} maps at {}", baked.maps.len(), baked.size));
    let color = &baked.maps.iter().find(|m| m.0 == MapKind::Color).ok_or("no colour map")?.1;
    let mut base = paint::base_layer();
    if let Some(m) = &mut base.fill {
        m.rough = 0.62;
    }
    let layers = vec![base, Layer::from_image("Hand painted", color)];
    Ok(Project { target, edit, xf, baked: Some(baked), layers, paint_size: tex })
}
