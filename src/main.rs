// Application fenêtrée : aucune console ne s'ouvre, ni en release ni en debug.
// (Les tests gardent la console pour afficher leurs résultats.)
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod content;
mod history;
mod icon;
mod platform;
mod riot;
mod settings;
mod smurf;
mod stats;
mod tracker;
mod tray;
mod ui;
mod watcher;

use eframe::egui;
use settings::Settings;
use tokio::sync::mpsc::UnboundedReceiver;
use tracker::{Command, Shared, Tracker};

const ICON_SIZE: u32 = 64;

fn main() -> eframe::Result {
    // Lancé avec Windows quand « Ouvrir automatiquement » est coché.
    if std::env::args().any(|a| a == "--watch") {
        watcher::run();
        return Ok(());
    }
    // Une seule fenêtre : un deuxième lancement réaffiche la première.
    let Some(_single_instance) = platform::NamedMutex::acquire(platform::GUI_MUTEX) else {
        platform::request_show();
        return Ok(());
    };

    let shared = Shared::default();
    let icon = egui::IconData {
        rgba: icon::rgba(ICON_SIZE),
        width: ICON_SIZE,
        height: ICON_SIZE,
    };
    let viewport = egui::ViewportBuilder::default()
        .with_title("Valo Tracker")
        .with_inner_size([960.0, 580.0])
        .with_min_inner_size([660.0, 320.0])
        .with_icon(icon);
    // Démo : la fenêtre ne prend pas le focus (captures d'écran en arrière-plan).
    #[cfg(debug_assertions)]
    let viewport = viewport.with_active(std::env::var_os("VALO_DEMO").is_none());
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Valo Tracker",
        options,
        Box::new(move |cc| {
            let settings: Settings = cc
                .storage
                .and_then(|s| eframe::get_value(s, ui::SETTINGS_KEY))
                .unwrap_or_default();
            let (commands, receiver) = tokio::sync::mpsc::unbounded_channel();
            let app = ui::TrackerApp::new(cc, shared.clone(), commands, settings.clone());

            #[cfg(debug_assertions)]
            if let Some(demo) = std::env::var_os("VALO_DEMO") {
                let mut snap = tracker::demo_snapshot();
                if demo == "recap" {
                    // Hors partie : le récap de la dernière partie s'affiche.
                    snap.game = None;
                    snap.status = "En attente d'une partie…".to_string();
                }
                *shared.lock().expect("état partagé") = snap;
                return Ok(Box::new(app));
            }
            let ctx = cc.egui_ctx.clone();
            std::thread::Builder::new()
                .name("tracker".to_string())
                .spawn(move || run_worker(shared, ctx, receiver, settings))?;
            Ok(Box::new(app))
        }),
    )
}

/// Thread de fond : un petit runtime tokio mono-thread suffit.
fn run_worker(
    shared: Shared,
    ctx: egui::Context,
    commands: UnboundedReceiver<Command>,
    settings: Settings,
) {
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
    let notify = Box::new(move || notify_ctx.request_repaint());
    match Tracker::new(shared.clone(), notify, commands, settings) {
        Ok(tracker) => runtime.block_on(tracker.run()),
        Err(e) => fail(format!("démarrage impossible : {e:#}")),
    }
}
