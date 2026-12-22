use super::*;

#[test]
fn mutex_is_exclusive() {
    let name = format!(r"Local\ValoTracker.Test.{}", std::process::id());
    let first = NamedMutex::acquire(&name);
    assert!(first.is_some());
    assert!(NamedMutex::acquire(&name).is_none(), "déjà tenu");
    drop(first);
    assert!(NamedMutex::acquire(&name).is_some(), "libéré");
}

/// Une instance lancée en administrateur : son mutex existe, mais on n'y a pas accès.
#[test]
fn a_mutex_we_cannot_open_is_taken() {
    use windows_sys::Win32::Security::{ACL, ACL_REVISION, InitializeAcl};
    let name = format!(r"Local\ValoTracker.Test.Refus.{}", std::process::id());
    let wide_name = wide(&name);
    // SAFETY : structures locales de la bonne taille, vivantes pendant les appels.
    let handle = unsafe {
        // Une liste d'accès vide : personne ne peut l'ouvrir.
        let mut acl: ACL = std::mem::zeroed();
        let mut descriptor: SECURITY_DESCRIPTOR = std::mem::zeroed();
        let descriptor = (&raw mut descriptor).cast();
        assert_ne!(InitializeAcl(&mut acl, size_of::<ACL>() as u32, ACL_REVISION), 0);
        assert_ne!(InitializeSecurityDescriptor(descriptor, 1), 0);
        assert_ne!(SetSecurityDescriptorDacl(descriptor, 1, &acl, 0), 0);
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        CreateMutexW(&attributes, 0, wide_name.as_ptr())
    };
    assert!(!handle.is_null());
    assert!(NamedMutex::acquire(&name).is_none());
    // SAFETY : handle valide, fermé une seule fois.
    unsafe { CloseHandle(handle) };
    assert!(NamedMutex::acquire(&name).is_some(), "libéré");
}

/// Une clé de registre par test (jamais la clé « Run »), effacée à la fin même s'il échoue.
struct TestKey(String);

impl TestKey {
    fn new(name: &str) -> Self {
        let key = Self(format!(r"Software\ValoTracker.Test.{name}.{}", std::process::id()));
        key.delete(); // laissée par un test interrompu
        key
    }

    fn delete(&self) {
        use windows_sys::Win32::System::Registry::RegDeleteKeyW;
        let key = wide(&self.0);
        // SAFETY : nom terminé par un zéro.
        unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, key.as_ptr()) };
    }
}

impl Drop for TestKey {
    fn drop(&mut self) {
        self.delete();
    }
}

#[test]
fn registry_round_trip() {
    let key = TestKey::new("Lecture");
    let command = r#""C:\Program Files\Valo Tracker\valo-tracker.exe" --watch"#;
    assert_eq!(read_string(&key.0, RUN_VALUE), None);
    write_string(&key.0, RUN_VALUE, command).unwrap();
    assert_eq!(read_string(&key.0, RUN_VALUE).as_deref(), Some(command));
    delete_value(&key.0, RUN_VALUE).unwrap();
    assert_eq!(read_string(&key.0, RUN_VALUE), None);
    delete_value(&key.0, RUN_VALUE).unwrap(); // déjà supprimée : pas d'erreur
}

#[test]
fn autostart_follows_the_exe_you_open() {
    let key = TestKey::new("Suivi");
    let registered = || read_string(&key.0, RUN_VALUE);
    let old = r#""C:\ancien dossier\valo-tracker.exe" --watch"#;
    let exe = Path::new(r"D:\Téléchargements\valo-tracker.exe");
    // Option pas cochée : elle ne se coche pas toute seule.
    assert!(!follow(&key.0, exe).unwrap());
    assert_eq!(registered(), None);
    // L'ancienne version laisse sa place, une seule fois.
    write_string(&key.0, RUN_VALUE, old).unwrap();
    assert!(follow(&key.0, exe).unwrap());
    assert_eq!(registered().as_deref(), Some(r#""D:\Téléchargements\valo-tracker.exe" --watch"#));
    assert!(!follow(&key.0, exe).unwrap());
    // Le même chemin, écrit autrement.
    assert!(!follow(&key.0, Path::new(r"d:\TÉLÉCHARGEMENTS\Valo-Tracker.EXE")).unwrap());
}

#[test]
fn turned_off_in_windows_is_respected() {
    use windows_sys::Win32::System::Registry::REG_BINARY;
    let key = TestKey::new("Desactive");
    assert!(!turned_off(&key.0), "jamais touché");
    // Ce qu'écrit Windows : 2 activé, 3 désactivé, puis la date.
    for (first, off) in [(3u8, true), (2, false)] {
        let data = [first, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        let (path, value) = (wide(&key.0), wide(RUN_VALUE));
        // SAFETY : noms terminés par un zéro, taille exacte des données.
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                value.as_ptr(),
                REG_BINARY,
                data.as_ptr().cast(),
                data.len() as u32,
            )
        };
        assert_eq!((status, turned_off(&key.0)), (0, off));
    }
}

#[test]
fn an_exe_opened_from_an_archive_is_temporary() {
    let folder = std::env::temp_dir().join(format!("valo-tracker-test-archive-{}", std::process::id()));
    let (temp, downloads) = (folder.join("Temp"), folder.join("Downloads"));
    for dir in [&temp, &downloads] {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("valo-tracker.exe"), b"").unwrap();
    }
    assert!(is_temporary(&temp.join("valo-tracker.exe"), &temp));
    assert!(!is_temporary(&downloads.join("valo-tracker.exe"), &temp));
    assert!(is_temporary(&downloads.join("absent.exe"), &temp), "dans le doute");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn hotkey_registers_and_releases() {
    // Ctrl + Alt + Maj + F24 : une combinaison que personne n'utilise.
    let (mods, key) = (1 | 2 | 4, 0x87);
    let first = Hotkey::register(mods, key, || {}).unwrap();
    assert!(Hotkey::register(mods, key, || {}).is_err(), "déjà pris");
    drop(first);
    // Le thread libère le raccourci en quittant sa boucle.
    let again = (0..50).find_map(|_| {
        std::thread::sleep(std::time::Duration::from_millis(20));
        Hotkey::register(mods, key, || {}).ok()
    });
    assert!(again.is_some());
}

#[test]
fn finds_running_process() {
    let me = std::env::current_exe().unwrap();
    let name = me.file_name().unwrap().to_string_lossy().to_string();
    assert!(is_process_running(&name));
    assert!(!is_process_running("processus-qui-n-existe-pas.exe"));
}

#[test]
fn show_request_reaches_listener() {
    use std::sync::mpsc;
    // Nom propre au test : l'app lancée à côté ne reçoit rien.
    let (tx, rx) = mpsc::channel();
    listen_show_requests(move || {
        let _ = tx.send(());
    });
    assert!(request_show());
    assert!(rx.recv_timeout(std::time::Duration::from_secs(2)).is_ok());
}

#[test]
fn local_hour_follows_the_clock() {
    // 15 janvier 2024, 12 h puis 13 h UTC : une heure d'écart, quel que soit le fuseau.
    let noon = 1_705_320_000_000;
    let (a, b) = (local_hour(noon), local_hour(noon + 3_600_000));
    assert!(a < 24 && b < 24);
    assert_eq!((a + 1) % 24, b);
}
