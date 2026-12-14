use super::*;

const MATCH: &str = r#"{
    "matchInfo": { "matchId": "m1", "mapId": "/Game/Maps/Ascent/Ascent", "queueID": "competitive",
                   "gameStartMillis": 1000, "gameLengthMillis": 2400000,
                   "seasonId": "act-now", "provisioningFlowID": "Matchmaking" },
    "teams": [
        { "teamId": "Blue", "won": false, "roundsPlayed": 22, "roundsWon": 9 },
        { "teamId": "Red", "won": true, "roundsPlayed": 22, "roundsWon": 13 }
    ],
    "players": [
        { "subject": "me", "teamId": "Blue", "characterId": "agent-jett",
          "stats": { "score": 4400, "roundsPlayed": 22, "kills": 18, "deaths": 17, "assists": 4 } },
        { "subject": "enemy", "gameName": "Pas lu", "teamId": "Red", "characterId": "agent-raze",
          "stats": { "score": 6000, "roundsPlayed": 22, "kills": 25, "deaths": 12, "assists": 3 } }
    ],
    "roundResults": null
}"#;

#[test]
fn builds_own_match() {
    let md: MatchDetails = serde_json::from_str(MATCH).unwrap();
    let m = own_match(&md, "me").unwrap().with_id("m1");
    assert_eq!(m.match_id, "m1");
    assert_eq!(m.outcome, Outcome::Loss);
    assert_eq!(m.score, Some((9, 13)));
    assert_eq!(m.agent_id, "agent-jett");
    assert_eq!((m.line.kills, m.line.score, m.line.rounds), (18, 4400, 22));
    assert!(m.is_competitive());
    assert!(own_match(&md, "stranger").is_none());
}

