use super::*;

/// Un dossier par test, effacé à la fin.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("valo-tracker-test-logins-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn file(&self) -> PathBuf {
        self.0.join(FILE_NAME)
    }

    fn load(&self) -> Logins {
        Logins::load_from(&self.file())
    }

    /// Avec « Retenir mes logins » cochée.
    fn load_asked(&self) -> Logins {
        let mut logins = self.load();
        logins.set_remember(true);
        logins
    }

    fn bytes(&self) -> Vec<u8> {
        std::fs::read(self.file()).unwrap()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Un login comme le Riot Client le donne.
fn read(text: &str) -> Login {
    Login::new(text).unwrap()
}

fn login(logins: &Logins, puuid: &str) -> Option<String> {
    logins.get(puuid).login
}

fn note(logins: &Logins, puuid: &str) -> Option<String> {
    logins.get(puuid).note
}

/// Un fichier chiffré dont la clé n'existe pas ici : ce que donne un fichier venu
/// d'un autre PC (l'identifiant de la clé occupe les octets 24 à 39).
fn from_another_pc() -> Vec<u8> {
    let mut bytes = platform::protect(br#"{"version": 1, "accounts": {}}"#).unwrap();
    bytes[24] ^= 1;
    bytes
}

#[test]
fn saved_at_once_and_read_back() {
    let dir = TempDir::new("relu");
    let mut logins = dir.load();
    assert!(logins.is_empty() && logins.blocked().is_none(), "aucun fichier : liste vide, pas d'erreur");
    assert!(!logins.remember() && !logins.hidden(), "rien n'est coché d'avance");
    logins.set_remember(true);
    logins.set_hidden(true);
    assert!(dir.load().remember() && dir.load().hidden());
    logins.set_login("a", &read("mon_login"));
    logins.set_note("a", "compte principal, été");
    logins.set_note("b", "avec les potes");
    assert_eq!(logins.error(), None);

    // Relu depuis le disque, comme au prochain lancement.
    let again = dir.load();
    assert!(again.remember() && again.hidden());
    assert_eq!(login(&again, "a").as_deref(), Some("mon_login"));
    assert_eq!(note(&again, "a").as_deref(), Some("compte principal, été"));
    assert_eq!((login(&again, "b"), note(&again, "b").as_deref()), (None, Some("avec les potes")));
    assert_eq!(again.count(), 1);
}

#[test]
fn nothing_readable_in_the_file() {
    let dir = TempDir::new("chiffre");
    let mut logins = dir.load_asked();
    logins.set_login("0a1b2c3d-identifiant", &read("login_tres_secret"));
    logins.set_note("0a1b2c3d-identifiant", "note tres secrete");
    let bytes = dir.bytes();
    let contains = |text: &str| {
        let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        [text.as_bytes(), &utf16].iter().any(|t| bytes.windows(t.len()).any(|w| w == *t))
    };
    for text in ["login_tres_secret", "note tres secrete", "0a1b2c3d-identifiant", "accounts"] {
        assert!(!contains(text), "« {text} » est lisible dans le fichier");
    }
    // Pas de copie en clair laissée à côté.
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
}

#[test]
fn an_unreadable_file_is_never_replaced() {
    for (name, bytes) in [
        ("abime", b"pas un fichier chiffre".to_vec()),
        ("vide", Vec::new()),
        ("autre-pc", from_another_pc()),
        // Chiffré ici, mais d'une autre forme.
        ("forme", platform::protect(br#"{"version": 1, "accounts": "x"}"#).unwrap()),
        ("texte", platform::protect(b"bonjour").unwrap()),
    ] {
        let dir = TempDir::new(name);
        std::fs::write(dir.file(), &bytes).unwrap();
        let mut logins = dir.load();
        assert_eq!(logins.blocked(), Some(Blocked::Unreadable), "{name}");
        logins.set_remember(true);
        logins.set_hidden(true);
        logins.set_note("a", "nouvelle note");
        logins.set_login("a", &read("login"));
        assert!(logins.is_empty(), "{name} : rien ne fait croire que la note est gardée");
        logins.forget("a");
        logins.save();
        assert!(!logins.remember(), "{name} : aucun login n'est demandé au Riot Client");
        assert!(dir.bytes() == bytes, "{name} : le fichier a été modifié");
    }
}

#[test]
fn a_newer_file_is_never_replaced_nor_set_aside() {
    let dir = TempDir::new("futur");
    // Une version future peut avoir changé la forme des comptes.
    let bytes = platform::protect(br#"{"version": 99, "accounts": []}"#).unwrap();
    std::fs::write(dir.file(), &bytes).unwrap();
    let mut logins = dir.load();
    assert_eq!(logins.blocked(), Some(Blocked::Newer));
    logins.set_note("a", "note");
    logins.start_over();
    assert_eq!(logins.blocked(), Some(Blocked::Newer));
    assert!(dir.bytes() == bytes);
}

#[test]
fn starting_over_keeps_the_unreadable_file() {
    let dir = TempDir::new("zero");
    let foreign = from_another_pc();
    std::fs::write(dir.file(), &foreign).unwrap();
    let mut logins = dir.load();
    logins.start_over();
    assert_eq!((logins.blocked(), logins.error()), (None, None));
    logins.set_note("a", "note");
    assert_eq!(note(&dir.load(), "a").as_deref(), Some("note"));
    let kept = std::fs::read_dir(&dir.0)
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().contains("illisible"))
        .expect("l'ancien fichier est gardé");
    assert!(std::fs::read(kept.path()).unwrap() == foreign);
}

#[test]
fn starting_over_first_reads_again() {
    // Fichier bloqué un instant (antivirus, sauvegarde) : rien n'est mis de côté.
    let dir = TempDir::new("retour");
    dir.load().set_note("a", "note");
    let good = dir.bytes();
    std::fs::write(dir.file(), b"abime").unwrap();
    let mut logins = dir.load();
    std::fs::write(dir.file(), good).unwrap();
    logins.start_over();
    assert_eq!(note(&logins, "a").as_deref(), Some("note"));
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
    // Rien à réparer : ne fait rien.
    logins.start_over();
    assert_eq!(note(&logins, "a").as_deref(), Some("note"));
}

/// Un fichier sain, mais tenu par un autre programme (antivirus, sauvegarde) au
/// démarrage et encore quand tu cliques sur « Repartir de zéro ».
#[test]
fn a_file_held_by_another_program_survives() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = TempDir::new("tenu");
    dir.load().set_note("a", "note");
    let good = dir.bytes();
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(dir.file()).unwrap();
    let mut logins = dir.load();
    assert_eq!(logins.blocked(), Some(Blocked::Unreadable));
    logins.start_over();
    assert_eq!(logins.blocked(), Some(Blocked::Unreadable));
    assert!(logins.error().is_some(), "le fichier n'a pas pu être mis de côté");

    // Lâché : un nouvel essai d'écriture ne doit pas le remplacer par une liste vide.
    drop(held);
    logins.save();
    assert!(dir.bytes() == good);
    logins.start_over();
    assert_eq!((logins.blocked(), logins.error()), (None, None));
    assert_eq!(note(&logins, "a").as_deref(), Some("note"));
}

#[test]
fn a_failed_save_is_reported() {
    let dir = TempDir::new("echec");
    let mut logins = dir.load();
    // Un dossier à la place du fichier : l'écriture ne peut pas aboutir.
    std::fs::create_dir_all(dir.file()).unwrap();
    logins.set_note("a", "note");
    assert!(logins.error().is_some());
    assert_eq!(note(&logins, "a").as_deref(), Some("note"), "le texte tapé n'est pas perdu");
    std::fs::remove_dir(dir.file()).unwrap();
    logins.set_note("b", "autre");
    assert_eq!(logins.error(), None);
    assert_eq!(note(&dir.load(), "a").as_deref(), Some("note"), "la note suivante enregistre tout");
}

#[test]
fn notes_are_cleaned() {
    let mut logins = Logins::default();
    logins.set_note("a", "  deux\nlignes\tcollées  ");
    assert_eq!(note(&logins, "a").as_deref(), Some("deux lignes collées"));
    logins.set_note("a", &format!("   {}", "é".repeat(NOTE_MAX + 50)));
    assert_eq!(note(&logins, "a").unwrap().chars().count(), NOTE_MAX);
    assert!(Login::new(" \n ").is_none());
    // Vide : la note est effacée, et l'entrée avec elle.
    logins.set_note("a", "   ");
    assert!(logins.is_empty());
}

#[test]
fn no_login_is_kept_unless_you_ask() {
    let dir = TempDir::new("demande");
    let mut logins = dir.load();
    logins.set_login("a", &read("login_a"));
    assert!(logins.is_empty() && !dir.file().exists());
}

#[test]
fn unticking_erases_the_logins_and_keeps_the_notes() {
    let dir = TempDir::new("oubli");
    let mut logins = dir.load_asked();
    logins.set_login("a", &read("login_a"));
    logins.set_note("a", "note a");
    logins.set_login("b", &read("login_b"));
    logins.set_remember(false);
    let mut again = dir.load();
    assert!(!again.remember());
    assert_eq!((again.count(), note(&again, "a").as_deref()), (0, Some("note a")));
    assert!(again.get("b") == Entry::default());
    // Recocher ne fait rien revenir.
    again.set_remember(true);
    assert_eq!(again.count(), 0);
}

#[test]
fn removing_an_account_erases_both() {
    let dir = TempDir::new("retire");
    let mut logins = dir.load_asked();
    logins.set_login("a", &read("login_a"));
    logins.set_note("a", "note a");
    logins.set_note("b", "note b");
    logins.forget("a");
    let again = dir.load();
    assert!(again.get("a") == Entry::default());
    assert_eq!(note(&again, "b").as_deref(), Some("note b"));
}

#[test]
fn the_file_is_written_only_when_something_changes() {
    let dir = TempDir::new("inchange");
    let mut logins = dir.load_asked();
    logins.set_login("a", &read("login_a"));
    std::fs::remove_file(dir.file()).unwrap();
    // Le même login est relu à chaque connexion : pas de nouvelle écriture.
    logins.set_login("a", &read("login_a"));
    logins.set_note("a", "");
    logins.forget("inconnu");
    logins.set_remember(true);
    logins.set_hidden(false);
    assert!(!dir.file().exists());
    logins.set_login("a", &read("login_change"));
    assert!(dir.file().exists());
}

#[test]
fn the_demo_writes_nothing() {
    let mut logins = Logins::default();
    logins.set_remember(true);
    logins.set_login("a", &read("login_a"));
    assert_eq!((logins.count(), logins.error()), (1, None));
}
