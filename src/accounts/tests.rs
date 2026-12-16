use super::*;

/// Une réponse du jeu, avec la forme observée (identifiants inventés).
const SAMPLE: &str = r#"{
  "Subject": "aaaaaaaa-0000-0000-0000-000000000000",
  "Penalties": [
    {"ID": "p1", "IssuingGameStartUnixMillis": 1796939446845, "IssuingMatchID": "",
     "Expiry": "2026-12-10T21:51:46.845539058Z", "GamesRemaining": 1, "InfractionID": "i1",
     "PenaltyInfo": null, "GameBanEffect": null, "QueueRestrictionEffect": null,
     "WarningEffect": {"WarningType": "TEXT_CHAT_BANNED_RANKED_BAN", "WarningTier": 0}},
    {"ID": "p2", "IssuingGameStartUnixMillis": 1796939446845, "IssuingMatchID": "",
     "Expiry": "2026-12-24T21:51:46.591Z", "GamesRemaining": 0, "InfractionID": "i1",
     "WarningEffect": null,
     "QueueRestrictionEffect": {"QueueIDs": ["competitive", "unrated", "spikerush"], "ExpireAtSeasonEnd": false}},
    {"ID": "p3", "IssuingGameStartUnixMillis": 1796939446881, "IssuingMatchID": "",
     "Expiry": "2026-12-10T21:51:46.881066946Z", "GamesRemaining": 1, "InfractionID": "i2",
     "WarningEffect": {"WarningType": "TEXT_CHAT_BANNED_RANKED_BAN", "WarningTier": 0}},
    {"ID": "p4", "IssuingGameStartUnixMillis": 1796939446881, "IssuingMatchID": "",
     "Expiry": "2026-12-24T21:51:46.628Z", "GamesRemaining": 0, "InfractionID": "i2",
     "QueueRestrictionEffect": {"QueueIDs": ["competitive", "unrated", "spikerush"], "ExpireAtSeasonEnd": false}}
  ],
  "Infractions": [
    {"ID": "i1", "Name": "custom_CPD_COMMS_RESTRICTION", "RatingName": "comms"},
    {"ID": "i2", "Name": "custom_CPD_COMMS_RESTRICTION", "RatingName": "comms"}
  ],
  "Version": 1796939506882
}"#;

fn sample() -> Vec<Penalty> {
    penalties_from(&serde_json::from_str::<PenaltiesResponse>(SAMPLE).unwrap())
}

#[test]
fn iso_dates() {
    assert_eq!(parse_iso_millis("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(parse_iso_millis("2000-03-01T00:00:00.000Z"), Some(951_868_800_000));
    assert_eq!(parse_iso_millis("2026-12-24T21:51:46.591Z"), Some(1_798_149_106_591));
    // Nanosecondes : seules les millisecondes comptent.
    assert_eq!(parse_iso_millis("2026-12-10T21:51:46.845539058Z"), Some(1_796_939_506_845));
    assert_eq!(parse_iso_millis("2026-12-10T21:51:46.5Z"), Some(1_796_939_506_500));
    assert_eq!(parse_iso_millis("pas une date"), None);
    assert_eq!(parse_iso_millis("2026-13-10T21:51:46Z"), None);
}

#[test]
fn penalties_are_read_and_deduplicated() {
    let list = sample();
    // 4 entrées dans la réponse, 2 sanctions différentes ; la plus grave d'abord.
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].kind, PenaltyKind::QueueRestriction(QueueScope::All));
    assert_eq!(list[0].expiry_millis, Some(1_798_149_106_591));
    assert_eq!(list[0].reason.as_deref(), Some("comms"));
    assert_eq!(list[1].kind, PenaltyKind::Warning("TEXT_CHAT_BANNED_RANKED_BAN".to_string()));
    assert_eq!(list[1].kind.detail().as_deref(), Some("text chat banned ranked ban"));
}

#[test]
fn active_penalties_follow_the_clock() {
    let account = Account {
        penalties: sample(),
        ..Account::default()
    };
    let dec_16 = parse_iso_millis("2026-12-16T12:00:00Z").unwrap();
    let active = account.active_penalties(dec_16);
    assert_eq!(active.len(), 1, "l'avertissement du 10 est terminé");
    assert!(!active[0].kind.is_warning());
    let dec_25 = parse_iso_millis("2026-12-25T00:00:00Z").unwrap();
    assert!(account.active_penalties(dec_25).is_empty());
}

#[test]
fn empty_and_null_responses() {
    for body in [r#"{}"#, r#"{"Penalties": null, "Infractions": null}"#, r#"{"Penalties": []}"#] {
        let resp: PenaltiesResponse = serde_json::from_str(body).unwrap();
        assert!(penalties_from(&resp).is_empty(), "{body}");
    }
}

