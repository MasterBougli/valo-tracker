//! Fonctions Windows : instance unique, signal « affiche-toi », processus
//! VALORANT, lancement au démarrage de la session, raccourci clavier, son,
//! chiffrement pour ton compte Windows et copie d'un login.

use anyhow::{Context, Result, bail};
use std::ffi::c_void;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, FILETIME, GetLastError, HANDLE,
    INVALID_HANDLE_VALUE, LocalFree, SYSTEMTIME, WAIT_OBJECT_0,
};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::Security::{
    InitializeSecurityDescriptor, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SetSecurityDescriptorDacl,
};
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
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
            _ => bail!(t!(
                "ce raccourci est déjà pris par une autre application",
                "this shortcut is already taken by another application"
            )),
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

/// Chiffre des données pour ton compte Windows (DPAPI) : elles ne se relisent ni
/// depuis un autre compte, ni sur un autre PC. Un programme lancé dans ta session
/// peut les relire : c'est une protection contre une copie du fichier, pas contre
/// un logiciel malveillant.
pub fn protect(plain: &[u8]) -> Result<Vec<u8>> {
    let input = blob(plain)?;
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY : `input` pointe sur `plain`, vivant pendant l'appel et seulement lu ;
    // les pointeurs facultatifs sont nuls ; `out` est rempli si l'appel réussit.
    let ok = unsafe {
        CryptProtectData(&input, null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error()).context("CryptProtectData");
    }
    Ok(take(out))
}

/// Relit des données chiffrées par [`protect`].
pub fn unprotect(sealed: &[u8]) -> Result<Vec<u8>> {
    let input = blob(sealed)?;
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY : comme dans `protect` ; la description n'est pas demandée (null).
    let ok = unsafe {
        CryptUnprotectData(&input, null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error()).context("CryptUnprotectData");
    }
    Ok(take(out))
}

fn blob(bytes: &[u8]) -> Result<CRYPT_INTEGER_BLOB> {
    Ok(CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(bytes.len())?,
        pbData: bytes.as_ptr().cast_mut(),
    })
}

/// Copie le résultat d'un appel réussi, puis rend sa mémoire à Windows.
fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    if out.pbData.is_null() {
        return Vec::new();
    }
    // SAFETY : après un succès, `pbData` pointe sur `cbData` octets alloués par
    // Windows, à libérer une seule fois avec LocalFree.
    unsafe {
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        bytes
    }
}

/// Copie un login. Windows ne le garde ni dans l'historique du presse-papiers
/// (Win + V), ni dans sa synchronisation avec tes autres appareils.
pub fn copy_private(text: &str) -> Result<()> {
    use arboard::SetExtWindows;
    arboard::Clipboard::new()?.set().exclude_from_monitoring().text(text)?;
    Ok(())
}

/// Processus du jeu lui-même (le lanceur s'appelle VALORANT.exe).
pub const VALORANT_PROCESS: &str = "VALORANT-Win64-Shipping.exe";

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const RUN_VALUE: &str = "ValoTracker";

/// Date et heure locales d'un instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

/// Heure locale (0 à 23) d'un instant en millisecondes depuis 1970, avec le
/// fuseau et l'heure d'été de ce PC à cette date.
pub fn local_hour(unix_millis: u64) -> u32 {
    local_time(unix_millis).map_or(((unix_millis / 3_600_000) % 24) as u32, |t| t.hour)
}

/// Date et heure locales d'un instant en millisecondes depuis 1970, avec le
/// fuseau et l'heure d'été de ce PC à cette date.
pub fn local_time(unix_millis: u64) -> Option<LocalTime> {
    // FILETIME : centaines de nanosecondes depuis 1601.
    let ticks = unix_millis.saturating_mul(10_000) + 116_444_736_000_000_000;
    let ft = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    // SAFETY : structures locales valides pendant les deux appels.
    unsafe {
        let mut utc: SYSTEMTIME = std::mem::zeroed();
        let mut local: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToSystemTime(&ft, &mut utc) == 0
            || SystemTimeToTzSpecificLocalTime(null(), &utc, &mut local) == 0
        {
            return None;
        }
        Some(LocalTime {
            year: u32::from(local.wYear),
            month: u32::from(local.wMonth),
            day: u32::from(local.wDay),
            hour: u32::from(local.wHour),
            minute: u32::from(local.wMinute),
        })
    }
}

