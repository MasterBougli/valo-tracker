//! Fenêtre : onglets Partie en cours, Mes parties, Progression, Mes comptes et Paramètres.
//! Ne se redessine que quand les données changent ou que la souris bouge.

use crate::advanced::AdvancedLine;
use crate::content::{Content, queue_name, tier_group, tier_name};
use crate::encounters::Met;
use crate::history::{self, OwnMatch, Outcome, RrChange, RrPoint, Session};
use crate::platform;
use crate::settings::{HISTORY_CHOICES, LIVE_MATCH_CHOICES, QueueFilter, Settings, ToggleKey};
use crate::smurf;
use crate::stats::{Aggregate, PlayerStats, Rank};
use crate::tracker::{
    Command, GameView, Load, OwnView, Phase, PlayerRow, Recap, Shared, Snapshot, UpdateCheck,
};

use crate::tray::{Tray, TrayAction};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, Ui,
    ViewportCommand, WindowLevel, pos2, vec2,
};

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

mod accounts_tab;
mod badges;
mod chart;
mod detail;
mod insights;
mod live;
mod my_matches;
mod pictures;
mod progress;
mod recap;
mod settings_tab;
mod widgets;

use badges::*;
use chart::*;
use insights::*;
use my_matches::*;
use pictures::*;
use recap::*;
use widgets::*;

pub const SETTINGS_KEY: &str = "settings";

const ACCENT: Color32 = Color32::from_rgb(255, 196, 0);

const ERROR: Color32 = Color32::from_rgb(230, 90, 90);

const WIN: Color32 = Color32::from_rgb(90, 190, 120);

const LOSS: Color32 = Color32::from_rgb(230, 90, 90);

const SMURF: Color32 = Color32::from_rgb(240, 160, 60);

/// Badge « était avec / contre toi ».
const MET: Color32 = Color32::from_rgb(110, 200, 215);

/// Badge « groupe ».
const GROUP: Color32 = Color32::from_rgb(180, 160, 235);

const RELEASES_URL: &str = "https://github.com/MasterBougli/valo-tracker/releases/latest";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Live,
    History,
    Progress,
    Accounts,
    Settings,
}

pub struct TrackerApp {
    shared: Shared,
    commands: UnboundedSender<Command>,
    settings: Settings,
    tab: Tab,
    /// Mode affiché dans « Mes parties » et « Progression ».
    filter: QueueFilter,
    recap_hidden: Option<String>,
    autostart: bool,
    autostart_error: Option<String>,
    tray: Option<Tray>,
    show_requested: Arc<AtomicBool>,
    hidden: bool,
    quitting: bool,
    applied_on_top: Option<bool>,
    /// Raccourci clavier actif, et celui demandé la dernière fois.
    hotkey: Option<platform::Hotkey>,
    hotkey_applied: Option<ToggleKey>,
    hotkey_error: Option<String>,
    toggle_requested: Arc<AtomicBool>,
    /// Sélection d'agent déjà signalée (une seule alerte par sélection).
    alerted_pregame: Option<String>,
    /// Version dont l'avis a été fermé (« plus tard ») : une plus récente le rouvre.
    update_dismissed: Option<String>,
    /// Partie dont la fenêtre « détail » est ouverte.
    detail_open: Option<String>,
    /// Démo : position de défilement imposée (`$env:VALO_DEMO_SCROLL`), pour les captures.
    demo_scroll: Option<f32>,
}

