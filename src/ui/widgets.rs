//! Petites aides d'affichage : cellules, résultats, rangs et couleurs.

use super::*;

// ---------- Petites aides ----------

/// Affiche une valeur selon son état de chargement.
pub(super) fn cell<T>(ui: &mut Ui, load: &Load<T>, ready: impl FnOnce(&mut Ui, &T)) {
    match load {
        Load::Ready(v) => ready(ui, v),
        Load::Pending => {
            ui.spinner();
        }
        Load::Failed(e) => {
            ui.label(RichText::new(t!("erreur", "error")).color(ERROR)).on_hover_text(e);
        }
        Load::Hidden => {
            ui.label(RichText::new("—").weak());
        }
    }
}

pub(super) fn stat(ui: &mut Ui, value: Option<String>) {
    match value {
        Some(v) => ui.label(v),
        None => ui.label(RichText::new("—").weak()),
    };
}

pub(super) fn outcome_text(m: &OwnMatch) -> (String, Color32) {
    let (word, color) = match m.outcome {
        Outcome::Win => (t!("Victoire", "Victory"), WIN),
        Outcome::Loss => (t!("Défaite", "Defeat"), LOSS),
        Outcome::Draw => (t!("Égalité", "Draw"), Color32::GRAY),
    };
    match m.score {
        Some((us, them)) => (format!("{word} {us}-{them}"), color),
        None => (word.to_string(), color),
    }
}

/// « +18 », « -12 », ou « placement » (0 RR, pas encore de rang).
pub(super) fn rr_earned(rr: &RrChange) -> (String, Color32) {
    if rr.is_placement() {
        (t!("placement", "placement").to_string(), Color32::GRAY)
    } else {
        (format!("{:+}", rr.earned), rr_color(rr.earned))
    }
}

pub(super) fn rr_transition(rr: &RrChange) -> String {
    format!(
        // La police par défaut d'egui n'a pas la flèche « → ».
        "{} -> {}",
        rank_text(rr.tier_before, rr.rr_before),
        rank_text(rr.tier_after, rr.rr_after)
    )
}

pub(super) fn rr_color(earned: i64) -> Color32 {
    match earned {
        e if e > 0 => WIN,
        e if e < 0 => LOSS,
        _ => Color32::GRAY,
    }
}

pub(super) fn rank_text(tier: u32, rr: i64) -> String {
    match tier_group(tier) {
        None => tier_name(tier),
        Some(_) => format!("{} · {} RR", tier_name(tier), rr),
    }
}

pub(super) fn rank_label(rank: &Rank) -> String {
    rank_text(rank.tier, rank.ranked_rating)
}

pub(super) fn tier_color(tier: u32) -> Color32 {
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
