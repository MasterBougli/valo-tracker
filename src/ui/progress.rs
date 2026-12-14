//! Onglet « Progression » : rang, stats avancées, par agent et par carte.

use super::*;

impl TrackerApp {
    pub(super) fn progress_tab(&mut self, ui: &mut Ui, snap: &Snapshot) {
        let own = &snap.own;
        let mut area = egui::ScrollArea::vertical();
        if let Some(y) = self.demo_scroll {
            area = area.vertical_scroll_offset(y);
        }
        area.show(ui, |ui| {
            ui.horizontal(|ui| match own.rank {
                Some(rank) => {
                    ui.label(RichText::new(t!("Rang actuel", "Current rank")).weak());
                    tier_icon(ui, rank.tier, 26.0);
                    ui.label(
                        RichText::new(rank_label(&rank))
                            .strong()
                            .size(16.0)
                            .color(tier_color(rank.tier)),
                    );
                    let others = [
                        (t!("Meilleur rang de l'acte", "Best rank this act"), rank.peak_tier),
                        (t!("Acte précédent", "Previous act"), rank.previous_tier),
                        (t!("Depuis 2022", "Since 2022"), rank.career_peak),
                    ];
                    for (title, tier) in others {
                        if let Some(t) = tier {
                            ui.add_space(16.0);
                            ui.label(RichText::new(title).weak());
                            ui.label(RichText::new(tier_name(t)).strong().color(tier_color(t)));
                        }
                    }
                }
                None if own.loading => {
                    ui.spinner();
                }
                None => {
                    ui.label(RichText::new(t!("Rang pas encore chargé.", "Rank not loaded yet.")).weak());
                }
            });
            goal_card(ui, own);
            ui.add_space(10.0);

            let points = history::rr_curve(own.matches.iter(), own.act.as_deref());
            let title = if own.act.is_some() {
                t!("Tes RR sur l'acte en cours", "Your RR this act")
            } else {
                t!("Tes RR (parties classées)", "Your RR (ranked matches)")
            };
            ui.label(RichText::new(title).strong());
            if points.len() >= 2 {
                rr_chart(ui, &points);
                ui.label(
                    RichText::new(tf!(
                        "{} parties classées. Le détail partie par partie est dans « Mes parties ».",
                        "{} ranked matches. The match-by-match detail is in \"My matches\".",
                        points.len()
                    ))
                    .small()
                    .weak(),
                );
            } else {
                ui.label(
                    RichText::new(t!(
                        "Joue au moins deux parties classées dans l'acte pour voir la courbe.",
                        "Play at least two ranked matches this act to see the curve."
                    ))
                        .weak(),
                );
            }
            ui.add_space(14.0);

            ui.horizontal(|ui| {
                ui.label(RichText::new(t!("Tes stats", "Your stats")).strong());
                self.mode_filter(ui);
            });
            let filtered: Vec<&OwnMatch> = own
                .matches
                .iter()
                .filter(|m| self.filter.accepts(&m.queue_id) && !m.custom)
                .collect();
            if filtered.is_empty() {
                ui.label(RichText::new(t!("Aucune partie dans ce mode.", "No match in this mode.")).weak());
                return;
            }
            let content = &snap.content;
            trend_card(ui, &filtered, content);
            ui.add_space(12.0);
            ui.columns(2, |cols| {
                advanced_card(&mut cols[0], &filtered);
                hits_card(&mut cols[1], &filtered);
            });
            ui.add_space(12.0);
            ui.columns(2, |cols| {
                weapons_card(&mut cols[0], &filtered, content);
                economy_card(&mut cols[1], &filtered, content);
            });
            ui.add_space(12.0);
            day_slots_card(ui, &filtered);
            ui.add_space(12.0);
            ui.label(RichText::new(t!("Par agent et par carte", "By agent and by map")).strong());
            let agents = history::group_by(filtered.iter().copied(), |m| &m.agent_id);
            let maps = history::group_by(filtered.iter().copied(), |m| &m.map_id);
            ui.columns(2, |cols| {
                group_table(
                    &mut cols[0],
                    "agents",
                    t!("Agent", "Agent"),
                    &agents,
                    |id| content.agent_name(id),
                    |ui, id| agent_icon(ui, content, id, 20.0),
                );
                group_table(
                    &mut cols[1],
                    "maps",
                    t!("Carte", "Map"),
                    &maps,
                    |id| content.map_name(id),
                    |ui, id| {
                        map_banner(ui, content, id, THUMBNAIL, 3);
                    },
                );
            });
        });
    }
}

