// Hide the console window on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod gui;

use eframe::egui;
use std::path::PathBuf;
use std::sync::Arc;

fn options(renderer: eframe::Renderer) -> eframe::NativeOptions {
    let icon = egui::IconData {
        rgba: gui::icon::rgba(64),
        width: 64,
        height: 64,
    };
    eframe::NativeOptions {
        renderer,
        viewport: egui::ViewportBuilder::default()
            .with_title("Checkshot – Kiểm tra số lần chụp máy ảnh")
            .with_app_id("checkshot")
            .with_inner_size([1040.0, 700.0])
            .with_min_inner_size([760.0, 520.0])
            .with_drag_and_drop(true)
            .with_icon(Arc::new(icon)),
        ..Default::default()
    }
}

fn run(renderer: eframe::Renderer, initial: Vec<PathBuf>) -> eframe::Result {
    eframe::run_native(
        "Checkshot",
        options(renderer),
        Box::new(move |cc| Ok(Box::new(gui::app::CheckshotApp::new(cc, initial)))),
    )
}

fn main() -> eframe::Result {
    // Files passed on the command line (e.g. dropped onto the .exe or "Open with").
    let initial: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();

    // OpenGL first (fast start-up); if the machine has no usable OpenGL driver
    // (virtual machines, Remote Desktop...), fall back to wgpu (DirectX 12 /
    // Vulkan / Metal, including the WARP software adapter on Windows).
    match run(eframe::Renderer::Glow, initial.clone()) {
        Ok(()) => Ok(()),
        Err(err) => {
            eprintln!("OpenGL renderer failed ({err}); retrying with wgpu");
            run(eframe::Renderer::Wgpu, initial)
        }
    }
}