#[test]
fn score_uses_points_when_rounds_do_not_count() {
    // Escalation : une seule « manche », le score est en points.
    let json = MATCH
        .replace(r#""roundsWon": 9 }"#, r#""roundsWon": 0, "numPoints": 12 }"#)
        .replace(r#""roundsWon": 13 }"#, r#""roundsWon": 1, "numPoints": 13 }"#);
    let md: MatchDetails = serde_json::from_str(&json).unwrap();
    assert_eq!(own_match(&md, "me").unwrap().score, Some((12, 13)));
}

#[test]
fn draw_when_no_team_won() {
    let json = MATCH.replace(r#""won": true"#, r#""won": false"#);
    let md: MatchDetails = serde_json::from_str(&json).unwrap();
    assert_eq!(own_match(&md, "me").unwrap().outcome, Outcome::Draw);
}

fn sample(id: &str, start: u64, queue: &str, kills: u32, agent: &str) -> OwnMatch {
    OwnMatch {
        match_id: id.to_string(),
        start_millis: start,
        length_millis: 0,
        queue_id: queue.to_string(),
        custom: false,
        map_id: "/Game/Maps/Bind/Bind".to_string(),
        season_id: "act".to_string(),
        agent_id: agent.to_string(),
        outcome: Outcome::Win,
        score: Some((13, 5)),
        line: MatchLine { kills, deaths: 10, ..Default::default() },
        rr: None,
        advanced: None,
        weapons: Vec::new(),
        details_version: DETAILS_VERSION,
    }
}

#[test]
fn rank_goal_from_recent_rr() {
    let ranked = |id: &str, outcome: Outcome, earned: i64| {
        let mut m = sample(id, 0, "competitive", 10, "x");
        m.outcome = outcome;
        m.rr = Some(RrChange { tier_before: 9, tier_after: 9, rr_before: 0, rr_after: 0, earned });
        m
    };
    let matches = vec![
        ranked("a", Outcome::Win, 20),
        ranked("b", Outcome::Loss, -15),
        ranked("c", Outcome::Win, 18),
        ranked("d", Outcome::Loss, -17),
    ];
    let g = rank_goal(&matches, 9, 61).unwrap();
    assert_eq!((g.next_tier, g.rr_needed, g.sample), (10, 39, 4));
    assert_eq!((g.avg_win, g.avg_loss), (Some(19.0), Some(16.0)));
    assert_eq!(g.wins_needed, Some(3));
    assert_eq!(g.per_game, Some(1.5));
    // Non classé, ou Immortel et plus : pas d'objectif.
    assert_eq!(rank_goal(&matches, 0, 0), None);
    assert_eq!(rank_goal(&matches, 24, 50), None);
    // Aucune victoire récente : il manque toujours des RR, mais pas d'estimation.
    let g = rank_goal(&matches[1..2], 9, 61).unwrap();
    assert_eq!((g.avg_win, g.wins_needed), (None, None));
}

#[test]
fn stats_by_time_of_day() {
    let hour = 3_600_000;
    let matches = vec![
        sample("a", 9 * hour, "competitive", 10, "x"),
        sample("b", 20 * hour, "competitive", 20, "x"),
        sample("c", 25 * hour, "competitive", 30, "x"),
    ];
    // Heure locale = heure UTC dans ce test.
    let slots = by_day_slot(&matches, |ms| (ms / hour % 24) as u32);
    let count = |slot| slots.iter().find(|(s, _)| *s == slot).unwrap().1.matches;
    assert_eq!(count(DaySlot::Morning), 1);
    assert_eq!(count(DaySlot::Afternoon), 0);
    assert_eq!(count(DaySlot::Evening), 1);
    assert_eq!(count(DaySlot::Night), 1, "1 h du matin");
}

#[test]
fn session_stops_at_a_long_break() {
    let hour = 3_600_000;
    let now = 100 * hour;
    let m = |id: &str, start: u64, outcome: Outcome, earned: Option<i64>| {
        let mut x = sample(id, start, "competitive", 10, "x");
        x.length_millis = hour / 2;
        x.outcome = outcome;
        x.rr = earned.map(|e| RrChange { tier_before: 10, tier_after: 10, rr_before: 50, rr_after: 50, earned: e });
        x
    };
    // Les plus récentes d'abord : 3 parties ce soir, puis une la veille.
    let matches = vec![
        m("c", now - 2 * hour, Outcome::Win, Some(20)),
        m("b", now - 3 * hour, Outcome::Loss, Some(-15)),
        m("a", now - 4 * hour, Outcome::Win, None),
        m("old", now - 30 * hour, Outcome::Win, Some(25)),
    ];
    let s = session(&matches, now).unwrap();
    assert_eq!((s.games, s.wins, s.losses), (3, 2, 1));
    assert_eq!((s.rr, s.ranked), (5, 2));
    // Plus rien depuis 10 h : pas de session en cours.
    assert_eq!(session(&matches, now + 10 * hour), None);
    assert_eq!(session(&[], now), None);
}

#[test]
fn baseline_uses_previous_same_mode() {
    let history = vec![
        sample("a", 1, "competitive", 10, "x"),
        sample("b", 2, "unrated", 30, "x"),
        sample("c", 3, "competitive", 20, "x"),
        sample("d", 4, "competitive", 99, "x"),
    ];
    let current = history[3].clone();
    let base = baseline(&history, &current, 20);
    assert_eq!(base.matches, 2);
    assert_eq!(base.kills, 30);
    assert_eq!(baseline(&history, &current, 1).kills, 20, "seulement la plus récente");
}

#[test]
fn groups_sorted_by_games() {
    let history = vec![
        sample("a", 1, "competitive", 10, "sova"),
        sample("b", 2, "competitive", 10, "jett"),
        sample("c", 3, "competitive", 10, "jett"),
    ];
    let groups = group_by(&history, |m| &m.agent_id);
    assert_eq!(groups[0].0, "jett");
    assert_eq!(groups[0].1.matches, 2);
    assert_eq!(groups[1].0, "sova");
}

#[test]
fn ladder_and_curve() {
    assert_eq!(ladder_value(3, 50), 50);
    assert_eq!(ladder_value(14, 52), 1152);
    assert_eq!(ladder_value(24, 0), 2100);
    assert_eq!(ladder_value(26, 250), 2350);
    assert_eq!(ladder_value(0, 0), 0);

    let mut late = sample("late", 20, "competitive", 0, "x");
    late.rr = Some(RrChange { tier_before: 9, tier_after: 10, rr_before: 90, rr_after: 8, earned: 18 });
    let mut early = sample("early", 10, "competitive", 0, "x");
    early.rr = Some(RrChange { tier_before: 9, tier_after: 9, rr_before: 70, rr_after: 90, earned: 20 });
    let mut placement = sample("p", 5, "competitive", 0, "x");
    placement.rr = Some(RrChange { tier_before: 0, tier_after: 0, rr_before: 0, rr_after: 0, earned: 0 });
    let mut other_act = sample("o", 1, "competitive", 0, "x");
    other_act.season_id = "old".to_string();
    other_act.rr = early.rr;

    let curve = rr_curve(&[late, early, placement, other_act], Some("act"));
    let values: Vec<i64> = curve.iter().map(|p| p.value).collect();
    assert_eq!(values, vec![690, 708]);
}

#[test]
fn relative_times() {
    let now = 10 * 86_400_000;
    assert_eq!(relative_time(now, now), "à l'instant");
    assert_eq!(relative_time(now - 5 * 60_000, now), "il y a 5 min");
    assert_eq!(relative_time(now - 3 * 3_600_000, now), "il y a 3 h");
    assert_eq!(relative_time(now - 30 * 3_600_000, now), "hier");
    assert_eq!(relative_time(now - 4 * 86_400_000, now), "il y a 4 j");
}

#[test]
fn cache_round_trip() {
    let dir = std::env::temp_dir().join(format!("valo-tracker-test-{}", std::process::id()));
    let path = dir.join("historique.json");
    let matches = vec![sample("a", 1, "competitive", 10, "x"), sample("b", 2, "unrated", 5, "y")];
    save_to(&path, &matches).unwrap();
    let loaded = load_from(&path);
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].match_id, "b", "plus récente d'abord");
    assert_eq!(loaded[1], matches[0]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(load_from(&path).is_empty());
}
