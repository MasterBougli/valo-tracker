//! Fenêtre : onglets Partie en cours, Mes parties, Progression et Paramètres.
//! Ne se redessine que quand les données changent ou que la souris bouge.

use crate::content::{Content, queue_name, tier_group, tier_name};
use crate::history::{self, OwnMatch, Outcome, RrChange, RrPoint};
use crate::platform;
use crate::settings::{HISTORY_CHOICES, LIVE_MATCH_CHOICES, QueueFilter, Settings};
use crate::smurf;
use crate::stats::{Aggregate, Rank};
use crate::tracker::{Command, GameView, Load, OwnView, PlayerRow, Recap, Shared, Snapshot};
use crate::tray::{Tray, TrayAction};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, Ui,
    ViewportCommand, WindowLevel, pos2, vec2,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

pub const SETTINGS_KEY: &str = "settings";

const ACCENT: Color32 = Color32::from_rgb(255, 196, 0);
const ERROR: Color32 = Color32::from_rgb(230, 90, 90);
const WIN: Color32 = Color32::from_rgb(90, 190, 120);
const LOSS: Color32 = Color32::from_rgb(230, 90, 90);
const SMURF: Color32 = Color32::from_rgb(240, 160, 60);
/// Couleur de la courbe de RR (contraste ≥ 3:1 sur le fond sombre).
const SERIES: Color32 = Color32::from_rgb(0x33, 0x8c, 0xed);
const MAX_HISTORY_ROWS: usize = 100;

