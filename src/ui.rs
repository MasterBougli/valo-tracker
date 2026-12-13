//! Fenêtre : un tableau par équipe. Ne se redessine que quand les données changent.

use crate::content::{tier_group, tier_name};
use crate::stats::{Aggregate, Rank};
use crate::tracker::{GameView, Load, MATCHES_PER_PLAYER, PlayerRow, Shared};
use eframe::egui::{self, Color32, RichText, Ui};

const ACCENT: Color32 = Color32::from_rgb(255, 196, 0);
const ERROR: Color32 = Color32::from_rgb(230, 90, 90);
const COLUMNS: [&str; 7] = ["Agent", "Joueur", "Rang", "K / D / A", "K/D", "%HS", "Parties"];

pub struct TrackerApp {
    shared: Shared,
}

impl TrackerApp {
    pub fn new(shared: Shared) -> Self {
        Self { shared }
    }
}

impl eframe::App for TrackerApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let snap = self
            .shared
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();

        egui::Panel::top("status").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading("Valo Tracker");
                if let Some(g) = &snap.game {
                    ui.label(format!("{} · {}", g.map, g.mode));
                }
            });
            if let Some(err) = &snap.error {
                ui.colored_label(ERROR, err);
            }
            ui.add_space(4.0);
        });

        egui::Panel::bottom("footer").show(ui, |ui| {
            ui.small(format!(
                "K/D/A et %HS : moyenne des {MATCHES_PER_PLAYER} dernières parties classées. \
                 Les joueurs qui masquent leur nom restent masqués : rien n'est récupéré à leur sujet."
            ));
        });

        egui::CentralPanel::default().show(ui, |ui| match &snap.game {
            None => {
                ui.add_space(60.0);
                ui.vertical_centered(|ui| ui.label(RichText::new(&snap.status).size(16.0)));
            }
            Some(game) => {
                egui::ScrollArea::vertical().show(ui, |ui| show_game(ui, game));
            }
        });
    }
}

fn show_game(ui: &mut Ui, game: &GameView) {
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

    // Une seule grille pour que les colonnes des deux équipes restent alignées.
    egui::Grid::new("players")
        .num_columns(COLUMNS.len())
        .spacing([18.0, 6.0])
        .min_col_width(36.0)
        .show(ui, |ui| {
            for (title, rows) in sections.iter().filter(|(_, rows)| !rows.is_empty()) {
                ui.label(RichText::new(*title).strong().size(15.0));
                ui.end_row();
                for c in COLUMNS {
                    ui.label(RichText::new(c).weak());
                }
                ui.end_row();
                for row in rows {
                    player_row(ui, row);
                    ui.end_row();
                }
            }
        });
}

fn player_row(ui: &mut Ui, r: &PlayerRow) {
    ui.label(&r.agent);

    if r.hidden {
        ui.label(RichText::new("Masqué").italics().weak());
    } else {
        cell(ui, &r.name, |ui, name| {
            let text = RichText::new(name);
            ui.label(if r.is_me { text.strong().color(ACCENT) } else { text });
        });
    }

    cell(ui, &r.rank, |ui, rank| {
        ui.label(RichText::new(rank_label(rank)).color(tier_color(rank.tier)));
    });

    cell(ui, &r.stats, |ui, agg| match agg.average_kda() {
        Some((k, d, a)) => {
            ui.label(format!("{k:.1} / {d:.1} / {a:.1}"));
        }
        None => {
            ui.label(RichText::new("aucune partie classée").weak());
        }
    });
    cell(ui, &r.stats, |ui, agg| stat(ui, agg.kd().map(|kd| format!("{kd:.2}"))));
    cell(ui, &r.stats, |ui, agg| {
        stat(ui, agg.headshot_percent().map(|hs| format!("{hs:.0} %")))
    });
    cell(ui, &r.stats, |ui, agg: &Aggregate| {
        ui.label(agg.matches.to_string());
    });
}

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

fn rank_label(rank: &Rank) -> String {
    match tier_group(rank.tier) {
        None => tier_name(rank.tier),
        Some(_) => format!("{} · {} RR", tier_name(rank.tier), rank.ranked_rating),
    }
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
