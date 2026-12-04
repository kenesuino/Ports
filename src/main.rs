//! `ports-rust`: 100% pure Rust Windows desktop terminal manager with remembered
//! workspace navigation, interactive ConPTY sessions, and descendant-aware localhost port control.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod app_icon;
mod config_store;
mod http_probe;
mod icons;
mod native;
mod port_monitor;
mod process_control;
mod profiles;
mod pty_session;
mod session_manager;
mod shell_protocol;
mod stream_buffer;
mod terminal_widget;
mod theme;
mod ui;
mod workspace_navigation;

use app::PortsApp;
use eframe::egui;
use std::sync::Arc;

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Ports")
        .with_decorations(false)
        .with_inner_size([1320.0, 820.0])
        .with_min_inner_size([840.0, 540.0]);
    if let Some(icon) = app_icon::window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "Ports",
        options,
        Box::new(|cc| Ok(Box::new(PortsApp::new(cc)))),
    )
}
