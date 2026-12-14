//! Récap de ta dernière partie, comparée à ta moyenne.

use super::*;

/// Récap de ta dernière partie. Renvoie `true` si on clique sur « Masquer ».
pub(super) fn recap_card(ui: &mut Ui, recap: &Recap, content: &Content) -> bool {
    let m = &recap.record;
    let base = &recap.baseline;
    let mut hide = false;
    egui::Frame::group(ui.style()).inner_margin(12.0).show(ui, |ui| {
        ui.set_max_width(520.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("Ta dernière partie", "Your last match")).strong().size(15.0));
            let (text, color) = outcome_text(m);
            ui.label(RichText::new(text).strong().color(color));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t!("Masquer", "Hide")).clicked() {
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
                ui.label(RichText::new(t!("Cette partie", "This match")).weak());
                if compare {
                    ui.label(
                        RichText::new(tf!("Ta moyenne ({} parties)", "Your average ({} matches)", base.matches)).weak(),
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
                    (t!("Dégâts / manche", "Damage / round"), current.adr(), base.adr(), 0, ""),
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
