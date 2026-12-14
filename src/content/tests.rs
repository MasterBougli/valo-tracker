use super::*;

#[test]
fn tier_names() {
    assert_eq!(tier_name(0), "Non classé");
    assert_eq!(tier_name(3), "Fer 1");
    assert_eq!(tier_name(14), "Or 3");
    assert_eq!(tier_name(21), "Ascendant 1");
    assert_eq!(tier_name(26), "Immortel 3");
    assert_eq!(tier_name(27), "Radiant");
}

#[test]
fn map_name_fallback() {
    let c = Content::default();
    assert_eq!(c.map_name("/Game/Maps/Ascent/Ascent"), "Ascent");
    assert_eq!(c.agent_name("ABC"), "?");
}

#[test]
fn english_names() {
    crate::i18n::set(crate::i18n::Language::English);
    assert_eq!(tier_name(0), "Unranked");
    assert_eq!(tier_name(11), "Silver 3");
    assert_eq!(queue_name("unrated", false), "Unrated");
    crate::i18n::set(crate::i18n::Language::French);
}

#[test]
fn weapons() {
    let c = Content::demo();
    assert_eq!(c.weapon_name("vandal"), "Vandal");
    assert_eq!(c.weapon_category("operator"), Some(WeaponCategory::Sniper));
    assert_eq!(c.weapon_name(crate::advanced::ABILITY), "Capacités");
    assert_eq!(c.weapon_name("inconnue"), "Autre");
    assert_eq!(WeaponCategory::from_api("EEquippableCategory::SMG"), Some(WeaponCategory::Smg));
}

#[test]
fn queue_names() {
    assert_eq!(queue_name("competitive", false), "Compétition");
    assert_eq!(queue_name("swiftplay", false), "Swiftplay");
    assert_eq!(queue_name("competitive", true), "Partie personnalisée");
}