const FULL_COLUMNS: [&str; 10] = [
    "Agent", "Joueur", "Rang", "Meilleur", "K / D / A", "K/D", "%HS", "ACS", "Victoires", "Parties",
];
const COMPACT_COLUMNS: [&str; 5] = ["Agent", "Joueur", "Rang", "K/D", "%HS"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Live,
    History,
    Progress,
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
        let (flag, wake) = (show_requested.clone(), ctx.clone());
        platform::listen_show_requests(move || {
            flag.store(true, Ordering::Relaxed);
            wake.request_repaint();
        });

        // Démo : onglet de départ (`$env:VALO_DEMO="progress"`), version debug seulement.
        #[cfg(debug_assertions)]
        let tab = match std::env::var("VALO_DEMO").as_deref() {
            Ok("history") => Tab::History,
            Ok("progress") => Tab::Progress,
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

        egui::Panel::top("tabs").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading("Valo Tracker");
                ui.add_space(12.0);
                ui.selectable_value(&mut self.tab, Tab::Live, "Partie en cours");
                ui.selectable_value(&mut self.tab, Tab::History, "Mes parties");
                ui.selectable_value(&mut self.tab, Tab::Progress, "Progression");
                ui.selectable_value(&mut self.tab, Tab::Settings, "Paramètres");
                if let Some(g) = snap.game.as_ref().filter(|_| self.tab == Tab::Live) {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(format!("{} · {}", g.map, g.mode));
                    });
                }
            });
            if let Some(err) = &snap.error {
                ui.colored_label(ERROR, err);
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
            Tab::Settings => self.settings_tab(ui),
        });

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
            Tab::Live => format!(
                "Stats : moyenne de ses {} dernières parties ({}). Les joueurs qui masquent leur nom \
                 restent masqués : rien n'est récupéré à leur sujet.",
                self.settings.live_matches,
                self.settings.live_queue.label().to_lowercase()
            ),
            Tab::History | Tab::Progress => {
                "Tes parties sont gardées sur ce PC (%LOCALAPPDATA%\\valo-tracker) : \
                 seulement ta propre ligne, rien sur les autres joueurs."
                    .to_string()
            }
            Tab::Settings => format!("Valo Tracker {}", env!("CARGO_PKG_VERSION")),
        }
    }

    fn live_tab(&mut self, ui: &mut Ui, snap: &Snapshot) {
        let Some(game) = &snap.game else {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| ui.label(RichText::new(&snap.status).size(16.0)));
            let recap = snap
                .recap
                .as_ref()
                .filter(|r| self.recap_hidden.as_deref() != Some(r.record.match_id.as_str()));
            if let Some(recap) = recap {
                ui.add_space(24.0);
                let hide = recap_card(ui, recap, &snap.content);
                if hide {
                    self.recap_hidden = Some(recap.record.match_id.clone());
                }
            }
            return;
        };
        egui::ScrollArea::vertical().show(ui, |ui| self.show_game(ui, game));
    }

    fn show_game(&self, ui: &mut Ui, game: &GameView) {
        let mut teams: Vec<&str> = game.players.iter().map(|p| p.team.as_str()).collect();
        teams.dedup();
        let all: Vec<&PlayerRow> = game.players.iter().collect();
        let sections: Vec<(&str, Vec<&PlayerRow>)> = if teams.len() > 2 {
            // Combat à mort : chacun pour soi.
            vec![("Joueurs", all)]
        } else {
            let (mine, others) = all.into_iter().partition(|p| p.team == game.my_team);
            vec![("Ton équipe", mine), ("Adversaires", others)]
        };
        let columns: &[&str] = if self.settings.compact {
            &COMPACT_COLUMNS
        } else {
            &FULL_COLUMNS
        };

        // Une seule grille pour que les colonnes des deux équipes restent alignées.
        egui::Grid::new("players")
            .num_columns(columns.len())
            .spacing([16.0, 6.0])
            .min_col_width(32.0)
            .show(ui, |ui| {
                for (title, rows) in sections.iter().filter(|(_, rows)| !rows.is_empty()) {
                    ui.label(RichText::new(*title).strong().size(15.0));
                    ui.end_row();
                    for c in columns {
                        ui.label(RichText::new(*c).weak());
                    }
                    ui.end_row();
                    for row in rows {
                        self.player_row(ui, row);
                        ui.end_row();
                    }
                }
            });
    }

    fn player_row(&self, ui: &mut Ui, r: &PlayerRow) {
        let compact = self.settings.compact;
        ui.label(&r.agent);

        if r.hidden {
            ui.label(RichText::new("Masqué").italics().weak());
        } else {
            cell(ui, &r.name, |ui, name| {
                ui.horizontal(|ui| {
                    let text = RichText::new(name);
                    ui.label(if r.is_me { text.strong().color(ACCENT) } else { text });
                    if let Some(reasons) = self.smurf_reasons(r) {
                        smurf_badge(ui, &reasons);
                    }
                });
            });
        }

        cell(ui, &r.rank, |ui, rank| {
            ui.label(RichText::new(rank_label(rank)).color(tier_color(rank.tier)));
        });
        if !compact {
            cell(ui, &r.rank, peak_label);
            cell(ui, &r.stats, |ui, agg| match agg.average_kda() {
                Some((k, d, a)) => {
                    ui.label(format!("{k:.1} / {d:.1} / {a:.1}"));
                }
                None => {
                    ui.label(RichText::new("aucune partie").weak());
                }
            });
        }
        cell(ui, &r.stats, |ui, agg| stat(ui, agg.kd().map(|kd| format!("{kd:.2}"))));
        cell(ui, &r.stats, |ui, agg| {
            stat(ui, agg.headshot_percent().map(|hs| format!("{hs:.0} %")))
        });
        if !compact {
            cell(ui, &r.stats, |ui, agg| stat(ui, agg.acs().map(|acs| format!("{acs:.0}"))));
            cell(ui, &r.stats, |ui, agg| {
                stat(ui, agg.win_rate().map(|wr| format!("{wr:.0} %")))
            });
            cell(ui, &r.stats, |ui, agg: &Aggregate| {
                ui.label(agg.matches.to_string());
            });
        }
    }

    /// Jamais pour toi ni pour un joueur masqué ; pas avec « Tous les modes »
    /// (le combat à mort fausserait les stats).
    fn smurf_reasons(&self, r: &PlayerRow) -> Option<Vec<String>> {
        if !self.settings.show_smurf
            || r.is_me
            || r.hidden
            || self.settings.live_queue == QueueFilter::All
        {
            return None;
        }
        let rank = r.rank.ready()?;
        let stats = r.stats.ready()?;
        smurf::assess(rank.tier, r.account_level, stats)
    }
}

