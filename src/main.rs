// Application fenêtrée : aucune console ne s'ouvre, ni en release ni en debug.
// (Les tests gardent la console pour afficher leurs résultats.)
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod content;
mod riot;
mod stats;
mod tracker;
mod ui;

use eframe::egui;
use tracker::{Shared, Tracker};

fn main() -> eframe::Result {
    let shared = Shared::default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Valo Tracker")
            .with_inner_size([880.0, 540.0])
            .with_min_inner_size([640.0, 300.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Valo Tracker",
        options,
        Box::new(move |cc| {
            #[cfg(debug_assertions)]
            if std::env::var_os("VALO_DEMO").is_some() {
                *shared.lock().expect("état partagé") = tracker::demo_snapshot();
                return Ok(Box::new(ui::TrackerApp::new(shared)));
            }
            let ctx = cc.egui_ctx.clone();
            let worker_shared = shared.clone();
            std::thread::Builder::new()
                .name("tracker".to_string())
                .spawn(move || run_worker(worker_shared, ctx))?;
            Ok(Box::new(ui::TrackerApp::new(shared)))
        }),
    )
}

/// Thread de fond : un petit runtime tokio mono-thread suffit.
fn run_worker(shared: Shared, ctx: egui::Context) {
    let fail = |msg: String| {
        if let Ok(mut s) = shared.lock() {
            s.error = Some(msg);
        }
        ctx.request_repaint();
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => return fail(format!("démarrage impossible : {e}")),
    };
    let notify_ctx = ctx.clone();
    match Tracker::new(shared.clone(), Box::new(move || notify_ctx.request_repaint())) {
        Ok(tracker) => runtime.block_on(tracker.run()),
        Err(e) => fail(format!("démarrage impossible : {e:#}")),
    }
}