#[test]
fn queue_scope_and_unknown_effects() {
    let body = r#"{"Penalties": [
        {"Expiry": "2030-01-01T00:00:00Z", "QueueRestrictionEffect": {"QueueIDs": ["competitive", "premier"]}},
        {"Expiry": "2030-01-01T00:00:00Z", "QueueRestrictionEffect": {"QueueIDs": ["swiftplay"]}},
        {"Expiry": "2030-01-01T00:00:00Z", "GameBanEffect": {}},
        {"Expiry": null, "SomethingNewEffect": {"A": 1}},
        {"Expiry": "2030-01-01T00:00:00Z", "RiotRestrictionEffect": {"RestrictionType": "VOICE_CHAT_MUTED"}}
    ]}"#;
    let list = penalties_from(&serde_json::from_str::<PenaltiesResponse>(body).unwrap());
    let kinds: Vec<&PenaltyKind> = list.iter().map(|p| &p.kind).collect();
    assert_eq!(
        kinds,
        [
            &PenaltyKind::GameBan,
            &PenaltyKind::QueueRestriction(QueueScope::Competitive),
            &PenaltyKind::QueueRestriction(QueueScope::Some(1)),
            &PenaltyKind::RiotRestriction("VOICE_CHAT_MUTED".to_string()),
            &PenaltyKind::Other("SomethingNewEffect".to_string()),
        ]
    );
    // Sans date de fin : toujours en cours.
    assert!(list[4].is_active(u64::MAX - 1));
    assert_eq!(list[4].kind.detail().as_deref(), Some("somethingnew"));
    assert_eq!(list[1].kind.label(), "Classé bloqué");
}

#[test]
fn config_dir_names() {
    let id = "0a1b2c3d-4e5f-6071-8293-a4b5c6d7e8f9";
    assert_eq!(parse_config_dir(&format!("{id}-eu")), Some((id.to_string(), "eu".to_string())));
    assert_eq!(parse_config_dir(&format!("{id}-na")), Some((id.to_string(), "na".to_string())));
    // Autres dossiers du jeu, ou noms qui ne sont pas un identifiant de compte.
    for other in ["WindowsClient", "CrashReportClient", "Pseudo-00112233445566778899AABBCCDDEEFF-eu", id, &format!("{id}-"), &format!("{id}-EU"), &format!("{}-eu", id.to_uppercase())] {
        assert_eq!(parse_config_dir(other), None, "{other}");
    }
}

fn local(puuid: &str, last_played: u64) -> LocalAccount {
    LocalAccount {
        puuid: puuid.to_string(),
        shard: "eu".to_string(),
        last_played: Some(last_played),
    }
}

#[test]
fn merge_adds_new_accounts_and_keeps_removed_ones_out() {
    let mut list = Vec::new();
    assert!(merge_local(&mut list, &[local("a", 10), local("b", 20)]));
    assert_eq!(list.len(), 2);
    // Rien de nouveau : pas de réécriture du fichier.
    assert!(!merge_local(&mut list, &[local("a", 10), local("b", 20)]));
    // Une date plus récente est reprise.
    assert!(merge_local(&mut list, &[local("a", 30)]));
    assert_eq!(list[0].last_played, Some(30));

    list[1].name = Some("B#EUW".to_string());
    list[1].level = Some(40);
    remove(&mut list, "b");
    assert!(list[1].removed && list[1].name.is_none() && list[1].level.is_none());
    // Son dossier existe toujours : il ne revient pas tout seul.
    assert!(!merge_local(&mut list, &[local("b", 99)]));
    assert_eq!(visible(&list, None).len(), 1);
    // S'y connecter le remet dans la liste.
    connect(&mut list, "b", "eu");
    assert_eq!(visible(&list, None).len(), 2);
}

#[test]
fn connected_account_comes_first_then_most_recent() {
    let mut list = Vec::new();
    merge_local(&mut list, &[local("old", 10), local("recent", 300), local("me", 100)]);
    connect(&mut list, "new", "eu");
    let order: Vec<String> = visible(&list, Some("me")).into_iter().map(|a| a.puuid).collect();
    assert_eq!(order, ["me", "recent", "old", "new"]);
    restore_all(&mut list);
    assert_eq!(visible(&list, None)[0].puuid, "recent");
}

#[test]
fn file_round_trip() {
    let dir = std::env::temp_dir().join(format!("valo-tracker-test-comptes-{}", std::process::id()));
    let path = dir.join("comptes.json");
    let accounts = vec![Account {
        puuid: "a".to_string(),
        shard: "eu".to_string(),
        name: Some("A#EUW".to_string()),
        level: Some(97),
        penalties: sample(),
        seen_at: Some(5),
        ..Account::default()
    }];
    save_to(&path, &accounts).unwrap();
    assert_eq!(load_from(&path), accounts);
    // Fichier absent ou illisible : liste vide, pas d'erreur.
    assert!(load_from(&dir.join("absent.json")).is_empty());
    std::fs::write(&path, b"{").unwrap();
    assert!(load_from(&path).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reasons_in_plain_words() {
    assert_eq!(reason_label("comms"), "communication (chat écrit ou vocal)");
    assert_eq!(reason_label("something_else"), "something else");
}

#[test]
fn older_files_stay_readable() {
    // Un rang écrit sans tous ses champs (version plus ancienne) ne vide pas la liste.
    let body = r#"{"version": 1, "accounts": [
        {"puuid": "a", "shard": "eu", "rank": {"tier": 12, "ranked_rating": 40}, "level": 31}
    ]}"#;
    let dir = std::env::temp_dir().join(format!("valo-tracker-test-anciens-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("comptes.json");
    std::fs::write(&path, body).unwrap();
    let list = load_from(&path);
    let _ = std::fs::remove_dir_all(dir);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].rank.map(|r| (r.tier, r.ranked_rating, r.peak_hidden)), Some((12, 40, false)));
    assert_eq!(list[0].level, Some(31));
    assert!(list[0].penalties.is_empty() && !list[0].removed);
}