fn smurf_badge(ui: &mut Ui, reasons: &[String]) {
    let badge = RichText::new("smurf ?").small().color(SMURF);
    ui.label(badge).on_hover_ui(|ui| {
        ui.label(RichText::new("Joue nettement au-dessus de son rang").strong());
        for r in reasons {
            ui.label(format!("• {r}"));
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Estimation sur quelques parties, pas une preuve. \
                 Ça peut aussi être un joueur qui progresse vite ou qui revient.",
            )
            .weak(),
        );
    });
}

fn peak_label(ui: &mut Ui, rank: &Rank) {
    if rank.peak_hidden {
        ui.label(RichText::new("caché").weak())
            .on_hover_text("Ce joueur cache son badge de rang d'acte.");
        return;
    }
    match rank.peak_tier {
        Some(t) => ui.label(RichText::new(tier_name(t)).color(tier_color(t))),
        None => ui.label(RichText::new("—").weak()),
    };
}

/// Récap de ta dernière partie. Renvoie `true` si on clique sur « Masquer ».
fn recap_card(ui: &mut Ui, recap: &Recap, content: &Content) -> bool {
    let m = &recap.record;
    let base = &recap.baseline;
    let mut hide = false;
    egui::Frame::group(ui.style()).inner_margin(12.0).show(ui, |ui| {
        ui.set_max_width(520.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Ta dernière partie").strong().size(15.0));
            let (text, color) = outcome_text(m);
            ui.label(RichText::new(text).strong().color(color));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Masquer").clicked() {
                    hide = true;
                }
            });
        });
        ui.label(
            RichText::new(format!(
                "{} · {} · {} · {}",
                content.map_name(&m.map_id),
                content.agent_name(&m.agent_id),
                queue_name(&m.queue_id, m.custom),
                history::relative_time(m.start_millis, history::now_millis())
            ))
            .weak(),
        );
        ui.add_space(8.0);

        let current = Aggregate::of([&m.line]);
        let compare = base.matches > 0;
        egui::Grid::new("recap")
            .num_columns(3)
            .spacing([28.0, 4.0])
            .show(ui, |ui| {
                ui.label("");
                ui.label(RichText::new("Cette partie").weak());
                if compare {
                    ui.label(
                        RichText::new(format!("Ta moyenne ({} parties)", base.matches)).weak(),
                    );
                }
                ui.end_row();

                let (k, d, a) = (m.line.kills, m.line.deaths, m.line.assists);
                ui.label("K / D / A");
                ui.label(format!("{k} / {d} / {a}"));
                if let Some((bk, bd, ba)) = base.average_kda().filter(|_| compare) {
                    ui.label(format!("{bk:.1} / {bd:.1} / {ba:.1}"));
                }
                ui.end_row();

                // (libellé, cette partie, moyenne, décimales, unité)
                let rows = [
                    ("K/D", current.kd(), base.kd(), 2usize, ""),
                    ("%HS", current.headshot_percent(), base.headshot_percent(), 0, " %"),
                    ("ACS", current.acs(), base.acs(), 0, ""),
                    ("Dégâts / manche", current.adr(), base.adr(), 0, ""),
                ];
                for (label, value, average, decimals, unit) in rows {
                    let Some(value) = value else { continue };
                    ui.label(label);
                    ui.horizontal(|ui| {
                        ui.label(format!("{value:.decimals$}{unit}"));
                        if let Some(avg) = average.filter(|_| compare) {
                            // Écart arrondi comme la valeur affichée ; rien si c'est 0.
                            let factor = 10f32.powi(decimals as i32);
                            let diff = ((value - avg) * factor).round() / factor;
                            if diff != 0.0 {
                                let color = if diff > 0.0 { WIN } else { LOSS };
                                ui.label(
                                    RichText::new(format!("({diff:+.decimals$})"))
                                        .small()
                                        .color(color),
                                );
                            }
                        }
                    });
                    if compare {
                        ui.label(
                            average
                                .map(|v| format!("{v:.decimals$}{unit}"))
                                .unwrap_or_else(|| "—".to_string()),
                        );
                    }
                    ui.end_row();
                }

                if let Some(rr) = m.rr {
                    let (text, color) = rr_earned(&rr);
                    ui.label("RR");
                    ui.label(RichText::new(text).strong().color(color));
                    ui.label(rr_transition(&rr));
                    ui.end_row();
                }
            });
    });
    hide
}