impl TrackerApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        shared: Shared,
        commands: UnboundedSender<Command>,
        settings: Settings,
    ) -> Self {
        let ctx = cc.egui_ctx.clone();
        // Les couleurs des rangs sont pensées pour un fond sombre.
        ctx.set_theme(egui::Theme::Dark);

        // Un deuxième lancement (ou le programme de surveillance) demande de s'afficher.
        let show_requested = Arc::new(AtomicBool::new(false));
        if !crate::demo_mode() {
            let (flag, wake) = (show_requested.clone(), ctx.clone());
            platform::listen_show_requests(move || {
                flag.store(true, Ordering::Relaxed);
                wake.request_repaint();
            });
        }

        // Démo : onglet de départ (`$env:VALO_DEMO="progress"`), version debug seulement.
        #[cfg(debug_assertions)]
        let tab = match std::env::var("VALO_DEMO").as_deref() {
            Ok("history" | "detail") => Tab::History,
            Ok("progress") => Tab::Progress,
            Ok("accounts") => Tab::Accounts,
            Ok("settings") => Tab::Settings,
            _ => Tab::Live,
        };
        #[cfg(not(debug_assertions))]
        let tab = Tab::Live;

        Self {
            shared,
            commands,
            settings,
            tab,
            filter: QueueFilter::Competitive,
            recap_hidden: None,
            autostart: platform::autostart_enabled(),
            autostart_error: None,
            tray: Tray::new(&ctx).ok(),
            show_requested,
            hidden: false,
            quitting: false,
            applied_on_top: None,
            hotkey: None,
            hotkey_applied: None,
            hotkey_error: None,
            toggle_requested: Arc::new(AtomicBool::new(false)),
            alerted_pregame: None,
            update_dismissed: None,
            // Démo : la fenêtre de détail de la dernière partie.
            detail_open: (cfg!(debug_assertions) && std::env::var("VALO_DEMO").as_deref() == Ok("detail"))
                .then(|| "demo-0".to_string()),
            demo_scroll: std::env::var("VALO_DEMO_SCROLL")
                .ok()
                .filter(|_| cfg!(debug_assertions))
                .and_then(|v| v.parse().ok()),
        }
    }

    /// (Ré)enregistre le raccourci clavier quand le réglage change.
    fn apply_hotkey(&mut self, ctx: &egui::Context) {
        let wanted = self.settings.toggle_key;
        if self.hotkey_applied == Some(wanted) {
            return;
        }
        self.hotkey_applied = Some(wanted);
        // L'ancien d'abord : il libère la combinaison.
        self.hotkey = None;
        self.hotkey_error = None;
        // La démo ne prend pas de raccourci à l'app lancée à côté.
        let Some((mods, key)) = wanted.binding().filter(|_| !crate::demo_mode()) else {
            return;
        };
        let (flag, wake) = (self.toggle_requested.clone(), ctx.clone());
        match platform::Hotkey::register(mods, key, move || {
            flag.store(true, Ordering::Relaxed);
            wake.request_repaint();
        }) {
            Ok(h) => self.hotkey = Some(h),
            Err(e) => {
                let msg = format!("{e:#}");
                crate::journal::error(&format!("Raccourci : {msg}"));
                self.hotkey_error = Some(msg);
            }
        }
    }

    /// Raccourci : affiche la fenêtre si elle est cachée ou derrière, sinon la cache.
    fn toggle_window(&mut self, ctx: &egui::Context) {
        let minimized = ctx.input(|i| i.viewport().minimized).unwrap_or(false);
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        if self.hidden || minimized || !focused {
            self.show_window(ctx);
        } else if self.tray.is_some() {
            self.hide_window(ctx);
        } else {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
    }

    /// Son et barre des tâches qui clignote, une fois par sélection d'agent.
    /// Ne prend jamais le focus : le jeu reste au premier plan.
    fn alert_on_agent_select(&mut self, ctx: &egui::Context) {
        let pregame = self.shared.lock().ok().and_then(|s| {
            s.game
                .as_ref()
                .filter(|g| g.phase == Phase::AgentSelect)
                .map(|g| g.match_id.clone())
        });
        let Some(id) = pregame else { return };
        if self.alerted_pregame.as_deref() == Some(id.as_str()) {
            return;
        }
        self.alerted_pregame = Some(id);
        if self.settings.alert_agent_select && !crate::demo_mode() {
            platform::alert_sound();
            if !self.hidden {
                ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Informational,
                ));
            }
        }
    }

    fn show_window(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    fn hide_window(&mut self, ctx: &egui::Context) {
        self.hidden = true;
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
    }
}

