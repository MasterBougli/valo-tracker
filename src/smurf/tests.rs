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