// ---------- Mes parties ----------

impl TrackerApp {
    fn mode_filter(&mut self, ui: &mut Ui) {
        egui::ComboBox::from_id_salt("history_mode")
            .selected_text(self.filter.label())
            .show_ui(ui, |ui| {
                for q in QueueFilter::ALL {
                    ui.selectable_value(&mut self.filter, q, q.label());
                }
            });
    }

    fn history_tab(&mut self, ui: &mut Ui, snap: &Snapshot) {
        let own = &snap.own;
        let filtered: Vec<&OwnMatch> = own
            .matches
            .iter()
            .filter(|m| self.filter.accepts(&m.queue_id) && !m.custom)
            .collect();

        ui.horizontal(|ui| {
            self.mode_filter(ui);
            self.refresh_button(ui, own);
            let total = Aggregate::of(filtered.iter().map(|m| &m.line));
            if total.matches > 0 {
                ui.label(summary_line(&total));
            }
        });
        if let Some(err) = &own.error {
            ui.colored_label(ERROR, format!("Mise à jour incomplète : {err}"));
        }
        ui.add_space(6.0);

        if filtered.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(if own.loading {
                    "Chargement de tes parties…"
                } else {
                    "Aucune partie pour l'instant. Lance le Riot Client : l'historique se charge hors partie."
                })
            });
            return;
        }
        // L'affichage « il y a 5 min » reste juste sans redessiner en continu.
        ui.ctx().request_repaint_after(Duration::from_secs(60));
        let now = history::now_millis();
        let content = &snap.content;
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("history")
                .num_columns(10)
                .spacing([16.0, 5.0])
                .striped(true)
                .show(ui, |ui| {
                    for c in [
                        "Quand", "Mode", "Carte", "Agent", "Résultat", "K / D / A", "K/D", "%HS",
                        "ACS", "RR",
                    ] {
                        ui.label(RichText::new(c).weak());
                    }
                    ui.end_row();
                    for m in filtered.iter().take(MAX_HISTORY_ROWS) {
                        history_row(ui, m, content, now);
                        ui.end_row();
                    }
                });
            if filtered.len() > MAX_HISTORY_ROWS {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("Les {MAX_HISTORY_ROWS} plus récentes sont affichées."))
                        .weak(),
                );
            }
        });
    }

    fn refresh_button(&self, ui: &mut Ui, own: &OwnView) {
        if own.loading {
            ui.spinner();
            return;
        }
        if ui
            .button("Rafraîchir")
            .on_hover_text("Se fait hors partie, dans les secondes qui suivent.")
            .clicked()
        {
            let _ = self.commands.send(Command::RefreshHistory);
        }
    }
}

fn history_row(ui: &mut Ui, m: &OwnMatch, content: &Content, now: u64) {
    ui.label(history::relative_time(m.start_millis, now));
    ui.label(queue_name(&m.queue_id, m.custom));
    ui.label(content.map_name(&m.map_id));
    ui.label(content.agent_name(&m.agent_id));
    let (text, color) = outcome_text(m);
    ui.label(RichText::new(text).color(color));
    let l = &m.line;
    ui.label(format!("{} / {} / {}", l.kills, l.deaths, l.assists));
    let agg = Aggregate::of([l]);
    stat(ui, agg.kd().map(|kd| format!("{kd:.2}")));
    stat(ui, agg.headshot_percent().map(|hs| format!("{hs:.0} %")));
    stat(ui, agg.acs().map(|acs| format!("{acs:.0}")));
    match m.rr {
        Some(rr) => {
            let (text, color) = rr_earned(&rr);
            ui.label(RichText::new(text).color(color))
                .on_hover_text(rr_transition(&rr));
        }
        None => {
            ui.label(RichText::new("—").weak());
        }
    }
}

