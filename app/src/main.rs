//! TopoCraft desktop program (works fully offline). The web version starts from src/lib.rs.

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    // --make-demo model.fbx out.topocraft [retopo faces] [texture size]: build a ready project, no window
    if let Some(i) = args.iter().position(|a| a == "--make-demo") {
        let (Some(src), Some(out)) = (args.get(i + 1), args.get(i + 2)) else {
            eprintln!("usage: topocraft --make-demo model.fbx out.topocraft [faces] [texture]");
            std::process::exit(2);
        };
        let faces = args.get(i + 3).and_then(|s| s.parse().ok()).unwrap_or(3000);
        let tex = args.get(i + 4).and_then(|s| s.parse().ok()).unwrap_or(1024);
        let t = std::time::Instant::now();
        let bytes = std::fs::read(src).unwrap_or_else(|e| { eprintln!("{src}: {e}"); std::process::exit(1) });
        match topocraft_lib::demo::build(&bytes, faces, tex, &mut |m| println!("[{:6.1}s] {m}", t.elapsed().as_secs_f32())) {
            Ok(p) => {
                let data = topocraft_lib::project::save(&p);
                std::fs::write(out, &data).unwrap_or_else(|e| { eprintln!("{out}: {e}"); std::process::exit(1) });
                println!("wrote {out}: {} KB", data.len() / 1024);
                return Ok(());
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }
    let screenshot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1).cloned());
    // --stage sculpt|retopo|unwrap|bake opens on that tab (unwrap/bake also run the demo steps)
    let stage = args.iter().position(|a| a == "--stage").and_then(|i| args.get(i + 1).cloned());
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("TopoCraft")
        .with_inner_size([1360.0, 820.0])
        .with_min_inner_size([640.0, 420.0]);
    if screenshot.is_some() {
        // a check run: never steal focus, and sit behind the person's windows
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport, depth_buffer: 24, ..Default::default() };
    #[cfg(target_os = "macos")]
    if screenshot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use eframe::egui_winit::winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native("TopoCraft", options, Box::new(move |cc| Ok(Box::new(topocraft_lib::app::App::new(cc, screenshot, stage)))))
}

#[cfg(target_arch = "wasm32")]
fn main() {}
