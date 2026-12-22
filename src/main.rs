// Application fenêtrée : aucune console ne s'ouvre, ni en release ni en debug.
// (Les tests gardent la console pour afficher leurs résultats.)
#![cfg_attr(not(test), windows_subsystem = "windows")]

// En premier : les macros `t!` et `tf!` servent dans tous les modules.
#[macro_use]
mod i18n;
mod accounts;
mod advanced;
mod content;
mod encounters;
mod history;
mod icon;
mod images;
mod journal;
mod logins;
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
    // (La démo tourne à côté, sans toucher à l'instance lancée.)
    let _single_instance = if demo_mode() {
        None
    } else {
        let Some(lock) = platform::NamedMutex::acquire(platform::GUI_MUTEX) else {
            platform::request_show();
            return Ok(());
        };
        Some(lock)
    };
    journal::init();
    // Pas en debug : `cargo run` ne doit pas prendre la place de ton exe.
    if !cfg!(debug_assertions)
        && let Err(e) = platform::follow_exe()
    {
        journal::error(&format!("Ouverture automatique : {e:#}"));
    }

    let shared = Shared::default();
    let icon = egui::IconData {
        rgba: icon::rgba(ICON_SIZE),
        width: ICON_SIZE,
        height: ICON_SIZE,
    };
    let viewport = egui::ViewportBuilder::default()
        .with_title("Valo Tracker")
        .with_inner_size([1100.0, 600.0])
        .with_min_inner_size([660.0, 320.0])
        .with_icon(icon);
    // Démo : la fenêtre ne prend pas le focus (captures d'écran en arrière-plan).
    #[cfg(debug_assertions)]
    let viewport = viewport.with_active(std::env::var_os("VALO_DEMO").is_none());
    let mut options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    if demo_mode() {
        // Réglages par défaut, enregistrés à part : les tiens ne bougent pas.
        options.persistence_path =
            Some(std::env::temp_dir().join("valo-tracker-demo").join("app.ron"));
    }

    eframe::run_native(
        "Valo Tracker",
        options,
        Box::new(move |cc| {
            #[allow(unused_mut)]
            let mut settings: Settings = cc
                .storage
                .and_then(|s| eframe::get_value(s, ui::SETTINGS_KEY))
                .unwrap_or_default();
            // Démo en anglais, pour les captures : `$env:VALO_DEMO_LANG="en"`.
            #[cfg(debug_assertions)]
            if let Ok(lang) = std::env::var("VALO_DEMO_LANG") {
                settings.language = if lang == "en" {
                    i18n::Language::English
                } else {
                    i18n::Language::French
                };
            }
            i18n::set(settings.language);
            let (commands, receiver) = tokio::sync::mpsc::unbounded_channel();
            let app = ui::TrackerApp::new(cc, shared.clone(), commands, settings.clone());

            #[cfg(debug_assertions)]
            if let Some(demo) = std::env::var_os("VALO_DEMO") {
                let mut snap = tracker::demo_snapshot();
                if demo == "recap" {
                    // Hors partie : le récap de la dernière partie s'affiche.
                    snap.game = None;
                    snap.status = t!("En attente d'une partie…", "Waiting for a match…").to_string();
                }
                if demo == "pregame" {
                    tracker::demo_agent_select(&mut snap);
                }
                if demo == "detail" {
                    snap.detail = Some(tracker::demo_detail(&snap));
                }
                *shared.lock().expect("état partagé") = snap;
                demo_images(shared.clone(), cc.egui_ctx.clone());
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

/// `$env:VALO_DEMO` : fausses données, version debug seulement.
pub fn demo_mode() -> bool {
    cfg!(debug_assertions) && std::env::var_os("VALO_DEMO").is_some()
}

/// Démo : les vraies images du jeu, téléchargées à côté (dossier de la démo).
#[cfg(debug_assertions)]
fn demo_images(shared: Shared, ctx: egui::Context) {
    std::thread::spawn(move || {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
            return;
        };
        runtime.block_on(async {
            let http = reqwest::Client::new();
            if let (Ok(content), Some(dir)) = (content::Content::fetch(&http).await, images::dir()) {
                images::download_missing(&http, &dir, content.images()).await;
            }
        });
        if let Ok(mut s) = shared.lock() {
            s.images_version += 1;
        }
        ctx.request_repaint();
    });
}

/// Thread de fond : un petit runtime tokio mono-thread suffit.
fn run_worker(
    shared: Shared,
    ctx: egui::Context,
    commands: UnboundedReceiver<Command>,
    settings: Settings,
) {
    let fail = |msg: String| {
        journal::error(&msg);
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
        Err(e) => return fail(tf!("démarrage impossible : {e}", "cannot start: {e}")),
    };
    let notify_ctx = ctx.clone();
    let notify = Box::new(move || notify_ctx.request_repaint());
    match Tracker::new(shared.clone(), notify, commands, settings) {
        Ok(tracker) => runtime.block_on(tracker.run()),
        Err(e) => fail(tf!("démarrage impossible : {e:#}", "cannot start: {e:#}")),
    }
}