fn summary_line(total: &Aggregate) -> String {
    let mut parts = vec![format!(
        "{} partie{}",
        total.matches,
        if total.matches > 1 { "s" } else { "" }
    )];
    if let Some(wr) = total.win_rate() {
        parts.push(format!("{wr:.0} % de victoires"));
    }
    if let Some(kd) = total.kd() {
        parts.push(format!("K/D {kd:.2}"));
    }
    if let Some(hs) = total.headshot_percent() {
        parts.push(format!("%HS {hs:.0} %"));
    }
    if let Some(acs) = total.acs() {
        parts.push(format!("ACS {acs:.0}"));
    }
    parts.join(" · ")
}

// ---------- Progression ----------

impl TrackerApp {
    fn progress_tab(&mut self, ui: &mut Ui, snap: &Snapshot) {
        let own = &snap.own;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal(|ui| match own.rank {
                Some(rank) => {
                    ui.label(RichText::new("Rang actuel").weak());
                    ui.label(
                        RichText::new(rank_label(&rank))
                            .strong()
                            .size(16.0)
                            .color(tier_color(rank.tier)),
                    );
                    if let Some(peak) = rank.peak_tier {
                        ui.add_space(16.0);
                        ui.label(RichText::new("Meilleur rang de l'acte").weak());
                        ui.label(RichText::new(tier_name(peak)).strong().color(tier_color(peak)));
                    }
                }
                None if own.loading => {
                    ui.spinner();
                }
                None => {
                    ui.label(RichText::new("Rang pas encore chargé.").weak());
                }
            });
            ui.add_space(10.0);

            let points = history::rr_curve(own.matches.iter(), own.act.as_deref());
            let title = if own.act.is_some() {
                "Tes RR sur l'acte en cours"
            } else {
                "Tes RR (parties classées)"
            };
            ui.label(RichText::new(title).strong());
            if points.len() >= 2 {
                rr_chart(ui, &points);
                ui.label(
                    RichText::new(format!(
                        "{} parties classées. Le détail partie par partie est dans « Mes parties ».",
                        points.len()
                    ))
                    .small()
                    .weak(),
                );
            } else {
                ui.label(
                    RichText::new("Joue au moins deux parties classées dans l'acte pour voir la courbe.")
                        .weak(),
                );
            }
            ui.add_space(14.0);

            ui.horizontal(|ui| {
                ui.label(RichText::new("Par agent et par carte").strong());
                self.mode_filter(ui);
            });
            let filtered: Vec<&OwnMatch> = own
                .matches
                .iter()
                .filter(|m| self.filter.accepts(&m.queue_id) && !m.custom)
                .collect();
            if filtered.is_empty() {
                ui.label(RichText::new("Aucune partie dans ce mode.").weak());
                return;
            }
            let content = &snap.content;
            let agents = history::group_by(filtered.iter().copied(), |m| &m.agent_id);
            let maps = history::group_by(filtered.iter().copied(), |m| &m.map_id);
            ui.columns(2, |cols| {
                group_table(&mut cols[0], "agents", "Agent", &agents, |id| content.agent_name(id));
                group_table(&mut cols[1], "maps", "Carte", &maps, |id| content.map_name(id));
            });
        });
    }
}

