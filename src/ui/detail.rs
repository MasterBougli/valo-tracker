//! Fenêtre « Détail de la partie » : tes manches une par une. Seulement ta
//! ligne : dans une ancienne partie, on ne sait pas qui masquait son nom.

use super::*;
use crate::advanced::{RoundEnd, RoundLine, Side, advanced_line};

impl TrackerApp {
    pub(super) fn open_detail(&mut self, match_id: &str) {
        self.detail_open = Some(match_id.to_string());
        let _ = self.commands.send(Command::MatchDetail(match_id.to_string()));
    }

    pub(super) fn detail_window(&mut self, ctx: &egui::Context, snap: &Snapshot) {
        let Some(id) = self.detail_open.clone() else { return };
        let content = &snap.content;
        let m = snap.own.matches.iter().find(|m| m.match_id == id);
        let title = m.map_or_else(
            || t!("Détail de la partie", "Match details").to_string(),
            |m| {
                format!(
                    "{} · {} · {}",
                    content.map_name(&m.map_id),
                    content.agent_name(&m.agent_id),
                    history::relative_time(m.start_millis, history::now_millis())
                )
            },
        );
        let mut open = true;
        egui::Window::new(title)
            .id(egui::Id::unique("match_detail"))
            .open(&mut open)
            .collapsible(false)
            .default_size([820.0, 460.0])
            .show(ctx, |ui| {
                let detail = snap.detail.as_ref().filter(|d| d.match_id == id);
                match detail {
                    None => {
                        ui.spinner();
                    }
                    Some(d) if d.loading => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(t!("Chargement des manches…", "Loading rounds…"));
                        });
                    }
                    Some(d) => {
                        if let Some(err) = &d.error {
                            ui.colored_label(ERROR, err);
                        } else if let Some(b) = &d.rounds {
                            if let Some(m) = m {
                                let (text, color) = outcome_text(m);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(text).strong().color(color));
                                    ui.label(RichText::new(queue_name(&m.queue_id, m.custom)).weak());
                                });
                            }
                            totals(ui, b);
                            ui.add_space(6.0);
                            round_strip(ui, &b.rounds);
                            ui.add_space(6.0);
                            egui::ScrollArea::vertical().show(ui, |ui| rounds_grid(ui, &b.rounds, content));
                        } else {
                            ui.label(t!(
                                "Pas de détail par manche pour ce mode.",
                                "No round details for this mode."
                            ));
                        }
                    }
                }
            });
        if !open {
            self.detail_open = None;
        }
    }
}

fn totals(ui: &mut Ui, b: &crate::advanced::Breakdown) {
    let a = advanced_line(b);
    let kast = a.kast_percent().map_or("—".to_string(), |k| format!("{k:.0} %"));
    ui.label(
        RichText::new(tf!(
            "Premiers kills {} · premières morts {} · KAST {kast} · clutchs {} sur {}",
            "First kills {} · first deaths {} · KAST {kast} · clutches {} of {}",
            a.first_kills,
            a.first_deaths,
            a.clutches_won,
            a.clutches
        ))
        .weak(),
    );
}

fn end_text(end: RoundEnd) -> &'static str {
    match end {
        RoundEnd::Elimination => t!("élimination", "elimination"),
        RoundEnd::Detonated => t!("spike explosée", "spike detonated"),
        RoundEnd::Defused => t!("spike désamorcée", "spike defused"),
        RoundEnd::Time => t!("temps écoulé", "time ran out"),
        RoundEnd::Surrender => t!("abandon", "surrender"),
        RoundEnd::Other => "",
    }
}

/// Ce qui a marqué la manche : premier kill, clutch, multi-kill, spike…
fn highlights(r: &RoundLine) -> Vec<String> {
    let mut out = Vec::new();
    if r.pistol {
        out.push(t!("pistolet", "pistol").to_string());
    }
    if r.first_kill {
        out.push(t!("1er kill", "first kill").to_string());
    }
    if r.first_death {
        out.push(t!("1re mort", "first death").to_string());
    }
    match r.kills.len() {
        3 => out.push("3K".to_string()),
        4 => out.push("4K".to_string()),
        n if n >= 5 => out.push("ACE".to_string()),
        _ => {}
    }
    if let Some(n) = r.clutch {
        out.push(if r.won {
            tf!("clutch 1 contre {n} gagné", "clutch 1v{n} won")
        } else {
            tf!("clutch 1 contre {n}", "clutch 1v{n}")
        });
    }
    if r.planted {
        out.push(t!("spike posée", "planted").to_string());
    }
    if r.defused {
        out.push(t!("désamorçage", "defused").to_string());
    }
    out
}

