//! Fonctions Windows : instance unique, signal « affiche-toi », processus
//! VALORANT, lancement au démarrage de la session, raccourci clavier et son.

use anyhow::{Result, bail};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, GetLastError, HANDLE,
    INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, GetCurrentThreadId, INFINITE, OpenEventW,
    SetEvent, WaitForSingleObject,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MB_ICONASTERISK, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_HOTKEY,
    WM_QUIT, WM_USER,
};

pub const GUI_MUTEX: &str = r"Local\ValoTracker.Gui";
pub const WATCHER_MUTEX: &str = r"Local\ValoTracker.Watcher";
/// Événement « affiche-toi ». Les tests ont le leur, pour ne jamais faire
/// apparaître la fenêtre d'un Valo Tracker lancé à côté.
fn show_event() -> String {
    if cfg!(test) {
        format!(r"Local\ValoTracker.Show.Test.{}", std::process::id())
    } else {
        r"Local\ValoTracker.Show".to_string()
    }
}

/// Raccourci clavier global, actif tant que la valeur est gardée.
///
/// `RegisterHotKey` est l'API standard de Windows (celle de Discord, OBS…) :
/// rien n'est injecté dans le jeu, Windows prévient juste l'app.
pub struct Hotkey {
    thread_id: u32,
}

const HOTKEY_ID: i32 = 1;

impl Hotkey {
    /// `modifiers` : `MOD_ALT` 1, `MOD_CONTROL` 2, `MOD_SHIFT` 4 ; `key` : touche virtuelle.
    pub fn register(modifiers: u32, key: u32, on_press: impl Fn() + Send + 'static) -> Result<Self> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("raccourci".to_string())
            .spawn(move || {
                // SAFETY : MSG est une structure C simple ; les appels portent sur
                // ce thread et ne passent aucune fenêtre (null).
                let mut msg: MSG = unsafe { std::mem::zeroed() };
                unsafe {
                    // Crée la file de messages du thread avant de donner son ID.
                    PeekMessageW(&mut msg, null_mut(), WM_USER, WM_USER, PM_NOREMOVE);
                }
                let ok = unsafe { RegisterHotKey(null_mut(), HOTKEY_ID, modifiers | MOD_NOREPEAT, key) } != 0;
                let thread_id = unsafe { GetCurrentThreadId() };
                let _ = tx.send(ok.then_some(thread_id));
                if !ok {
                    return;
                }
                while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
                    if msg.message == WM_HOTKEY {
                        on_press();
                    }
                }
                unsafe { UnregisterHotKey(null_mut(), HOTKEY_ID) };
            })?;
        match rx.recv() {
            Ok(Some(thread_id)) => Ok(Self { thread_id }),
            _ => bail!("ce raccourci est déjà pris par une autre application"),
        }
    }
}

impl Drop for Hotkey {
    fn drop(&mut self) {
        // SAFETY : le thread a une file de messages ; WM_QUIT termine sa boucle.
        unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
    }
}

/// Le son « information » de Windows (réglable dans les sons de Windows).
pub fn alert_sound() {
    // SAFETY : aucun pointeur, simple demande de son.
    unsafe { MessageBeep(MB_ICONASTERISK) };
}

/// Processus du jeu lui-même (le lanceur s'appelle VALORANT.exe).
pub const VALORANT_PROCESS: &str = "VALORANT-Win64-Shipping.exe";

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "ValoTracker";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Mutex nommé tenu pendant toute la vie du processus.
pub struct NamedMutex(HANDLE);

impl NamedMutex {
    /// `None` si une autre instance tient déjà ce nom.
    pub fn acquire(name: &str) -> Option<Self> {
        let name = wide(name);
        // SAFETY : nom terminé par un zéro, attributs par défaut.
        let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        if handle.is_null() {
            // Impossible de vérifier : on laisse l'application démarrer.
            return Some(Self(handle));
        }
        // SAFETY : lu juste après CreateMutexW.
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            // SAFETY : handle valide, rendu par CreateMutexW.
            unsafe { CloseHandle(handle) };
            return None;
        }
        Some(Self(handle))
    }
}

