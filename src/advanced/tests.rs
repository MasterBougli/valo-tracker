use super::*;

/// Deux manches en 2 contre 2 (moi + m contre e1 + e2).
/// Manche 1 : je fais le premier kill, m meurt, je gagne le 1 contre 1 et je pose.
/// Manche 2 : je meurs en premier, m tue mon tueur 2 s après (échange), on perd.
const MATCH: &str = r#"{
    "matchInfo": { "queueID": "competitive", "provisioningFlowID": "Matchmaking" },
    "teams": [ { "teamId": "Blue", "won": true }, { "teamId": "Red", "won": false } ],
    "players": [
        { "subject": "me", "teamId": "Blue" }, { "subject": "m", "teamId": "Blue" },
        { "subject": "e1", "teamId": "Red" }, { "subject": "e2", "teamId": "Red" }
    ],
    "roundResults": [
        { "roundNum": 0, "winningTeam": "Blue", "winningTeamRole": "Attacker",
          "roundResultCode": "Elimination", "bombPlanter": "me", "playerStats": [
            { "subject": "me",
              "economy": { "loadoutValue": 800, "weapon": "GHOST", "spent": 800 },
              "damage": [ { "receiver": "e1", "damage": 150, "headshots": 1, "bodyshots": 2, "legshots": 0 },
                          { "receiver": "e2", "damage": 140, "headshots": 0, "bodyshots": 3, "legshots": 1 } ],
              "kills": [
                { "killer": "me", "victim": "e1", "roundTime": 10000, "assistants": [],
                  "finishingDamage": { "damageType": "Weapon", "damageItem": "GHOST" } },
                { "killer": "me", "victim": "e2", "roundTime": 40000, "assistants": [],
                  "finishingDamage": { "damageType": "Ability", "damageItem": "Ultimate" } } ] },
            { "subject": "e2", "kills": [
                { "killer": "e2", "victim": "m", "roundTime": 20000, "assistants": ["e1"] } ] }
        ] },
        { "roundNum": 1, "winningTeam": "Red", "winningTeamRole": "Defender",
          "roundResult": "Round timer expired", "playerStats": [
            { "subject": "me",
              "economy": { "loadoutValue": 3900, "weapon": "VANDAL", "spent": 2900 } },
            { "subject": "e1", "kills": [
                { "killer": "e1", "victim": "me", "roundTime": 5000, "assistants": null,
                  "finishingDamage": { "damageType": "Weapon", "damageItem": "OPERATOR" } } ] },
            { "subject": "m", "kills": [
                { "killer": "m", "victim": "e1", "roundTime": 7000, "assistants": ["me"] } ] },
            { "subject": "e2", "kills": [
                { "killer": "e2", "victim": "m", "roundTime": 30000 } ] }
        ] }
    ]
}"#;

fn rounds(json: &str) -> Breakdown {
    let md: MatchDetails = serde_json::from_str(json).unwrap();
    breakdown(&md, "me").unwrap()
}

#[test]
fn round_by_round_stats() {
    let a = advanced_line(&rounds(MATCH));
    assert_eq!(a.rounds, 2);
    assert_eq!((a.first_kills, a.first_deaths), (1, 1));
    assert_eq!(a.kast_rounds, 2, "manche 1 : kills ; manche 2 : assist et mort échangée");
    assert_eq!((a.clutches, a.clutches_won), (1, 1));
    assert_eq!((a.plants, a.defuses), (1, 0));
    assert_eq!((a.pistol_rounds, a.pistol_won), (1, 1));
    assert_eq!(a.kast_percent(), Some(100.0));
}

#[test]
fn rounds_from_my_side() {
    let b = rounds(MATCH);
    let (r1, r2) = (&b.rounds[0], &b.rounds[1]);
    assert_eq!((r1.number, r1.won, r1.side), (1, true, Some(Side::Attack)));
    assert_eq!(r1.end, RoundEnd::Elimination);
    assert_eq!(r1.kills, vec!["ghost".to_string(), ABILITY.to_string()]);
    assert_eq!((r1.damage, r1.headshots, r1.bodyshots, r1.legshots), (290, 1, 5, 1));
    assert_eq!(r1.clutch, Some(1));
    assert!(r1.pistol && !r1.died());
    // Les défenseurs (Red) gagnent : tu étais donc en attaque.
    assert_eq!((r2.number, r2.won, r2.side), (2, false, Some(Side::Attack)));
    assert_eq!(r2.end, RoundEnd::Time);
    assert_eq!(r2.killed_by.as_deref(), Some("operator"));
    assert_eq!((r2.assists, r2.loadout, r2.weapon.as_str()), (1, 3900, "vandal"));
    assert!(!r2.pistol);
}

#[test]
fn weapons_and_economy() {
    let w = weapon_lines(&rounds(MATCH));
    let get = |id: &str| w.iter().find(|l| l.id == id).cloned().unwrap_or_default();
    let ghost = get("ghost");
    assert_eq!((ghost.kills, ghost.rounds, ghost.headshots, ghost.bodyshots), (1, 1, 1, 5));
    assert_eq!(ghost.buy_rounds, 0, "manche pistolet : pas un achat");
    let vandal = get("vandal");
    assert_eq!((vandal.kills, vandal.rounds, vandal.buy_rounds, vandal.buy_won), (0, 1, 1, 0));
    assert_eq!(get(ABILITY).kills, 1);
    assert_eq!(get("operator"), WeaponLine::default(), "l'arme de ton tueur ne compte pas");

    let mut total = BTreeMap::new();
    merge_weapons(&mut total, &w);
    merge_weapons(&mut total, &w);
    assert_eq!(total["ghost"].kills, 2);
    assert_eq!(total["ghost"].id, "ghost");
}

#[test]
fn late_trade_does_not_count() {
    let json = MATCH.replace(
        r#""roundTime": 7000, "assistants": ["me"]"#,
        r#""roundTime": 12000"#,
    );
    assert_eq!(advanced_line(&rounds(&json)).kast_rounds, 1);
}

#[test]
fn other_modes_are_skipped() {
    let json = MATCH.replace(r#""queueID": "competitive""#, r#""queueID": "deathmatch""#);
    let md: MatchDetails = serde_json::from_str(&json).unwrap();
    assert_eq!(breakdown(&md, "me"), None);
    let md: MatchDetails = serde_json::from_str(MATCH).unwrap();
    assert_eq!(breakdown(&md, "absent"), None);
    // Swiftplay : stats de manches, mais pas d'économie normale.
    let json = MATCH.replace(r#""queueID": "competitive""#, r#""queueID": "swiftplay""#);
    let b = rounds(&json);
    assert!(!b.standard_economy);
    assert_eq!(advanced_line(&b).pistol_rounds, 0);
}
