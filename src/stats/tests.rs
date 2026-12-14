use super::*;

const MATCH: &str = r#"{
    "matchInfo": { "queueID": "competitive" },
    "teams": [
        { "teamId": "Blue", "won": true, "roundsPlayed": 20, "roundsWon": 13, "numPoints": 13 },
        { "teamId": "Red", "won": false, "roundsPlayed": 20, "roundsWon": 7, "numPoints": 7 }
    ],
    "players": [
        { "subject": "me", "gameName": "x", "tagLine": "y", "teamId": "Blue", "characterId": "jett",
          "stats": { "score": 4000, "roundsPlayed": 20, "kills": 20, "deaths": 15, "assists": 6 } },
        { "subject": "other", "teamId": "Red",
          "stats": { "kills": 10, "deaths": 0, "assists": 2 } }
    ],
    "roundResults": [
        { "roundNum": 0, "playerStats": [
            { "subject": "me", "damage": [
                { "receiver": "e1", "damage": 150, "legshots": 0, "bodyshots": 1, "headshots": 1 },
                { "receiver": "e2", "damage": 40.5, "legshots": 1, "bodyshots": 1, "headshots": 0 }
            ] },
            { "subject": "other", "damage": null }
        ] },
        { "roundNum": 1, "playerStats": [
            { "subject": "me", "damage": [
                { "receiver": "e1", "damage": 160, "legshots": 0, "bodyshots": 0, "headshots": 2 }
            ] }
        ] }
    ]
}"#;

#[test]
fn summarize_match() {
    let md: MatchDetails = serde_json::from_str(MATCH).unwrap();
    let s = summarize(&md);
    let me = s["me"];
    assert_eq!((me.kills, me.deaths, me.assists), (20, 15, 6));
    assert_eq!((me.score, me.rounds), (4000, 20));
    assert_eq!((me.headshots, me.bodyshots, me.legshots), (3, 2, 1));
    assert_eq!(me.damage, 350.5);
    assert!(me.won);
    assert!(!s["other"].won);
    assert_eq!(s["other"].headshots, 0);
}

fn line(kills: u32, deaths: u32, assists: u32, hs: u32, body: u32, won: bool) -> MatchLine {
    MatchLine {
        kills,
        deaths,
        assists,
        score: kills * 200,
        rounds: 20,
        damage: kills as f64 * 150.0,
        headshots: hs,
        bodyshots: body,
        legshots: 0,
        won,
    }
}

#[test]
fn aggregate_math() {
    let mut agg = Aggregate::default();
    assert_eq!(agg.average_kda(), None);
    assert_eq!(agg.headshot_percent(), None);
    assert_eq!(agg.acs(), None);
    agg.add(&line(20, 10, 4, 1, 3, true));
    agg.add(&line(10, 10, 6, 1, 3, false));
    assert_eq!(agg.average_kda(), Some((15.0, 10.0, 5.0)));
    assert_eq!(agg.kd(), Some(1.5));
    assert_eq!(agg.headshot_percent(), Some(25.0));
    assert_eq!(agg.acs(), Some(150.0));
    assert_eq!(agg.adr(), Some(112.5));
    assert_eq!(agg.win_rate(), Some(50.0));
}

#[test]
fn kd_with_no_deaths() {
    let agg = Aggregate::of(&[MatchLine { kills: 7, ..Default::default() }]);
    assert_eq!(agg.kd(), Some(7.0));
}

const MMR: &str = r#"{
    "QueueSkills": { "competitive": { "SeasonalInfoBySeasonID": {
        "act-now": { "SeasonID": "act-now", "CompetitiveTier": 14, "RankedRating": 52,
                     "WinsByTier": { "13": 4, "16": 2, "14": 7 } },
        "act-old": { "SeasonID": "act-old", "CompetitiveTier": 9, "RankedRating": 10, "WinsByTier": null }
    } } },
    "LatestCompetitiveUpdate": { "TierAfterUpdate": 13, "RankedRatingAfterUpdate": 80 },
    "IsActRankBadgeHidden": false
}"#;

/// Actes du plus récent au plus ancien, `active` en cours.
fn acts(active: Option<&str>, history: &[&str]) -> Acts {
    Acts {
        active: active.map(str::to_string),
        history: history.iter().map(|s| s.to_string()).collect(),
    }
}

