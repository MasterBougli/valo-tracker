use super::*;

#[test]
fn incognito_is_read_and_fails_closed() {
    let json = r#"{
        "MapID": "/Game/Maps/Ascent/Ascent",
        "ProvisioningFlow": "Matchmaking",
        "MatchmakingData": { "QueueID": "competitive", "IsRanked": true },
        "Players": [
            { "Subject": "a", "TeamID": "Blue", "CharacterID": "x",
              "PlayerIdentity": { "Subject": "a", "Incognito": false, "HideAccountLevel": false },
              "IsCoach": false },
            { "Subject": "b", "TeamID": "Red", "CharacterID": "y",
              "PlayerIdentity": { "Subject": "b", "Incognito": true, "HideAccountLevel": true },
              "IsCoach": false },
            { "Subject": "c", "TeamID": "Red", "CharacterID": "z" },
            { "Subject": "d", "TeamID": "Red", "CharacterID": "w",
              "PlayerIdentity": { "Subject": "d" } }
        ]
    }"#;
    let m: CoreGameMatch = serde_json::from_str(json).unwrap();
    let hidden: Vec<bool> = m.players.iter().map(|p| p.is_incognito()).collect();
    // a : visible ; b : masqué ; c et d : info absente -> traités comme masqués.
    assert_eq!(hidden, vec![false, true, true, true]);
    assert_eq!(m.matchmaking.unwrap().queue_id, "competitive");
}

#[test]
fn account_level_respects_hide_flag() {
    let json = r#"{
        "Players": [
            { "Subject": "a", "PlayerIdentity": { "AccountLevel": 25, "HideAccountLevel": false } },
            { "Subject": "b", "PlayerIdentity": { "AccountLevel": 25, "HideAccountLevel": true } },
            { "Subject": "c", "PlayerIdentity": { "AccountLevel": 25 } },
            { "Subject": "d" }
        ]
    }"#;
    let m: CoreGameMatch = serde_json::from_str(json).unwrap();
    let levels: Vec<Option<u32>> = m.players.iter().map(|p| p.visible_account_level()).collect();
    // Niveau caché ou drapeau absent : on ne le lit pas.
    assert_eq!(levels, vec![Some(25), None, None, None]);
}

#[test]
fn pregame_reads_only_ally_team() {
    let json = r#"{
        "ID": "m1",
        "MapID": "/Game/Maps/Ascent/Ascent",
        "QueueID": "competitive",
        "ProvisioningFlowID": "Matchmaking",
        "Teams": [{ "TeamID": "Red", "Players": [{ "Subject": "enemy" }] }],
        "AllyTeam": { "TeamID": "Blue", "Players": [
            { "Subject": "a", "CharacterID": "x", "CharacterSelectionState": "locked",
              "PlayerIdentity": { "Incognito": false, "AccountLevel": 40, "HideAccountLevel": false } },
            { "Subject": "b", "CharacterID": "y", "CharacterSelectionState": "selected",
              "PlayerIdentity": { "Incognito": true } },
            { "Subject": "c", "CharacterID": "", "CharacterSelectionState": "" }
        ] },
        "EnemyTeam": null
    }"#;
    let m: PregameMatch = serde_json::from_str(json).unwrap();
    let team = m.ally_team.unwrap();
    assert_eq!(team.team_id, "Blue");
    let summary: Vec<(&str, bool, bool)> = team
        .players
        .iter()
        .map(|p| (p.subject.as_str(), p.is_incognito(), p.is_locked()))
        .collect();
    assert_eq!(summary, vec![("a", false, true), ("b", true, false), ("c", true, false)]);
    assert_eq!(team.players[0].visible_account_level(), Some(40));
}
