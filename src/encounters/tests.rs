use super::*;

fn seat<'a>(puuid: &'a str, team: &'a str, hidden: bool) -> Seat<'a> {
    Seat { puuid, team, hidden }
}

fn game(id: &str, millis: u64, allies: &[&str], opponents: &[&str]) -> SeenMatch {
    SeenMatch {
        match_id: id.to_string(),
        seen_millis: millis,
        map_id: format!("/Game/Maps/{id}"),
        allies: allies.iter().map(|s| s.to_string()).collect(),
        opponents: opponents.iter().map(|s| s.to_string()).collect(),
    }
}

#[test]
fn hidden_players_me_and_party_are_never_recorded() {
    let party: HashSet<String> = ["me", "friend"].iter().map(|s| s.to_string()).collect();
    let seats = vec![
        seat("me", "Blue", false),
        seat("friend", "Blue", false),
        seat("mate", "Blue", false),
        seat("ghost", "Blue", true),
        seat("enemy", "Red", false),
        seat("enemy-ghost", "Red", true),
    ];
    let seen = seen_match("m1", "/Game/Maps/Ascent/Ascent", 5, "me", "Blue", seats, &party);
    assert_eq!(seen.allies, vec!["mate"]);
    assert_eq!(seen.opponents, vec!["enemy"]);
}

#[test]
fn counts_with_and_against_and_keeps_last() {
    let mut log = SeenLog::default();
    log.record(game("old", 100, &["p"], &[]));
    log.record(game("mid", 200, &[], &["p"]));
    log.record(game("new", 300, &["q"], &[]));
    let met = log.met("p", "now").unwrap();
    assert_eq!((met.with, met.against), (1, 1));
    assert!(!met.last_ally);
    assert_eq!(met.last_match_id, "mid");
    assert_eq!(log.met("nobody", "now"), None);
    // La partie en cours ne compte pas.
    assert_eq!(log.met("q", "new"), None);
    assert_eq!(log.latest("new").unwrap().match_id, "mid");
}

#[test]
fn record_replaces_and_trims() {
    let mut log = SeenLog::default();
    for i in 0..(MAX_SEEN as u64 + 5) {
        log.record(game(&format!("m{i}"), i, &["p"], &[]));
    }
    log.record(game("m3", 9999, &[], &["p"]));
    assert_eq!(log.matches.len(), MAX_SEEN);
    assert_eq!(log.matches[0].match_id, "m3");
    assert_eq!(log.matches.iter().filter(|m| m.match_id == "m3").count(), 1);
}

#[test]
fn file_round_trip() {
    let dir = std::env::temp_dir().join(format!("valo-tracker-croises-test-{}", std::process::id()));
    let path = dir.join("croises-test.json");
    let mut log = SeenLog::default();
    log.record(game("a", 1, &["p"], &["q"]));
    log.save_to(&path).unwrap();
    let back = SeenLog::load_from(&path);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(back.matches, log.matches);
}
