//! Progression : objectif de rang, tendances, armes, économie et heure de jeu.

use super::*;
use crate::advanced::{WeaponLine, merge_weapons};
use crate::content::WeaponCategory;
use crate::history::DaySlot;
use crate::i18n::{count_matches, plural};
use std::collections::BTreeMap;

/// Parties montrées dans les courbes de tendance.
const TREND_MATCHES: usize = 20;
/// Armes montrées dans le tableau.
const MAX_WEAPONS: usize = 8;

/// « Prochain rang : Argent 2 dans 71 RR · environ 4 victoires », et le rythme actuel.
pub(super) fn goal_lines(own: &OwnView) -> Option<(String, Option<String>)> {
    let rank = own.rank?;
    let g = history::rank_goal(&own.matches, rank.tier, rank.ranked_rating)?;
    let next = tier_name(g.next_tier);
    let need = g.rr_needed;
    let mut main = tf!("Prochain rang : {next} dans {need} RR", "Next rank: {next} in {need} RR");
    if let (Some(w), Some(avg)) = (g.wins_needed, g.avg_win) {
        let s = plural(w);
        main.push_str(&tf!(
            " · environ {w} victoire{s} (+{avg:.0} RR par victoire)",
            " · about {w} win{s} (+{avg:.0} RR per win)"
        ));
    }
    let n = g.sample;
    let pace = g.per_game.map(|p| {
        if p >= 1.0 {
            let games = count_matches((need as f32 / p).ceil() as u32);
            tf!(
                "À ton rythme sur tes {n} dernières parties classées ({p:+.1} RR par partie) : environ {games}.",
                "At your pace over your last {n} ranked matches ({p:+.1} RR per match): about {games}."
            )
        } else {
            tf!(
                "Sur tes {n} dernières parties classées : {p:+.1} RR par partie en moyenne.",
                "Over your last {n} ranked matches: {p:+.1} RR per match on average."
            )
        }
    });
    Some((main, pace))
}

pub(super) fn goal_card(ui: &mut Ui, own: &OwnView) {
    let Some((main, pace)) = goal_lines(own) else { return };
    ui.label(RichText::new(main).strong());
    if let Some(pace) = pace {
        ui.label(RichText::new(pace).weak());
    }
    rr_gauge(ui, own);
}

/// Jauge des RR actuels (sur 100) vers le prochain rang.
fn rr_gauge(ui: &mut Ui, own: &OwnView) {
    let Some(rank) = own.rank else { return };
    let Some(g) = history::rank_goal(&own.matches, rank.tier, rank.ranked_rating) else { return };
    let fraction = rank.ranked_rating.clamp(0, 100) as f32 / 100.0;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(tier_name(rank.tier)).weak());
        gauge(ui, fraction, 260.0, 8.0, tier_color(rank.tier));
        ui.label(RichText::new(tier_name(g.next_tier)).weak());
    });
}

/// Où tes tirs touchent : tête, corps, jambes.
pub(super) fn hits_card(ui: &mut Ui, matches: &[&OwnMatch]) {
    let (mut head, mut body, mut legs) = (0u64, 0u64, 0u64);
    for m in matches {
        head += u64::from(m.line.headshots);
        body += u64::from(m.line.bodyshots);
        legs += u64::from(m.line.legshots);
    }
    let total = head + body + legs;
    if total == 0 {
        return;
    }
    let share = |n: u64| n as f32 / total as f32;
    ui.label(RichText::new(t!("Répartition de tes tirs", "Where your shots land")).strong());
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(60.0, 110.0), Sense::hover());
        let painter = ui.painter_at(rect);
        let fill = |n: u64| SERIES.gamma_multiply(0.25 + 0.75 * share(n));
        let cx = rect.center().x;
        let top = rect.top();
        painter.circle_filled(pos2(cx, top + 11.0), 11.0, fill(head));
        let torso = Rect::from_min_max(pos2(cx - 20.0, top + 25.0), pos2(cx + 20.0, top + 68.0));
        painter.rect_filled(torso, 6.0, fill(body));
        let leg_l = Rect::from_min_max(pos2(cx - 17.0, top + 71.0), pos2(cx - 2.0, top + 110.0));
        let leg_r = Rect::from_min_max(pos2(cx + 2.0, top + 71.0), pos2(cx + 17.0, top + 110.0));
        painter.rect_filled(leg_l, 5.0, fill(legs));
        painter.rect_filled(leg_r, 5.0, fill(legs));
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.label(tf!("Tête {:.0} %", "Head {:.0} %", share(head) * 100.0));
            ui.label(tf!("Corps {:.0} %", "Body {:.0} %", share(body) * 100.0));
            ui.label(tf!("Jambes {:.0} %", "Legs {:.0} %", share(legs) * 100.0));
            ui.label(RichText::new(tf!("{} tirs touchés", "{} hits", total)).small().weak());
        });
    });
}

