#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod dicom_mwl;
mod export;
mod i18n;
mod logger;
mod models;
mod ui;

use eframe::egui;

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

fn main() -> eframe::Result {
    logger::init();
    log::info!(
        "Starting {} v{}",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION")
    );

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("DICOM MWL Query Tool")
        .with_inner_size([1240.0, 760.0])
        .with_min_inner_size([860.0, 520.0]);

    match eframe::icon_data::from_png_bytes(APP_ICON_PNG) {
        Ok(icon) => viewport = viewport.with_icon(icon),
        Err(err) => log::warn!("Could not load window icon: {err}"),
    }

    let mut options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    #[cfg(target_os = "windows")]
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends =
            eframe::wgpu::Backends::from_env().unwrap_or(eframe::wgpu::Backends::DX12);
    }

    let result = eframe::run_native(
        "DICOM MWL Query Tool",
        options,
        Box::new(|_cc| Ok(Box::new(ui::MwlApp::default()))),
    );

    if let Err(ref err) = result {
        log::error!("Fatal UI error: {err}");
    }

    result
}