impl eframe::App for TrackerApp {
    /// Appelée aussi quand la fenêtre est cachée dans la zone de notification.
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.show_requested.swap(false, Ordering::Relaxed) {
            self.show_window(ctx);
        }
        self.apply_hotkey(ctx);
        if self.toggle_requested.swap(false, Ordering::Relaxed) {
            self.toggle_window(ctx);
        }
        self.alert_on_agent_select(ctx);
        if let Some(tray) = self.tray.as_mut() {
            tray.sync_language();
        }
        while let Some(action) = self.tray.as_ref().and_then(Tray::next_action) {
            match action {
                TrayAction::Toggle if !self.hidden => self.hide_window(ctx),
                TrayAction::Toggle | TrayAction::Show => self.show_window(ctx),
                TrayAction::Quit if self.hidden => {
                    // Fenêtre cachée : on ne compte pas sur eframe pour fermer une
                    // fenêtre invisible. On enregistre, on retire l'icône et on quitte.
                    if let Some(storage) = frame.storage_mut() {
                        eframe::App::save(self, storage);
                        storage.flush();
                    }
                    self.tray = None;
                    std::process::exit(0);
                }
                TrayAction::Quit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && self.settings.close_to_tray && self.tray.is_some() && !self.quitting {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.hide_window(ctx);
        }
        if self.applied_on_top != Some(self.settings.always_on_top) {
            self.applied_on_top = Some(self.settings.always_on_top);
            let level = if self.settings.always_on_top {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            };
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let snap = self
            .shared
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        let before = self.settings.clone();
        pictures::sync(self.settings.show_images, snap.images_version);

        egui::Panel::top("tabs").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading("Valo Tracker");
                ui.add_space(12.0);
                ui.selectable_value(&mut self.tab, Tab::Live, t!("Partie en cours", "Live match"));
                ui.selectable_value(&mut self.tab, Tab::History, t!("Mes parties", "My matches"));
                ui.selectable_value(&mut self.tab, Tab::Progress, t!("Progression", "Progress"));
                ui.selectable_value(&mut self.tab, Tab::Accounts, t!("Mes comptes", "My accounts"));
                ui.selectable_value(&mut self.tab, Tab::Settings, t!("Paramètres", "Settings"));
            });
            if let Some(err) = &snap.error {
                ui.colored_label(ERROR, err);
            }
            let new_version = snap
                .update
                .available()
                .filter(|v| self.update_dismissed.as_deref() != Some(*v));
            if let Some(version) = new_version {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tf!(
                            "Nouvelle version {version} disponible :",
                            "New version {version} available:"
                        ))
                        .color(ACCENT),
                    );
                    ui.hyperlink_to(t!("télécharger", "download"), RELEASES_URL);
                    if ui.small_button(t!("plus tard", "later")).clicked() {
                        self.update_dismissed = Some(version.to_string());
                    }
                });
            }
            ui.add_space(4.0);
        });

        egui::Panel::bottom("footer").show(ui, |ui| {
            ui.small(self.footer());
        });

        egui::CentralPanel::default().show(ui, |ui| match self.tab {
            Tab::Live => self.live_tab(ui, &snap),
            Tab::History => self.history_tab(ui, &snap),
            Tab::Progress => self.progress_tab(ui, &snap),
            Tab::Accounts => self.accounts_tab(ui, &snap),
            Tab::Settings => self.settings_tab(ui, &snap),
        });
        self.detail_window(ui.ctx(), &snap);

        if self.settings != before {
            // Le fil de fond est peut-être arrêté (mode démo) : rien à faire alors.
            let _ = self.commands.send(Command::Settings(self.settings.clone()));
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, SETTINGS_KEY, &self.settings);
    }
}

// ---------- Partie en cours ----------

impl TrackerApp {
    fn footer(&self) -> String {
        match self.tab {
            Tab::Live => tf!(
                "Stats : moyenne de ses {} dernières parties ({}). Les joueurs qui masquent leur nom \
                 restent masqués : rien n'est récupéré à leur sujet.",
                "Stats: average of their last {} matches ({}). Players who hide their name \
                 stay hidden: nothing is fetched about them.",
                self.settings.live_matches,
                self.settings.live_queue.label().to_lowercase()
            ),
            Tab::History | Tab::Progress => t!(
                "Tes parties sont gardées sur ce PC (%LOCALAPPDATA%\\valo-tracker) : \
                 seulement ta propre ligne, pas les stats des autres joueurs.",
                "Your matches are kept on this PC (%LOCALAPPDATA%\\valo-tracker): \
                 only your own row, not other players' stats."
            )
            .to_string(),
            Tab::Accounts => t!(
                "Tes comptes vus sur ce PC. Tout reste sur ce PC : aucun mot de passe ni session \
                 n'est lu, rien n'est envoyé ailleurs.",
                "Your accounts seen on this PC. Everything stays on this PC: no password or session \
                 is read, nothing is sent anywhere else."
            )
            .to_string(),
            Tab::Settings => format!("Valo Tracker {}", env!("CARGO_PKG_VERSION")),
        }
    }
}