/// K/D et ACS de tes dernières parties, de la plus ancienne à la plus récente.
pub(super) fn trend_card(ui: &mut Ui, matches: &[&OwnMatch], content: &Content) {
    if matches.len() < 3 {
        return;
    }
    let recent: Vec<&OwnMatch> = matches.iter().take(TREND_MATCHES).rev().copied().collect();
    let now = history::now_millis();
    let labels: Vec<String> = recent
        .iter()
        .map(|m| {
            format!(
                "{} · {} · {}",
                content.map_name(&m.map_id),
                outcome_text(m).0,
                history::relative_time(m.start_millis, now)
            )
        })
        .collect();
    let value = |f: fn(&Aggregate) -> Option<f32>| -> Vec<f32> {
        recent
            .iter()
            .map(|m| f(&Aggregate::of([&m.line])).unwrap_or(0.0))
            .collect()
    };
    let kd = value(Aggregate::kd);
    let acs = value(Aggregate::acs);
    ui.label(RichText::new(tf!(
        "Tendance sur tes {} dernières parties",
        "Trend over your last {} matches",
        recent.len()
    ))
    .strong());
    ui.columns(2, |cols| {
        sparkline(&mut cols[0], "K/D", &kd, &labels, 2);
        sparkline(&mut cols[1], "ACS", &acs, &labels, 0);
    });
}