fn group_table(
    ui: &mut Ui,
    id: &str,
    title: &str,
    groups: &[(String, Aggregate)],
    name: impl Fn(&str) -> String,
) {
    egui::Grid::new(id)
        .num_columns(6)
        .spacing([14.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            for c in [title, "Parties", "Victoires", "K/D", "%HS", "ACS"] {
                ui.label(RichText::new(c).weak());
            }
            ui.end_row();
            for (key, agg) in groups {
                ui.label(name(key));
                ui.label(agg.matches.to_string());
                stat(ui, agg.win_rate().map(|wr| format!("{wr:.0} %")));
                stat(ui, agg.kd().map(|kd| format!("{kd:.2}")));
                stat(ui, agg.headshot_percent().map(|hs| format!("{hs:.0} %")));
                stat(ui, agg.acs().map(|acs| format!("{acs:.0}")));
                ui.end_row();
            }
        });
}

/// Nom de la bande de 100 points qui commence à `base` (voir `history::ladder_value`).
fn band_label(base: i64) -> String {
    if base < 2100 {
        tier_name(3 + (base / 100) as u32)
    } else {
        format!("Immortel+ {} RR", base - 2100)
    }
}

/// Courbe de RR : une ligne, un point au bout avec son étiquette, des bandes
/// horizontales par rang, et une ligne verticale + infobulle au survol.
fn rr_chart(ui: &mut Ui, points: &[RrPoint]) {
    let height = 220.0;
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    let text_color = visuals.text_color();
    let weak = visuals.weak_text_color();
    let grid = visuals.widgets.noninteractive.bg_stroke.color;
    let surface = visuals.panel_fill;
    let font = FontId::proportional(12.0);
    let small = FontId::proportional(11.0);

    let last = points[points.len() - 1];
    let end_text = rank_text(last.tier, last.rr);
    let end_galley = painter.layout_no_wrap(end_text, font.clone(), text_color);
    let plot = Rect::from_min_max(
        rect.min + vec2(86.0, 8.0),
        rect.max - vec2(end_galley.size().x + 18.0, 20.0),
    );

    let min_v = points.iter().map(|p| p.value).min().unwrap_or(0);
    let max_v = points.iter().map(|p| p.value).max().unwrap_or(0);
    let lo = (min_v / 100) * 100;
    let hi = (max_v / 100 + 1) * 100;
    let n = points.len();
    let x_of = |i: usize| plot.left() + i as f32 / (n - 1) as f32 * plot.width();
    let y_of = |v: i64| plot.bottom() - (v - lo) as f32 / (hi - lo) as f32 * plot.height();

    // Bandes de rang : traits fins et discrets, nom du rang dans sa bande.
    let bands = ((hi - lo) / 100) as usize;
    let step = bands.div_ceil(8).max(1);
    for (i, base) in (lo..=hi).step_by(100).enumerate() {
        let y = y_of(base);
        painter.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, grid));
        if base < hi && i % step == 0 {
            painter.text(
                pos2(plot.left() - 8.0, y_of(base + 50)),
                Align2::RIGHT_CENTER,
                band_label(base),
                font.clone(),
                weak,
            );
        }
    }

    let line: Vec<Pos2> = points
        .iter()
        .enumerate()
        .map(|(i, p)| pos2(x_of(i), y_of(p.value)))
        .collect();
    painter.line(line.clone(), Stroke::new(2.0, SERIES));

    let dot = |at: Pos2| painter.circle(at, 4.0, SERIES, Stroke::new(2.0, surface));
    let end = line[n - 1];
    dot(end);
    painter.galley(pos2(end.x + 10.0, end.y - end_galley.size().y / 2.0), end_galley, text_color);

    let now = history::now_millis();
    painter.text(
        pos2(plot.left(), plot.bottom() + 4.0),
        Align2::LEFT_TOP,
        history::relative_time(points[0].start_millis, now),
        small.clone(),
        weak,
    );
    painter.text(
        pos2(plot.right(), plot.bottom() + 4.0),
        Align2::RIGHT_TOP,
        history::relative_time(last.start_millis, now),
        small,
        weak,
    );

    // Survol : la ligne verticale se cale sur la partie la plus proche.
    let Some(pointer) = response.hover_pos() else {
        return;
    };
    let i = (((pointer.x - plot.left()) / plot.width()) * (n - 1) as f32)
        .round()
        .clamp(0.0, (n - 1) as f32) as usize;
    let at = line[i];
    painter.line_segment([pos2(at.x, plot.top()), pos2(at.x, plot.bottom())], Stroke::new(1.0, weak));
    dot(at);
    let p = points[i];
    response.on_hover_ui_at_pointer(|ui| {
        ui.label(RichText::new(rank_text(p.tier, p.rr)).strong());
        if p.placement {
            ui.label(RichText::new("placement").weak());
        } else {
            ui.label(RichText::new(format!("{:+} RR", p.earned)).color(rr_color(p.earned)));
        }
        ui.label(RichText::new(history::relative_time(p.start_millis, now)).weak());
    });
}

