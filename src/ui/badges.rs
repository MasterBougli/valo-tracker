//! Badges à côté des joueurs (groupe, smurf, déjà croisé) et meilleurs rangs.

use super::*;

/// « ton groupe » ou « groupe 1 », avec les coéquipiers au survol.
pub(super) fn group_badge(ui: &mut Ui, group: u8, r: &PlayerRow, game: &GameView) {
    let text = if group == 0 {
        t!("ton groupe", "your party").to_string()
    } else {
        tf!("groupe {group}", "party {group}")
    };
    let mates: Vec<&str> = game
        .players
        .iter()
        .filter(|o| o.puuid != r.puuid && o.group == Some(group) && o.team == r.team && !o.hidden)
        .filter_map(|o| o.name.ready().map(String::as_str))
        .collect();
    ui.label(RichText::new(text).small().color(GROUP)).on_hover_ui(|ui| {
        if group == 0 {
            ui.label(t!("Dans ton groupe.", "In your party."));
        } else {
            ui.label(RichText::new(t!("Groupe probable", "Probable party")).strong());
            ui.label(tf!(
                "Avec {} : même groupe dans leur dernière partie, ils jouent sans doute ensemble.",
                "With {}: same party in their last match, they probably play together.",
                mates.join(", ")
            ));
        }
    });
}

pub(super) fn smurf_badge(ui: &mut Ui, reasons: &[String]) {
    let badge = RichText::new(t!("smurf ?", "smurf?")).small().color(SMURF);
    ui.label(badge).on_hover_ui(|ui| {
        ui.label(RichText::new(t!("Joue nettement au-dessus de son rang", "Plays well above their rank")).strong());
        for r in reasons {
            ui.label(format!("• {r}"));
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(t!(
                "Estimation sur quelques parties, pas une preuve. \
                 Ça peut aussi être un joueur qui progresse vite ou qui revient.",
                "Estimate from a few matches, not proof. \
                 It can also be a player who is improving fast or coming back."
            ))
            .weak(),
        );
    });
}

/// « était avec toi · partie d'avant », détails au survol.
pub(super) fn met_badge(ui: &mut Ui, met: &Met, own: &[OwnMatch], content: &Content) {
    let now = history::now_millis();
    let relation = if met.last_ally { t!("avec toi", "with you") } else { t!("contre toi", "against you") };
    let when = if met.previous_game {
        t!("partie d'avant", "previous match").to_string()
    } else {
        history::relative_time(met.last_millis, now)
    };
    let badge = RichText::new(tf!("était {relation} · {when}", "was {relation} · {when}")).small().color(MET);
    ui.label(badge).on_hover_ui(|ui| {
        let total = met.with + met.against;
        let title = if total == 1 {
            t!("Déjà croisé dans une de tes parties", "Already met in one of your matches").to_string()
        } else {
            tf!("Déjà croisé dans {total} de tes parties", "Already met in {total} of your matches")
        };
        ui.label(RichText::new(title).strong());
        let counts: Vec<String> = [(met.with, t!("avec toi", "with you")), (met.against, t!("contre toi", "against you"))]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, side)| tf!("{n} fois {side}", "{n}× {side}"))
            .collect();
        ui.label(counts.join(", "));
        let mut last = tf!(
            "Dernière fois : {relation} sur {}, {}",
            "Last time: {relation} on {}, {}",
            content.map_name(&met.last_map_id),
            history::relative_time(met.last_millis, now)
        );
        if met.previous_game {
            last.push_str(t!(" (ta partie d'avant)", " (your previous match)"));
        }
        ui.label(last);
        if let Some(m) = own.iter().find(|m| m.match_id == met.last_match_id) {
            let (text, color) = outcome_text(m);
            ui.horizontal(|ui| {
                ui.label(t!("Ton résultat :", "Your result:"));
                ui.colored_label(color, text);
            });
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(t!(
                "Compté seulement dans les parties suivies par Valo Tracker, \
                 quand ce joueur ne masquait pas son nom.",
                "Only counted in matches tracked by Valo Tracker, \
                 when this player was not hiding their name."
            ))
            .weak(),
        );
    });
}

/// Meilleur rang de l'acte, et le meilleur depuis 2022 s'il est plus haut.
pub(super) fn peak_label(ui: &mut Ui, rank: &Rank) {
    if rank.peak_hidden {
        ui.label(RichText::new(t!("caché", "hidden")).weak())
            .on_hover_text(t!("Ce joueur cache son badge de rang d'acte.", "This player hides their act rank badge."));
        return;
    }
    ui.horizontal(|ui| {
        match rank.peak_tier {
            Some(t) => ui.label(RichText::new(tier_name(t)).color(tier_color(t))),
            None => ui.label(RichText::new("—").weak()),
        };
        if let Some(c) = rank.career_peak.filter(|c| Some(*c) > rank.peak_tier) {
            ui.label(RichText::new(tf!("· max {}", "· peak {}", tier_name(c))).small().weak());
        }
    })
    .response
    .on_hover_ui(|ui| past_ranks(ui, rank));
}

pub(super) fn past_ranks(ui: &mut Ui, rank: &Rank) {
    let name = |t: Option<u32>| t.map_or(t!("aucun", "none").to_string(), tier_name);
    ui.label(tf!("Meilleur rang de l'acte : {}", "Best rank this act: {}", name(rank.peak_tier)));
    ui.label(tf!("Dernier acte classé : {}", "Last ranked act: {}", name(rank.previous_tier)));
    ui.label(tf!("Meilleur rang depuis 2022 : {}", "Best rank since 2022: {}", name(rank.career_peak)));
}
