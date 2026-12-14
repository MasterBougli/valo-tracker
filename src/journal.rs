//! Journal d'erreurs local : `%LOCALAPPDATA%\valo-tracker\valo-tracker.log`.
//!
//! Rien n'est envoyé nulle part : le fichier sert à comprendre un problème si
//! tu le signales. Les identifiants (PUUID, ID de partie) et tout ce qui
//! ressemble à un jeton sont masqués avant d'écrire, et aucun pseudo n'y est
//! jamais écrit.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{SystemTime, UNIX_EPOCH};

const FILE_NAME: &str = "valo-tracker.log";
const OLD_NAME: &str = "valo-tracker.old.log";
/// Au-delà, le journal est mis de côté au démarrage (un seul ancien gardé).
const MAX_SIZE: u64 = 512 * 1024;

struct Journal {
    file: Option<File>,
    /// Dernier message écrit : une erreur qui se répète toutes les 5 s n'est notée qu'une fois.
    last: String,
}

static JOURNAL: Mutex<Journal> = Mutex::new(Journal {
    file: None,
    last: String::new(),
});

/// Dossier du journal (celui de la démo en mode démo).
pub fn dir() -> Option<PathBuf> {
    if crate::demo_mode() {
        return Some(std::env::temp_dir().join("valo-tracker-demo"));
    }
    crate::history::cache_dir()
}

/// Ouvre le journal et note aussi les plantages.
pub fn init() {
    let Some(dir) = dir() else { return };
    let _ = fs::create_dir_all(&dir);
    let path = dir.join(FILE_NAME);
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_SIZE) {
        let _ = fs::rename(&path, dir.join(OLD_NAME));
    }
    lock().file = OpenOptions::new().create(true).append(true).open(&path).ok();
    info(&format!("valo-tracker {} démarré", env!("CARGO_PKG_VERSION")));

    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let payload = panic.payload();
        let msg = payload
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let place = panic
            .location()
            .map(|l| format!(" ({}:{})", l.file(), l.line()))
            .unwrap_or_default();
        // Le fil qui plante tient peut-être déjà le verrou : on n'attend pas.
        let journal = match JOURNAL.try_lock() {
            Ok(j) => Some(j),
            Err(TryLockError::Poisoned(p)) => Some(p.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        };
        if let Some(mut j) = journal {
            j.append("PLANTAGE", &format!("{msg}{place}"));
        }
        default(panic);
    }));
}

pub fn info(msg: &str) {
    lock().append("INFO", msg);
}

pub fn error(msg: &str) {
    lock().append("ERREUR", msg);
}

fn lock() -> MutexGuard<'static, Journal> {
    JOURNAL.lock().unwrap_or_else(|p| p.into_inner())
}

impl Journal {
    fn append(&mut self, level: &str, msg: &str) {
        let msg = scrub(msg);
        if msg == self.last {
            return;
        }
        if let Some(f) = &mut self.file {
            let _ = writeln!(f, "{} {level:<8} {msg}", timestamp());
        }
        self.last = msg;
    }
}

/// Masque les identifiants (`xxxxxxxx-xxxx-…`) et les longues suites qui
/// ressemblent à un jeton.
pub fn scrub(msg: &str) -> String {
    let is_word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+' | '=');
    let mut out = String::with_capacity(msg.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if is_uuid(word) {
            out.push_str("<id>");
        } else if looks_like_token(word) {
            out.push_str("<masqué>");
        } else {
            out.push_str(word);
        }
        word.clear();
    };
    for c in msg.chars() {
        if is_word(c) {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out.replace(['\r', '\n'], " ")
}

fn is_uuid(w: &str) -> bool {
    w.len() == 36
        && w.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

fn looks_like_token(w: &str) -> bool {
    w.len() >= 32 && w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(|c| c.is_ascii_alphabetic())
}

/// « 2026-12-14 04:38:12 UTC »
fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (y, m, d) = civil_date(secs / 86_400);
    let s = secs % 86_400;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC", s / 3600, s % 3600 / 60, s % 60)
}

/// Jours depuis 1970 → (année, mois, jour), calendrier grégorien.
fn civil_date(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + u64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests;