impl Drop for NamedMutex {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY : handle rendu par CreateMutexW, fermé une seule fois.
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// Crée l'événement « affiche-toi » et appelle `on_show` à chaque signal.
pub fn listen_show_requests(on_show: impl Fn() + Send + 'static) {
    let name = wide(&show_event());
    // SAFETY : événement à réinitialisation automatique, nom terminé par un zéro.
    let event = unsafe { CreateEventW(null(), 0, 0, name.as_ptr()) };
    if event.is_null() {
        return;
    }
    // Un HANDLE n'est pas `Send` ; on le passe au thread sous forme d'entier.
    let event = event as usize;
    std::thread::Builder::new()
        .name("show-requests".to_string())
        .spawn(move || {
            loop {
                // SAFETY : l'événement reste ouvert pendant toute la vie du processus.
                let r = unsafe { WaitForSingleObject(event as HANDLE, INFINITE) };
                if r != WAIT_OBJECT_0 {
                    break;
                }
                on_show();
            }
        })
        .ok();
}

/// Demande à l'instance déjà lancée de s'afficher. `false` s'il n'y en a pas.
pub fn request_show() -> bool {
    let name = wide(&show_event());
    // SAFETY : nom terminé par un zéro ; on ne demande que le droit de signaler.
    let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) };
    if event.is_null() {
        return false;
    }
    // SAFETY : handle valide rendu par OpenEventW.
    unsafe {
        SetEvent(event);
        CloseHandle(event);
    }
    true
}

/// Un processus portant ce nom d'exécutable tourne-t-il ?
pub fn is_process_running(exe_name: &str) -> bool {
    // SAFETY : instantané des processus, parcouru avec une structure de la bonne taille.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut found = false;
        let mut ok = Process32FirstW(snapshot, &mut entry);
        while ok != 0 {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case(exe_name) {
                found = true;
                break;
            }
            ok = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        found
    }
}

/// Commande enregistrée pour le lancement automatique, s'il est activé.
pub fn autostart_command() -> Option<String> {
    read_string(RUN_KEY, RUN_VALUE)
}

pub fn autostart_enabled() -> bool {
    autostart_command().is_some()
}

/// Lance le petit programme de surveillance à chaque ouverture de session
/// (clé « Run » de l'utilisateur, aucun droit administrateur nécessaire).
pub fn set_autostart(enabled: bool) -> Result<()> {
    if enabled {
        let exe = std::env::current_exe()?;
        write_string(RUN_KEY, RUN_VALUE, &format!("\"{}\" --watch", exe.display()))
    } else {
        delete_value(RUN_KEY, RUN_VALUE)
    }
}

/// Lit une chaîne dans `HKEY_CURRENT_USER\{key}`.
fn read_string(key: &str, value: &str) -> Option<String> {
    let key = wide(key);
    let value = wide(value);
    let mut size: u32 = 0;
    // SAFETY : premier appel pour connaître la taille, sans tampon.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            &mut size,
        )
    };
    if status != 0 || size == 0 {
        return None;
    }
    let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
    // SAFETY : tampon de `size` octets.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr() as *mut c_void,
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..len]))
}

fn write_string(key: &str, value: &str, data: &str) -> Result<()> {
    let key = wide(key);
    let value = wide(value);
    let data = wide(data);
    // SAFETY : chaînes terminées par un zéro, taille en octets zéro compris.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            REG_SZ,
            data.as_ptr() as *const c_void,
            (data.len() * 2) as u32,
        )
    };
    check(status)
}

/// Supprime une valeur ; ne rien trouver n'est pas une erreur.
fn delete_value(key: &str, value: &str) -> Result<()> {
    let key = wide(key);
    let value = wide(value);
    // SAFETY : noms terminés par un zéro.
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        other => check(other),
    }
}

fn check(status: u32) -> Result<()> {
    if status != 0 {
        bail!("registre Windows : erreur {status}");
    }
    Ok(())
}

/// Démarre le programme de surveillance tout de suite (sans attendre la prochaine session).
pub fn spawn_watcher() -> Result<()> {
    let exe = std::env::current_exe()?;
    std::process::Command::new(exe).arg("--watch").spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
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
}
