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

/// Lecture / écriture / suppression sur une clé de test (jamais la clé « Run »).
#[test]
fn registry_round_trip() {
    use windows_sys::Win32::System::Registry::RegDeleteKeyW;
    let key = format!(r"Software\ValoTracker.Test.{}", std::process::id());
    let command = r#""C:\Program Files\Valo Tracker\valo-tracker.exe" --watch"#;
    assert_eq!(read_string(&key, "ValoTracker"), None);
    write_string(&key, "ValoTracker", command).unwrap();
    assert_eq!(read_string(&key, "ValoTracker").as_deref(), Some(command));
    delete_value(&key, "ValoTracker").unwrap();
    assert_eq!(read_string(&key, "ValoTracker"), None);
    delete_value(&key, "ValoTracker").unwrap(); // déjà supprimée : pas d'erreur
    let wide_key = wide(&key);
    // SAFETY : nom terminé par un zéro ; la clé de test est vide.
    assert_eq!(unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide_key.as_ptr()) }, 0);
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
