//! Indicateur « smurf probable » : un joueur qui joue nettement au-dessus de
//! son rang, souvent avec un compte récent. Ce n'est qu'une estimation à partir
//! de quelques parties, jamais une preuve : l'interface affiche toujours les
//! raisons à côté.

use crate::stats::Aggregate;

/// Au-delà de Diamant, jouer « au-dessus de son rang » n'a plus grand sens.
const MAX_TIER: u32 = 20;
const MIN_MATCHES: u32 = 3;
const LOW_LEVEL: u32 = 40;
const SIGNALS_NEEDED: usize = 3;

/// %HS moyen approximatif par palier (Fer → Diamant), en %.
fn typical_headshot_percent(tier: u32) -> f32 {
    match tier {
        3..=5 => 12.0,
        6..=8 => 14.0,
        9..=11 => 16.0,
        12..=14 => 18.0,
        15..=17 => 20.0,
        _ => 22.0,
    }
}

/// Rangs d'écart (3 paliers = un rang) avec l'acte précédent à partir
/// desquels le joueur est vu comme quelqu'un qui remonte, pas comme un smurf.
const RETURNING_GAP: u32 = 3;

/// Raisons qui font penser à un smurf, ou `None` si rien de net.
///
/// `previous_tier` : rang de son dernier acte classé, s'il est visible.
pub fn assess(
    tier: u32,
    previous_tier: Option<u32>,
    account_level: Option<u32>,
    stats: &Aggregate,
) -> Option<Vec<String>> {
    // Non classé dans l'acte : pas de rang auquel comparer (un très bon joueur
    // qui n'a pas encore joué cet acte serait signalé à tort).
    if !(3..=MAX_TIER).contains(&tier) || stats.matches < MIN_MATCHES {
        return None;
    }
    // Bien plus haut à l'acte d'avant : il remonte à son niveau.
    if previous_tier.is_some_and(|p| p >= tier + RETURNING_GAP) {
        return None;
    }
    let mut reasons = Vec::new();
    let mut performance = 0;

    if let Some(kd) = stats.kd().filter(|kd| *kd >= 1.6) {
        reasons.push(tf!("K/D de {kd:.2}", "K/D of {kd:.2}"));
        performance += 1;
    }
    if let Some(acs) = stats.acs().filter(|acs| *acs >= 270.0) {
        reasons.push(tf!("ACS de {acs:.0}", "ACS of {acs:.0}"));
        performance += 1;
    }
    if let Some(hs) = stats.headshot_percent() {
        let typical = typical_headshot_percent(tier);
        if hs >= typical + 12.0 {
            reasons.push(tf!(
                "{hs:.0} % de HS (~{typical:.0} % en moyenne à ce rang)",
                "{hs:.0} % HS (~{typical:.0} % average at this rank)"
            ));
            performance += 1;
        }
    }
    if let Some(wr) = stats.win_rate().filter(|wr| *wr >= 75.0 && stats.matches >= 4) {
        reasons.push(tf!(
            "{wr:.0} % de victoires sur {} parties",
            "{wr:.0} % win rate over {} matches",
            stats.matches
        ));
        performance += 1;
    }
    if let Some(level) = account_level.filter(|l| *l < LOW_LEVEL) {
        reasons.push(tf!("compte niveau {level}", "account level {level}"));
    }

    // Un compte récent seul ne suffit pas : il faut au moins deux signaux de jeu.
    (reasons.len() >= SIGNALS_NEEDED && performance >= 2).then_some(reasons)
}

#[cfg(test)]
mod tests;
