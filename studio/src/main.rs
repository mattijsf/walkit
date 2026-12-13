// SPDX-License-Identifier: GPL-3.0-or-later

//! Native desktop binary entry point for `walkit-studio`.

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result<()> {
    let initial_wal: Option<std::path::PathBuf> =
        std::env::args().nth(1).map(std::path::PathBuf::from);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("walkit-studio | Winamp Skin Workbench")
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([960.0, 600.0])
        .with_drag_and_drop(true);
    if let Ok(icon) =
        eframe::icon_data::from_png_bytes(include_bytes!("../../assets/studio-icon-64.png"))
    {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "walkit-studio",
        native_options,
        Box::new(move |cc| {
            walkit_studio::configure_theme(&cc.egui_ctx);
            let mut app = walkit_studio::StudioApp::new(cc);
            if let Some(path) = &initial_wal {
                if let Ok(bytes) = std::fs::read(path) {
                    let name = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("skin.wal")
                        .to_string();
                    app.load_wal_bytes(&name, &bytes);
                }
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {}