#[test]
fn rank_and_peak() {
    let mmr: Mmr = serde_json::from_str(MMR).unwrap();
    let r = rank_info(&mmr, &acts(Some("act-now"), &["act-now", "act-old"]), false);
    assert_eq!((r.tier, r.ranked_rating, r.peak_tier), (14, 52, Some(16)));
    assert_eq!(r.previous_tier, Some(9));
    assert_eq!(r.career_peak, Some(16));
    let old = rank_info(&mmr, &acts(Some("act-old"), &["act-old"]), false);
    assert_eq!((old.tier, old.peak_tier, old.previous_tier), (9, Some(9), None));
    // Nouvel acte pas encore joué : non classé, mais l'acte d'avant est connu.
    let new = rank_info(&mmr, &acts(Some("act-new"), &["act-new", "act-now", "act-old"]), false);
    assert_eq!((new.tier, new.previous_tier, new.career_peak), (0, Some(14), Some(16)));
    let latest = rank_info(&mmr, &Acts::default(), false);
    assert_eq!((latest.tier, latest.ranked_rating), (13, 80));
}

#[test]
fn hidden_badge_hides_past_ranks() {
    let mut mmr: Mmr = serde_json::from_str(MMR).unwrap();
    mmr.is_act_rank_badge_hidden = true;
    let all = acts(Some("act-now"), &["act-now", "act-old"]);
    let other = rank_info(&mmr, &all, false);
    assert!(other.peak_hidden);
    assert_eq!((other.peak_tier, other.previous_tier, other.career_peak), (None, None, None));
    assert_eq!(other.tier, 14, "le rang actuel reste affiché");
    let me = rank_info(&mmr, &all, true);
    assert_eq!((me.peak_tier, me.previous_tier), (Some(16), Some(9)));
}

#[test]
fn empty_seasonal_info() {
    let empty: Mmr = serde_json::from_str(
        r#"{ "QueueSkills": { "competitive": { "SeasonalInfoBySeasonID": null } } }"#,
    )
    .unwrap();
    let r = rank_info(&empty, &acts(Some("act-now"), &["act-now"]), false);
    assert_eq!((r.tier, r.previous_tier, r.career_peak), (0, None, None));
}

#[test]
fn acts_skip_future_and_pre_ascendant_acts() {
    let a = Acts::new(vec![
        ("e4".to_string(), "2022-01-11T00:00:00Z".to_string(), false),
        ("now".to_string(), "2026-11-04T13:00:00Z".to_string(), true),
        ("next".to_string(), "2027-01-06T13:00:00Z".to_string(), false),
        ("before".to_string(), "2026-08-26T13:00:00Z".to_string(), false),
    ]);
    assert_eq!(a.active.as_deref(), Some("now"));
    assert_eq!(a.history, vec!["now", "before"]);
}

fn won(won: bool) -> MatchLine {
    MatchLine { won, kills: 10, deaths: 10, ..Default::default() }
}

#[test]
fn streak_and_agent_stats() {
    let s = PlayerStats::new(vec![
        ("jett".into(), won(false)),
        ("jett".into(), won(false)),
        ("sova".into(), won(false)),
        ("jett".into(), won(true)),
    ]);
    assert_eq!(s.streak(), Some((false, 3)));
    assert_eq!(s.on_agent("JETT").matches, 3);
    assert_eq!(s.on_agent("omen").matches, 0);
    let short = PlayerStats::new(vec![("jett".into(), won(true)), ("jett".into(), won(false))]);
    assert_eq!(short.streak(), None);
    assert_eq!(PlayerStats::default().streak(), None);
}

#[test]
fn premades_from_last_matches() {
    let party = |p: &str| LiveLine { party_id: p.to_string(), ..Default::default() };
    // Dernière partie de a : a et b dans le même groupe, c ailleurs.
    // Dernière partie de d : d et e ensemble, mais e est dans l'autre équipe.
    let matches: HashMap<String, HashMap<String, LiveLine>> = [
        ("m-a".to_string(), [("a", party("p1")), ("b", party("p1")), ("c", party("p2"))]
            .into_iter().map(|(k, v)| (k.to_string(), v)).collect()),
        ("m-d".to_string(), [("d", party("p9")), ("e", party("p9"))]
            .into_iter().map(|(k, v)| (k.to_string(), v)).collect()),
    ]
    .into();
    let last: HashMap<String, String> = [("a", "m-a"), ("d", "m-d")]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let players: Vec<(String, String)> = [("a", "Blue"), ("b", "Blue"), ("c", "Blue"), ("d", "Red"), ("e", "Blue")]
        .into_iter()
        .map(|(p, t)| (p.to_string(), t.to_string()))
        .collect();
    let groups = premades(&players, &last, &matches);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups["a"], groups["b"]);
    assert!(!groups.contains_key("c") && !groups.contains_key("d") && !groups.contains_key("e"));
}
