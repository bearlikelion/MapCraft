//! MapCraft level editor.

// Debug builds keep the console, for their log.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::path::PathBuf;

use mapcraft_ui::{MapCraftApp, Options};

#[cfg(target_os = "linux")]
mod desktop;

const ICON: &[u8] = include_bytes!("../assets/mapcraft-256.png");

fn main() -> eframe::Result<()> {
    // The Vulkan loader warns of duplicate system layers on every start, and winit's event loop of late events for sources it closed.
    let quiet = "warn,wgpu_hal::vulkan::instance=error,calloop::loop_logic=error";
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(quiet)).init();
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--screenshot" => options.screenshot = args.next().map(PathBuf::from),
            _ => options.open = Some(PathBuf::from(a)),
        }
    }
    #[cfg(target_os = "linux")]
    if options.screenshot.is_none()
        && let Err(e) = desktop::install(ICON)
    {
        log::warn!("desktop entry: {e}");
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(mapcraft_ui::BRAND)
        .with_inner_size([1600.0, 1000.0])
        .with_min_inner_size([800.0, 500.0])
        .with_app_id(mapcraft_ui::APP_ID)
        // A screenshot run must not take the user's keyboard focus or fill their screen.
        .with_active(options.screenshot.is_none())
        .with_maximized(options.screenshot.is_none());
    match eframe::icon_data::from_png_bytes(ICON) {
        Ok(icon) => viewport = viewport.with_icon(icon),
        Err(e) => log::warn!("window icon: {e}"),
    }
    let mut native = eframe::NativeOptions { viewport, ..Default::default() };
    // The Vulkan validation layer a debug build loads costs milliseconds a frame; WGPU_VALIDATION=1 brings it back.
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut native.wgpu_options.wgpu_setup {
        setup.instance_descriptor.flags = (eframe::wgpu::InstanceFlags::from_build_config() - eframe::wgpu::InstanceFlags::VALIDATION).with_env();
    }
    eframe::run_native(mapcraft_ui::BRAND, native, Box::new(move |cc| Ok(Box::new(MapCraftApp::new(cc, options)))))
}

#[cfg(test)]
mod tests {
    #[test]
    fn icon_decodes() {
        assert!(eframe::icon_data::from_png_bytes(super::ICON).is_ok());
    }
}
