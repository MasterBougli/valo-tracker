use super::*;

#[test]
fn file_names() {
    assert_eq!(file_name(Kind::Agent, "KAY/O"), "agent-kay-o.png");
    assert_eq!(file_name(Kind::Agent, "Jett"), "agent-jett.png");
    assert_eq!(file_name(Kind::Tier, "12"), "tier-12.png");
    assert_eq!(file_name(Kind::Map, "Le Stand"), "map-le-stand.png");
    assert_eq!(file_name(Kind::Role, "Contrôleur"), "role-contr-leur.png");
    // Jamais de chemin : pas de `..`, pas de séparateur.
    assert_eq!(file_name(Kind::Weapon, "../..\\x"), "weapon-x.png");
    assert_eq!(file_name(Kind::Weapon, ""), "weapon-x.png");
}

/// Une adresse hors de l'hôte attendu n'est jamais demandée.
#[test]
fn other_hosts_are_skipped() {
    let dir = std::env::temp_dir().join(format!("valo-tracker-test-images-{}", std::process::id()));
    let list = vec![("agent-x.png".to_string(), "https://example.com/x.png".to_string())];
    let http = reqwest::Client::new();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let result = runtime.block_on(download_missing(&http, &dir, &list));
    assert_eq!(result, (0, 0));
    assert!(!dir.join("agent-x.png").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