/// Premiers kills, KAST, clutchs… sur les parties qui ont le détail des manches.
pub(super) fn advanced_card(ui: &mut Ui, matches: &[&OwnMatch]) {
    let with: Vec<&AdvancedLine> = matches.iter().filter_map(|m| m.advanced.as_ref()).collect();
    if with.is_empty() {
        ui.label(
            RichText::new(t!(
                "Stats avancées : elles se rempliront à la prochaine mise à jour de tes parties.",
                "Advanced stats: they will fill in at the next update of your matches."
            ))
                .weak(),
        );
        return;
    }
    let mut t = AdvancedLine::default();
    for a in &with {
        t.add(a);
    }
    let n = with.len() as f32;
    let rows: [(&str, String, &str); 5] = [
        (
            t!("Premiers kills / premières morts", "First kills / first deaths"),
            tf!(
                "{:.1} / {:.1} par partie",
                "{:.1} / {:.1} per match",
                t.first_kills as f32 / n,
                t.first_deaths as f32 / n
            ),
            t!("Qui ouvre la manche : ton kill, ou ta mort.", "Who opens the round: your kill, or your death."),
        ),
        (
            "KAST",
            t.kast_percent().map_or("—".to_string(), |k| format!("{k:.0} %")),
            t!(
                "Part des manches où tu as un kill, une assist, où tu es en vie à la fin, \
                 ou où ta mort est vengée dans les 5 secondes.",
                "Share of rounds where you get a kill, an assist, survive to the end, \
                 or are traded within 5 seconds."
            ),
        ),
        (
            t!("Clutchs gagnés", "Clutches won"),
            tf!("{} sur {}", "{} of {}", t.clutches_won, t.clutches),
            t!(
                "Manches où tu étais le dernier en vie de ton équipe face à au moins un adversaire.",
                "Rounds where you were the last one alive on your team against at least one opponent."
            ),
        ),
        (
            "Multi-kills",
            tf!(
                "{} × 3K · {} × 4K · {} ace{}",
                "{} × 3K · {} × 4K · {} ace{}",
                t.triple_kills,
                t.quadra_kills,
                t.aces,
                if t.aces > 1 { "s" } else { "" }
            ),
            t!("Manches avec 3, 4 ou 5 kills.", "Rounds with 3, 4 or 5 kills."),
        ),
        (
            "Spikes",
            tf!("{} posées · {} désamorcées", "{} planted · {} defused", t.plants, t.defuses),
            "",
        ),
    ];
    egui::Grid::new("advanced")
        .num_columns(2)
        .spacing([24.0, 4.0])
        .show(ui, |ui| {
            for (title, value, tip) in rows {
                let label = ui.label(RichText::new(title).weak());
                if !tip.is_empty() {
                    label.on_hover_text(tip);
                }
                ui.label(value);
                ui.end_row();
            }
        });
    ui.label(
        RichText::new(tf!(
            "Sur {} avec le détail des manches.",
            "Across {} with round details.",
            crate::i18n::count_matches(with.len() as u32)
        ))
        .small()
        .weak(),
    );
}

pub(super) fn group_table(
    ui: &mut Ui,
    id: &str,
    title: &str,
    groups: &[(String, Aggregate)],
    name: impl Fn(&str) -> String,
    icon: impl Fn(&mut Ui, &str),
) {
    egui::Grid::new(id)
        .num_columns(6)
        .spacing([14.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            for c in [title, t!("Parties", "Matches"), t!("Victoires", "Wins"), "K/D", "%HS", "ACS"] {
                ui.label(RichText::new(c).weak());
            }
            ui.end_row();
            for (key, agg) in groups {
                ui.horizontal(|ui| {
                    icon(ui, key);
                    ui.label(name(key));
                });
                ui.label(agg.matches.to_string());
                ui.horizontal(|ui| match agg.win_rate() {
                    Some(wr) => {
                        ratio_bar(ui, wr / 100.0, 36.0);
                        ui.label(format!("{wr:.0} %"));
                    }
                    None => {
                        ui.label(RichText::new("—").weak());
                    }
                });
                stat(ui, agg.kd().map(|kd| format!("{kd:.2}")));
                stat(ui, agg.headshot_percent().map(|hs| format!("{hs:.0} %")));
                stat(ui, agg.acs().map(|acs| format!("{acs:.0}")));
                ui.end_row();
            }
        });
}
