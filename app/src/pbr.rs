//! Material/light settings for the PBR viewport. Shading itself runs on the GPU (render.rs).
use crate::geom::*;

#[derive(Clone, PartialEq, Debug)]
pub struct Pbr {
    pub base_color: [f32; 3],
    pub use_color_map: bool,
    pub metallic: f32,
    pub roughness: f32,
    pub normal_strength: f32,
    pub ao_strength: f32,
    /// Key light direction relative to the camera, in degrees.
    pub light_azimuth: f32,
    pub light_elevation: f32,
    pub light_intensity: f32,
    pub ambient: f32,
    pub exposure: f32,
}

impl Default for Pbr {
    fn default() -> Self {
        Pbr {
            base_color: [1.0, 1.0, 1.0],
            use_color_map: true,
            metallic: 0.0,
            roughness: 0.55,
            normal_strength: 1.0,
            ao_strength: 1.0,
            light_azimuth: -35.0,
            light_elevation: 35.0,
            light_intensity: 2.6,
            ambient: 0.9,
            exposure: 1.0,
        }
    }
}

/// Direction towards a light at `azimuth`/`elevation` degrees around the camera.
pub fn light_dir(to_eye: V3, right: V3, up: V3, azimuth: f32, elevation: f32) -> V3 {
    let (a, e) = (azimuth.to_radians(), elevation.to_radians());
    (right * (a.sin() * e.cos()) + up * e.sin() + to_eye * (a.cos() * e.cos())).norm()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_straight_ahead_points_at_the_eye() {
        let l = light_dir(v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), 0.0, 0.0);
        assert!((l - v3(0.0, 0.0, 1.0)).len() < 1e-5);
    }
}
