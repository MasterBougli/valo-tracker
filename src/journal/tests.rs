use super::*;

#[test]
fn hides_ids_and_tokens() {
    let msg = "GET https://pd.eu.a.pvp.net/mmr/v1/players/0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0 : HTTP 404\n\
               jeton eyJhbGciOiJSUzI1NiIsImtpZCI6InMxIn0abcdef123456";
    let clean = scrub(msg);
    assert!(!clean.contains("0f1e2d3c"), "{clean}");
    assert!(!clean.contains("eyJhbGci"), "{clean}");
    assert!(clean.contains("pd.eu.a.pvp.net/mmr/v1/players/<id> : HTTP 404"), "{clean}");
    assert!(clean.contains("jeton <masqué>"), "{clean}");
    assert!(!clean.contains('\n'));
    // Les messages ordinaires restent lisibles.
    assert_eq!(scrub("Riot Client introuvable (lockfile)"), "Riot Client introuvable (lockfile)");
}

#[test]
fn dates() {
    assert_eq!(civil_date(0), (1970, 1, 1));
    assert_eq!(civil_date(11_017), (2000, 3, 1));
    assert_eq!(civil_date(19_723), (2024, 1, 1));
    assert_eq!(civil_date(19_782), (2024, 2, 29));
}
