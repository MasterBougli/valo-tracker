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
        reasons.push(format!("K/D de {kd:.2}"));
        performance += 1;
    }
    if let Some(acs) = stats.acs().filter(|acs| *acs >= 270.0) {
        reasons.push(format!("ACS de {acs:.0}"));
        performance += 1;
    }
    if let Some(hs) = stats.headshot_percent() {
        let typical = typical_headshot_percent(tier);
        if hs >= typical + 12.0 {
            reasons.push(format!("{hs:.0} % de HS (~{typical:.0} % en moyenne à ce rang)"));
            performance += 1;
        }
    }
    if let Some(wr) = stats.win_rate().filter(|wr| *wr >= 75.0 && stats.matches >= 4) {
        reasons.push(format!("{wr:.0} % de victoires sur {} parties", stats.matches));
        performance += 1;
    }
    if let Some(level) = account_level.filter(|l| *l < LOW_LEVEL) {
        reasons.push(format!("compte niveau {level}"));
    }

    // Un compte récent seul ne suffit pas : il faut au moins deux signaux de jeu.
    (reasons.len() >= SIGNALS_NEEDED && performance >= 2).then_some(reasons)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agg(matches: u32, wins: u32, kills: u32, deaths: u32, score: u32, hs: u32, body: u32) -> Aggregate {
        Aggregate {
            matches,
            wins,
            kills,
            deaths,
            score,
            rounds: matches * 20,
            headshots: hs,
            bodyshots: body,
            ..Default::default()
        }
    }

    #[test]
    fn flags_strong_low_rank_player() {
        // Argent, K/D 2, ACS 300, 35 % HS, 5 victoires sur 5, niveau 22.
        let stats = agg(5, 5, 100, 50, 30_000, 70, 130);
        let reasons = assess(10, None, Some(22), &stats).unwrap();
        assert!(reasons.iter().any(|r| r.contains("niveau 22")));
        assert!(reasons.len() >= 4);
    }

    #[test]
    fn average_player_is_not_flagged() {
        let stats = agg(5, 3, 70, 68, 20_000, 18, 82);
        assert_eq!(assess(10, None, Some(15), &stats), None, "niveau bas mais jeu normal");
    }

    #[test]
    fn high_ranks_and_small_samples_are_ignored() {
        let strong = agg(5, 5, 100, 50, 30_000, 70, 130);
        assert_eq!(assess(24, None, Some(10), &strong), None, "Immortel");
        assert_eq!(assess(0, None, Some(10), &strong), None, "non classé dans l'acte");
        assert_eq!(assess(10, None, Some(10), &agg(2, 2, 40, 20, 12_000, 30, 50)), None, "2 parties");
    }

    #[test]
    fn returning_higher_player_is_not_flagged() {
        let strong = agg(5, 5, 100, 50, 30_000, 70, 130);
        // Argent 2 maintenant, Or 3 à l'acte d'avant : il remonte.
        assert_eq!(assess(10, Some(14), Some(200), &strong), None);
        // Argent 3 à l'acte d'avant : rien n'explique l'écart.
        assert!(assess(10, Some(11), Some(22), &strong).is_some());
    }

    #[test]
    fn hidden_level_needs_more_play_signals() {
        // Niveau caché : il faut trois signaux de jeu.
        let two_signals = agg(5, 3, 100, 50, 30_000, 18, 82);
        assert_eq!(assess(10, None, None, &two_signals), None);
        let three = agg(5, 5, 100, 50, 30_000, 18, 82);
        assert!(assess(10, None, None, &three).is_some());
    }
}
