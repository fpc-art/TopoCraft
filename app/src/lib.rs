//! TopoCraft: sculpt, retopologise, unwrap, bake and texture-paint 3D models.
//! The desktop program (src/main.rs) works offline; the same code runs in a web browser
//! (web/index.html), which also keeps working offline once loaded thanks to its service worker.
pub mod app;
pub mod decimate;
pub mod demo;
pub mod edit_ops;
pub mod fbx;
pub mod geom;
pub mod icons;
pub mod obj;
pub mod paint;
pub mod pbr;
pub mod project;
pub mod render;
pub mod sculpt;
pub mod stl;
pub mod uvbake;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    use wasm_bindgen::JsCast;
    wasm_bindgen_futures::spawn_local(async {
        let canvas = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("topocraft_canvas"))
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
            .expect("index.html needs a <canvas id=\"topocraft_canvas\">");
        let options = eframe::WebOptions { depth_buffer: 24, ..Default::default() };
        eframe::WebRunner::new()
            .start(canvas, options, Box::new(|cc| Ok(Box::new(app::App::new(cc, None, None)))))
            .await
            .expect("failed to start TopoCraft");
    });
}