/// Une case par manche (verte gagnée, rouge perdue), avec une pause à la mi-temps
/// et avant la prolongation.
fn round_strip(ui: &mut Ui, rounds: &[RoundLine]) {
    if rounds.is_empty() {
        return;
    }
    const SIZE: f32 = 14.0;
    const GAP: f32 = 3.0;
    const BREAK: f32 = 10.0;
    let x_of = |i: usize| {
        let breaks = usize::from(i >= 12) + usize::from(i >= 24);
        i as f32 * (SIZE + GAP) + breaks as f32 * (BREAK - GAP)
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(t!("Manches", "Rounds")).weak());
        let width = x_of(rounds.len() - 1) + SIZE;
        let (rect, response) = ui.allocate_exact_size(vec2(width, SIZE), Sense::hover());
        let painter = ui.painter_at(rect);
        let mut hovered = None;
        for (i, r) in rounds.iter().enumerate() {
            let cell = Rect::from_min_size(rect.min + vec2(x_of(i), 0.0), vec2(SIZE, SIZE));
            painter.rect_filled(cell, 3.0, if r.won { WIN } else { LOSS });
            if response.hover_pos().is_some_and(|p| cell.expand2(vec2(GAP / 2.0, 0.0)).contains(p)) {
                hovered = Some(r);
            }
        }
        if let Some(r) = hovered {
            response.on_hover_ui_at_pointer(|ui| {
                ui.label(RichText::new(tf!("Manche {}", "Round {}", r.number)).strong());
                let word = if r.won { t!("Gagnée", "Won") } else { t!("Perdue", "Lost") };
                let end = end_text(r.end);
                ui.label(if end.is_empty() { word.to_string() } else { format!("{word} · {end}") });
                ui.label(tf!("Kills : {}", "Kills: {}", r.kills.len()));
            });
        }
    });
}

fn rounds_grid(ui: &mut Ui, rounds: &[RoundLine], content: &Content) {
    egui::Grid::new("rounds")
        .num_columns(9)
        .spacing([14.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            for c in [
                "#",
                t!("Côté", "Side"),
                t!("Manche", "Round"),
                "Kills",
                t!("Mort", "Death"),
                t!("Dégâts", "Damage"),
                t!("Arme", "Weapon"),
                t!("Équipement", "Loadout"),
                "",
            ] {
                ui.label(RichText::new(c).weak());
            }
            ui.end_row();
            for r in rounds {
                ui.label(r.number.to_string());
                ui.label(match r.side {
                    Some(Side::Attack) => t!("Attaque", "Attack"),
                    Some(Side::Defense) => t!("Défense", "Defense"),
                    None => "—",
                });
                ui.horizontal(|ui| {
                    let (word, color) = if r.won {
                        (t!("Gagnée", "Won"), WIN)
                    } else {
                        (t!("Perdue", "Lost"), LOSS)
                    };
                    ui.label(RichText::new(word).color(color));
                    ui.label(RichText::new(end_text(r.end)).small().weak());
                });
                if r.kills.is_empty() {
                    ui.label(RichText::new("0").weak());
                } else {
                    let weapons: Vec<String> = r.kills.iter().map(|k| content.weapon_name(k)).collect();
                    ui.label(r.kills.len().to_string()).on_hover_text(weapons.join(", "));
                }
                if r.died() {
                    ui.label(content.weapon_name(r.killed_by.as_deref().unwrap_or_default()));
                } else {
                    ui.label(RichText::new(t!("en vie", "alive")).color(WIN));
                }
                ui.label(r.damage.to_string());
                ui.horizontal(|ui| {
                    weapon_icon(ui, content, &r.weapon, 13.0);
                    ui.label(content.weapon_name(&r.weapon));
                });
                ui.label(r.loadout.to_string()).on_hover_text(tf!(
                    "Valeur de ton équipement au début de la manche. Dépensé : {}.",
                    "Value of your loadout at the start of the round. Spent: {}.",
                    r.spent
                ));
                ui.label(RichText::new(highlights(r).join(" · ")).small().color(ACCENT));
                ui.end_row();
            }
        });
}