/// Tes kills et tes tirs par arme.
pub(super) fn weapons_card(ui: &mut Ui, matches: &[&OwnMatch], content: &Content) {
    let mut total = BTreeMap::new();
    for m in matches {
        merge_weapons(&mut total, &m.weapons);
    }
    let mut lines: Vec<&WeaponLine> = total
        .values()
        .filter(|w| !w.id.is_empty() && (w.kills > 0 || w.rounds > 0))
        .collect();
    ui.label(RichText::new(t!("Par arme", "By weapon")).strong());
    if lines.is_empty() {
        ui.label(RichText::new(t!(
            "Elles se rempliront à la prochaine mise à jour de tes parties.",
            "They will fill in at the next update of your matches."
        ))
        .weak());
        return;
    }
    lines.sort_by(|a, b| b.kills.cmp(&a.kills).then(b.rounds.cmp(&a.rounds)));
    let all_kills: u32 = lines.iter().map(|w| w.kills).sum();
    egui::Grid::new("weapons")
        .num_columns(5)
        .spacing([20.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            for c in [
                t!("Arme", "Weapon"),
                "Kills",
                t!("Part de tes kills", "Share of your kills"),
                t!("Manches en main", "Rounds held"),
                "%HS",
            ] {
                ui.label(RichText::new(c).weak());
            }
            ui.end_row();
            for w in lines.iter().take(MAX_WEAPONS) {
                ui.horizontal(|ui| {
                    weapon_icon(ui, content, &w.id, 14.0);
                    ui.label(content.weapon_name(&w.id));
                });
                ui.label(w.kills.to_string());
                ui.horizontal(|ui| {
                    if all_kills > 0 {
                        let f = w.kills as f32 / all_kills as f32;
                        ratio_bar(ui, f, 36.0);
                        ui.label(format!("{:.0} %", f * 100.0));
                    } else {
                        ui.label(RichText::new("—").weak());
                    }
                });
                stat(ui, (w.rounds > 0).then(|| w.rounds.to_string()));
                stat(ui, w.headshot_percent().map(|hs| format!("{hs:.0} %")));
                ui.end_row();
            }
        });
    ui.label(
        RichText::new(t!(
            "%HS : tes tirs pendant les manches où c'était ton arme principale (le jeu ne donne pas \
             les tirs arme par arme).",
            "%HS: your hits in the rounds where it was your main weapon (the game does not give \
             hits weapon by weapon)."
        ))
        .small()
        .weak(),
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Buy {
    Eco,
    Force,
    Full,
}

fn buy_of(category: Option<WeaponCategory>, id: &str) -> Option<Buy> {
    use WeaponCategory::*;
    if id.is_empty() {
        return Some(Buy::Eco);
    }
    match category? {
        Sidearm | Melee => Some(Buy::Eco),
        Smg | Shotgun => Some(Buy::Force),
        Rifle | Sniper | Heavy => Some(Buy::Full),
    }
}

/// Tes victoires selon l'achat : manches pistolet, éco, force, achat complet.
pub(super) fn economy_card(ui: &mut Ui, matches: &[&OwnMatch], content: &Content) {
    let (mut pistol, mut pistol_won) = (0, 0);
    for a in matches.iter().filter_map(|m| m.advanced.as_ref()) {
        pistol += a.pistol_rounds;
        pistol_won += a.pistol_won;
    }
    let mut buys: [(u32, u32); 3] = [(0, 0); 3];
    for w in matches.iter().flat_map(|m| &m.weapons) {
        if let Some(b) = buy_of(content.weapon_category(&w.id), &w.id) {
            let slot = &mut buys[b as usize];
            slot.0 += w.buy_rounds;
            slot.1 += w.buy_won;
        }
    }
    if pistol == 0 && buys.iter().all(|b| b.0 == 0) {
        return;
    }
    ui.label(RichText::new(t!("Économie", "Economy")).strong());
    let rows = [
        (
            t!("Manches pistolet", "Pistol rounds"),
            (pistol, pistol_won),
            t!("Première manche de chaque mi-temps.", "First round of each half."),
        ),
        (
            t!("Éco", "Eco"),
            buys[Buy::Eco as usize],
            t!("Seulement un pistolet (ou rien).", "Only a pistol (or nothing)."),
        ),
        (
            t!("Force", "Force buy"),
            buys[Buy::Force as usize],
            t!("Pistolet-mitrailleur ou fusil à pompe.", "SMG or shotgun."),
        ),
        (
            t!("Achat complet", "Full buy"),
            buys[Buy::Full as usize],
            t!("Fusil, sniper ou mitrailleuse.", "Rifle, sniper or machine gun."),
        ),
    ];
    egui::Grid::new("economy")
        .num_columns(3)
        .spacing([20.0, 4.0])
        .show(ui, |ui| {
            for c in [t!("Manches", "Rounds"), t!("Jouées", "Played"), t!("Gagnées", "Won")] {
                ui.label(RichText::new(c).weak());
            }
            ui.end_row();
            for (title, (played, won), tip) in rows {
                ui.label(title).on_hover_text(tip);
                ui.label(played.to_string());
                stat(ui, (played > 0).then(|| format!("{:.0} %", won as f32 * 100.0 / played as f32)));
                ui.end_row();
            }
        });
    ui.label(
        RichText::new(t!(
            "Classées selon ton arme principale au début de la manche. Compétition, non classée et \
             Premier seulement.",
            "Sorted by your main weapon at the start of the round. Competitive, unrated and \
             Premier only."
        ))
        .small()
        .weak(),
    );
}

fn slot_name(slot: DaySlot) -> &'static str {
    match slot {
        DaySlot::Morning => t!("Matin (6 h à midi)", "Morning (6 am to noon)"),
        DaySlot::Afternoon => t!("Après-midi (midi à 18 h)", "Afternoon (noon to 6 pm)"),
        DaySlot::Evening => t!("Soir (18 h à minuit)", "Evening (6 pm to midnight)"),
        DaySlot::Night => t!("Nuit (minuit à 6 h)", "Night (midnight to 6 am)"),
    }
}

/// Tes résultats selon l'heure de début de la partie (heure de ce PC).
pub(super) fn day_slots_card(ui: &mut Ui, matches: &[&OwnMatch]) {
    let slots = history::by_day_slot(matches.iter().copied(), platform::local_hour);
    ui.label(RichText::new(t!("Selon l'heure", "By time of day")).strong());
    egui::Grid::new("day_slots")
        .num_columns(4)
        .spacing([20.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            for c in [t!("Moment", "Time"), t!("Parties", "Matches"), t!("Victoires", "Wins"), "K/D"] {
                ui.label(RichText::new(c).weak());
            }
            ui.end_row();
            for (slot, agg) in &slots {
                ui.label(slot_name(*slot));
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
                ui.end_row();
            }
        });
    // Le meilleur et le pire moment, s'il y a assez de parties pour comparer.
    let mut enough: Vec<&(DaySlot, Aggregate)> = slots.iter().filter(|(_, a)| a.matches >= 5).collect();
    if enough.len() >= 2 {
        enough.sort_by(|a, b| b.1.win_rate().partial_cmp(&a.1.win_rate()).unwrap_or(std::cmp::Ordering::Equal));
        let (best, worst) = (enough[0], enough[enough.len() - 1]);
        let (bw, ww) = (best.1.win_rate().unwrap_or(0.0), worst.1.win_rate().unwrap_or(0.0));
        if bw - ww >= 10.0 {
            let (b, w) = (slot_name(best.0), slot_name(worst.0));
            ui.label(
                RichText::new(tf!(
                    "Tu gagnes le plus : {b}, {bw:.0} %. Le moins : {w}, {ww:.0} %.",
                    "You win most: {b}, {bw:.0} %. Least: {w}, {ww:.0} %."
                ))
                .weak(),
            );
        }
    }
}