// ---------- Paramètres ----------

impl TrackerApp {
    fn settings_tab(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            let s = &mut self.settings;
            ui.label(RichText::new("Partie en cours").strong());
            ui.horizontal(|ui| {
                ui.label("Stats des joueurs sur leurs");
                egui::ComboBox::from_id_salt("live_matches")
                    .width(50.0)
                    .selected_text(s.live_matches.to_string())
                    .show_ui(ui, |ui| {
                        for n in LIVE_MATCH_CHOICES {
                            ui.selectable_value(&mut s.live_matches, n, n.to_string());
                        }
                    });
                ui.label("dernières parties en");
                egui::ComboBox::from_id_salt("live_queue")
                    .selected_text(s.live_queue.label())
                    .show_ui(ui, |ui| {
                        for q in QueueFilter::ALL {
                            ui.selectable_value(&mut s.live_queue, q, q.label());
                        }
                    });
            });
            ui.label(
                RichText::new("Plus de parties = stats plus fiables, mais chargement plus long.")
                    .small()
                    .weak(),
            );
            ui.checkbox(&mut s.compact, "Tableau compact (Agent, Joueur, Rang, K/D, %HS)");
            ui.checkbox(&mut s.show_smurf, "Signaler les « smurfs » probables")
                .on_hover_text(
                    "Badge « smurf ? » quand un joueur joue nettement au-dessus de son rang \
                     (K/D, ACS, %HS, victoires, niveau du compte s'il est visible). \
                     C'est une estimation, pas une preuve.",
                );
            ui.add_space(12.0);

            ui.label(RichText::new("Mes parties").strong());
            ui.horizontal(|ui| {
                ui.label("Récupérer mes");
                egui::ComboBox::from_id_salt("history_size")
                    .width(50.0)
                    .selected_text(s.history_size.to_string())
                    .show_ui(ui, |ui| {
                        for n in HISTORY_CHOICES {
                            ui.selectable_value(&mut s.history_size, n, n.to_string());
                        }
                    });
                ui.label("dernières parties à chaque mise à jour");
            });
            ui.horizontal(|ui| {
                if ui.button("Vider le cache").clicked() {
                    let _ = self.commands.send(Command::ClearHistoryCache);
                }
                ui.label(
                    RichText::new("Efface les parties gardées sur ce PC ; elles seront retéléchargées.")
                        .small()
                        .weak(),
                );
            });
            ui.add_space(12.0);

            ui.label(RichText::new("Fenêtre").strong());
            ui.checkbox(&mut s.always_on_top, "Toujours au premier plan");
            let tray_ok = self.tray.is_some();
            ui.add_enabled(
                tray_ok,
                egui::Checkbox::new(
                    &mut s.close_to_tray,
                    "Fermer la fenêtre la réduit dans la zone de notification",
                ),
            )
            .on_disabled_hover_text("Zone de notification indisponible.");
            let mut autostart = self.autostart;
            if ui
                .checkbox(&mut autostart, "Ouvrir automatiquement quand VALORANT démarre")
                .on_hover_text(
                    "Un petit programme sans fenêtre se lance avec Windows et ouvre le tracker \
                     au démarrage de VALORANT. Il s'arrête dès que tu décoches.",
                )
                .changed()
            {
                self.set_autostart(autostart);
            }
            if let Some(err) = &self.autostart_error {
                ui.colored_label(ERROR, err);
            }
            ui.add_space(12.0);

            ui.label(RichText::new("À propos").strong());
            ui.horizontal(|ui| {
                ui.label(format!("Valo Tracker {} ·", env!("CARGO_PKG_VERSION")));
                ui.hyperlink_to("code source", "https://github.com/MasterBougli/valo-tracker");
            });
            ui.label(
                RichText::new(
                    "Les joueurs qui masquent leur nom restent masqués. \
                     Rien n'est affiché pendant la sélection d'agent.",
                )
                .small()
                .weak(),
            );
        });
    }

    fn set_autostart(&mut self, enabled: bool) {
        let result = platform::set_autostart(enabled).and_then(|()| {
            if enabled {
                platform::spawn_watcher()?;
            }
            Ok(())
        });
        self.autostart = platform::autostart_enabled();
        self.autostart_error = result.err().map(|e| format!("{e:#}"));
    }
}

