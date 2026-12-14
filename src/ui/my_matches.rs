//! Onglet « Mes parties » : ton historique et le bilan de ta session.

use super::*;

pub(super) const MAX_HISTORY_ROWS: usize = 100;

pub(super) fn session_text(s: &Session) -> String {
    let mut parts = vec![tf!(
        "Session en cours : {}",
        "Current session: {}",
        crate::i18n::count_matches(s.games)
    )];
    let mut record = tf!("{} V, {} D", "{} W, {} L", s.wins, s.losses);
    if s.draws > 0 {
        record.push_str(&tf!(", {} N", ", {} D", s.draws));
    }
    parts.push(record);
    if s.ranked > 0 {
        parts.push(format!("{:+} RR", s.rr));
    }
    parts.join(" · ")
}

impl TrackerApp {
    pub(super) fn mode_filter(&mut self, ui: &mut Ui) {
        egui::ComboBox::from_id_salt("history_mode")
            .selected_text(self.filter.label())
            .show_ui(ui, |ui| {
                for q in QueueFilter::ALL {
                    ui.selectable_value(&mut self.filter, q, q.label());
                }
            });
    }

    pub(super) fn history_tab(&mut self, ui: &mut Ui, snap: &Snapshot) {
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
            ui.colored_label(ERROR, tf!("Mise à jour incomplète : {err}", "Update incomplete: {err}"));
        }
        if let Some(session) = history::session(&own.matches, history::now_millis()) {
            ui.label(RichText::new(session_text(&session)).strong())
                .on_hover_text(t!("Tes dernières parties à moins de 3 h l'une de l'autre, tous modes.", "Your latest matches less than 3 h apart, all modes."));
        }
        ui.add_space(6.0);

        if filtered.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(if own.loading {
                    t!("Chargement de tes parties…", "Loading your matches…")
                } else {
                    t!(
                        "Aucune partie pour l'instant. Lance le Riot Client : l'historique se charge hors partie.",
                        "No match yet. Start the Riot Client: history loads outside of a match."
                    )
                })
            });
            return;
        }
        // L'affichage « il y a 5 min » reste juste sans redessiner en continu.
        ui.ctx().request_repaint_after(Duration::from_secs(60));
        let now = history::now_millis();
        let content = &snap.content;
        let mut clicked = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("history")
                .num_columns(12)
                // La première colonne n'est qu'un liseré de couleur.
                .min_col_width(0.0)
                .spacing([12.0, 5.0])
                .striped(true)
                .show(ui, |ui| {
                    for c in [
                        "",
                        t!("Quand", "When"),
                        t!("Mode", "Mode"),
                        t!("Carte", "Map"),
                        t!("Agent", "Agent"),
                        t!("Résultat", "Result"),
                        "K / D / A",
                        "K/D",
                        "%HS",
                        "ACS",
                        "RR",
                    ] {
                        ui.label(RichText::new(c).weak());
                    }
                    ui.end_row();
                    for m in filtered.iter().take(MAX_HISTORY_ROWS) {
                        if history_row(ui, m, content, now) {
                            clicked = Some(m.match_id.clone());
                        }
                        ui.end_row();
                    }
                });
            if filtered.len() > MAX_HISTORY_ROWS {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(tf!(
                        "Les {MAX_HISTORY_ROWS} plus récentes sont affichées.",
                        "The {MAX_HISTORY_ROWS} most recent are shown."
                    ))
                        .weak(),
                );
            }
        });
        if let Some(id) = clicked {
            self.open_detail(&id);
        }
    }

    pub(super) fn refresh_button(&self, ui: &mut Ui, own: &OwnView) {
        if own.loading {
            ui.spinner();
            return;
        }
        if ui
            .button(t!("Rafraîchir", "Refresh"))
            .on_hover_text(t!("Se fait hors partie, dans les secondes qui suivent.", "Happens outside a match, within a few seconds."))
            .clicked()
        {
            let _ = self.commands.send(Command::RefreshHistory);
        }
    }
}

/// Une ligne de l'historique. Renvoie `true` si on demande le détail des manches.
pub(super) fn history_row(ui: &mut Ui, m: &OwnMatch, content: &Content, now: u64) -> bool {
    let edge = match m.outcome {
        Outcome::Win => WIN,
        Outcome::Loss => LOSS,
        Outcome::Draw => ui.visuals().weak_text_color(),
    };
    let (rect, _) = ui.allocate_exact_size(vec2(3.0, 14.0), Sense::hover());
    ui.painter().rect_filled(rect, 1.5, edge);
    ui.label(history::relative_time(m.start_millis, now));
    ui.label(queue_name(&m.queue_id, m.custom));
    ui.horizontal(|ui| {
        map_banner(ui, content, &m.map_id, THUMBNAIL, 3);
        ui.label(content.map_name(&m.map_id));
    });
    ui.horizontal(|ui| {
        agent_icon(ui, content, &m.agent_id, 20.0);
        ui.label(content.agent_name(&m.agent_id));
    });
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
    // Le détail n'existe que pour les modes à manches.
    if m.advanced.is_some() {
        ui.small_button(t!("Manches", "Rounds"))
            .on_hover_text(t!("Tes manches une par une.", "Your rounds one by one."))
            .clicked()
    } else {
        ui.label("");
        false
    }
}

pub(super) fn summary_line(total: &Aggregate) -> String {
    let mut parts = vec![crate::i18n::count_matches(total.matches)];
    if let Some(wr) = total.win_rate() {
        parts.push(tf!("{wr:.0} % de victoires", "{wr:.0} % win rate"));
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