/// Windows est-il en français ? (langue principale de l'interface)
pub fn system_is_french() -> bool {
    // LANG_FRENCH = 0x0C, dans les 10 bits bas de l'identifiant de langue.
    // SAFETY : sans paramètre.
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x0c }
}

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
        // SAFETY : lu juste après CreateMutexW.
        let error = unsafe { GetLastError() };
        if handle.is_null() {
            // Accès refusé : ce nom est tenu par une instance lancée en administrateur.
            // Deux instances écriraient les mêmes fichiers chacune de son côté.
            // Autre erreur : impossible de vérifier, on laisse l'application démarrer.
            return (error != ERROR_ACCESS_DENIED).then_some(Self(handle));
        }
        if error == ERROR_ALREADY_EXISTS {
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
    // SAFETY : événement à réinitialisation automatique, nom terminé par un zéro ;
    // structures locales de la bonne taille, vivantes pendant les appels.
    let event = unsafe {
        // Ouvert à tous (liste d'accès absente) : sinon, une instance lancée en
        // administrateur n'entendrait pas un lancement normal. Au pire, un autre
        // programme fait apparaître la fenêtre.
        let mut descriptor: SECURITY_DESCRIPTOR = std::mem::zeroed();
        let descriptor = (&raw mut descriptor).cast();
        InitializeSecurityDescriptor(descriptor, 1);
        SetSecurityDescriptorDacl(descriptor, 1, null(), 0);
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        CreateEventW(&attributes, 0, 0, name.as_ptr())
    };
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

/// Ce qui est enregistré pour lancer automatiquement cet exe.
fn watch_command(exe: &Path) -> String {
    format!("\"{}\" --watch", exe.display())
}

/// Windows ne distingue pas les majuscules dans un chemin.
fn same_command(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Est-ce cet exe qui est lancé automatiquement, et pas une autre version ?
pub fn autostart_is_ours() -> bool {
    match (autostart_command(), std::env::current_exe()) {
        (Some(registered), Ok(exe)) => same_command(&registered, &watch_command(&exe)),
        _ => false,
    }
}

/// Exe déplacé ou nouvelle version : le lancement automatique, s'il est activé, passe
/// à cet exe. Sinon, il rouvrirait l'ancienne version.
pub fn follow_exe() -> Result<()> {
    let exe = std::env::current_exe()?;
    if !is_temporary(&exe, &std::env::temp_dir()) && follow(RUN_KEY, &exe)? && !turned_off(APPROVED_KEY) {
        spawn_watcher()?;
    }
    Ok(())
}

/// Désactivé dans les applications de démarrage de Windows ? Il garde alors la
/// commande, et note un nombre impair ici.
fn turned_off(key: &str) -> bool {
    let key = wide(key);
    let value = wide(RUN_VALUE);
    let mut data = [0u8; 64];
    let mut size = data.len() as u32;
    // SAFETY : noms terminés par un zéro, tampon de `size` octets.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_BINARY,
            null_mut(),
            data.as_mut_ptr() as *mut c_void,
            &mut size,
        )
    };
    status == 0 && size > 0 && data[0] % 2 == 1
}

/// `true` si un autre exe était enregistré, et que celui-ci a pris sa place.
fn follow(key: &str, exe: &Path) -> Result<bool> {
    let command = watch_command(exe);
    let other = read_string(key, RUN_VALUE).is_some_and(|registered| !same_command(&registered, &command));
    if other {
        write_string(key, RUN_VALUE, &command)?;
    }
    Ok(other)
}

/// Ouvert depuis une archive sans l'extraire, l'exe est dans un dossier temporaire :
/// il n'y sera plus au prochain démarrage. Dans le doute, `true`.
fn is_temporary(exe: &Path, temp: &Path) -> bool {
    match (exe.canonicalize(), temp.canonicalize()) {
        (Ok(exe), Ok(temp)) => exe.starts_with(temp),
        _ => true,
    }
}

/// Lance le petit programme de surveillance à chaque ouverture de session
/// (clé « Run » de l'utilisateur, aucun droit administrateur nécessaire).
pub fn set_autostart(enabled: bool) -> Result<()> {
    if enabled {
        write_string(RUN_KEY, RUN_VALUE, &watch_command(&std::env::current_exe()?))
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
        bail!("{}", tf!("registre Windows : erreur {status}", "Windows registry: error {status}"));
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
mod tests;
