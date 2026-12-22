use super::*;

#[test]
fn parse_lockfile() {
    let lock = Lockfile::parse("Riot Client:12345:54321:s3cr3t:https\n").unwrap();
    assert_eq!(lock.port, 54321);
    assert_eq!(lock.password, "s3cr3t");
    assert!(Lockfile::parse("garbage").is_err());
}

#[test]
fn login_of_the_signed_in_account() {
    // Forme de la réponse du Riot Client (valeurs inventées) : du JSON dans une chaîne.
    let login = |user_info: &str| {
        let body = serde_json::json!({ "userInfo": user_info }).to_string();
        serde_json::from_str::<UserInfoResponse>(&body).unwrap().login_of("moi")
    };
    let mon_login = Login::new("mon_login");
    assert!(mon_login.is_some());
    let body = r#"{"sub": "moi", "country": "fra", "pw": {"cng_at": 1700000000000, "reset": false},
        "acct": {"game_name": "Pseudo", "tag_line": "EUW"}, "lol": null,
        "preferred_username": "mon_login", "username": "mon_login"}"#;
    assert!(login(body) == mon_login);
    // Un login ne sort jamais dans un message.
    assert!(!format!("{:?}", login(body)).contains("mon_login"));
    // Réponse d'un autre compte (tu viens d'en changer) : rien.
    assert_eq!(login(r#"{"sub": "autre", "preferred_username": "son_login"}"#), None);
    // Sans identifiant, impossible de savoir à qui il est : rien non plus.
    assert_eq!(login(r#"{"preferred_username": "mon_login"}"#), None);
    // Champ absent, vide ou nul, ou réponse illisible.
    assert_eq!(login(r#"{"sub": "moi"}"#), None);
    assert_eq!(login(r#"{"sub": "moi", "preferred_username": null}"#), None);
    assert_eq!(login(r#"{"sub": "moi", "preferred_username": "  "}"#), None);
    assert_eq!(login(""), None);
}

#[test]
fn deployment_from_args() {
    let args = vec![
        "-ares-deployment=br".to_string(),
        "-config-endpoint=https://shared.na.a.pvp.net".to_string(),
    ];
    let dep = Deployment::from_launch_args(&args).unwrap();
    assert_eq!(dep.region, "br");
    assert_eq!(dep.shard, "na");
    assert_eq!(Deployment::from_launch_args(&[]), None);
}

#[test]
fn deployment_from_region_maps_shards() {
    assert_eq!(Deployment::from_region("latam").shard, "na");
    assert_eq!(Deployment::from_region("eu").shard, "eu");
}

#[test]
fn env_from_log() {
    let log = "[2026.12.13] LogShooter: CI server version: release-13.11-shipping-8-6022148\n\
               foo https://glz-eu-1.eu.a.pvp.net/session bar\n";
    assert_eq!(
        client_version_from_log(log).as_deref(),
        Some("release-13.11-shipping-8-6022148")
    );
    let dep = Deployment::from_log(log).unwrap();
    assert_eq!((dep.region.as_str(), dep.shard.as_str()), ("eu", "eu"));
}