// ---------- Petites aides ----------

/// Affiche une valeur selon son état de chargement.
fn cell<T>(ui: &mut Ui, load: &Load<T>, ready: impl FnOnce(&mut Ui, &T)) {
    match load {
        Load::Ready(v) => ready(ui, v),
        Load::Pending => {
            ui.spinner();
        }
        Load::Failed(e) => {
            ui.label(RichText::new("erreur").color(ERROR)).on_hover_text(e);
        }
        Load::Hidden => {
            ui.label(RichText::new("—").weak());
        }
    }
}

fn stat(ui: &mut Ui, value: Option<String>) {
    match value {
        Some(v) => ui.label(v),
        None => ui.label(RichText::new("—").weak()),
    };
}

fn outcome_text(m: &OwnMatch) -> (String, Color32) {
    let (word, color) = match m.outcome {
        Outcome::Win => ("Victoire", WIN),
        Outcome::Loss => ("Défaite", LOSS),
        Outcome::Draw => ("Égalité", Color32::GRAY),
    };
    match m.score {
        Some((us, them)) => (format!("{word} {us}-{them}"), color),
        None => (word.to_string(), color),
    }
}

/// « +18 », « -12 », ou « placement » (0 RR, pas encore de rang).
fn rr_earned(rr: &RrChange) -> (String, Color32) {
    if rr.is_placement() {
        ("placement".to_string(), Color32::GRAY)
    } else {
        (format!("{:+}", rr.earned), rr_color(rr.earned))
    }
}

fn rr_transition(rr: &RrChange) -> String {
    format!(
        // La police par défaut d'egui n'a pas la flèche « → ».
        "{} -> {}",
        rank_text(rr.tier_before, rr.rr_before),
        rank_text(rr.tier_after, rr.rr_after)
    )
}

fn rr_color(earned: i64) -> Color32 {
    match earned {
        e if e > 0 => WIN,
        e if e < 0 => LOSS,
        _ => Color32::GRAY,
    }
}

fn rank_text(tier: u32, rr: i64) -> String {
    match tier_group(tier) {
        None => tier_name(tier),
        Some(_) => format!("{} · {} RR", tier_name(tier), rr),
    }
}

fn rank_label(rank: &Rank) -> String {
    rank_text(rank.tier, rank.ranked_rating)
}

fn tier_color(tier: u32) -> Color32 {
    match tier_group(tier) {
        Some(0) => Color32::from_rgb(140, 140, 140), // Fer
        Some(1) => Color32::from_rgb(176, 132, 90),  // Bronze
        Some(2) => Color32::from_rgb(200, 206, 210), // Argent
        Some(3) => Color32::from_rgb(230, 190, 70),  // Or
        Some(4) => Color32::from_rgb(70, 180, 200),  // Platine
        Some(5) => Color32::from_rgb(200, 130, 240), // Diamant
        Some(6) => Color32::from_rgb(70, 190, 120),  // Ascendant
        Some(7) => Color32::from_rgb(230, 80, 100),  // Immortel
        Some(_) => Color32::from_rgb(255, 235, 160), // Radiant
        None => Color32::GRAY,
    }
}
