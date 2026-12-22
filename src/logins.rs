//! Le login et la note de chacun de tes comptes, pour savoir lequel utiliser.
//!
//! - Le **login** vient du Riot Client : seulement celui du compte connecté, et
//!   seulement si tu as coché « Retenir mes logins ». Jamais un mot de passe.
//! - La **note**, c'est toi qui l'écris.
//! - Le fichier est à part : une version du tracker qui ne connaît pas les notes
//!   les effacerait en réécrivant `comptes.json`.
//! - Les deux options (« Retenir », « Masquer ») y sont aussi, pas dans les
//!   réglages : décocher et effacer les logins ne font qu'une seule écriture, qu'un
//!   arrêt de Windows ou une ancienne version ne peut pas défaire à moitié.
//! - Il est chiffré par Windows pour ton compte Windows. Joint par erreur à un
//!   rapport de bug, ou copié sur un autre PC, il est illisible.
//! - C'est la fenêtre qui l'écrit, tout de suite. Le fil de fond peut être occupé
//!   par une partie, et une demande en attente est perdue si l'app se ferme : une
//!   note que tu as tapée ne peut pas dépendre de lui.

use crate::{history, platform};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const FILE_VERSION: u32 = 1;
const FILE_NAME: &str = "logins.dat";

/// Une note tient sur une ligne du tableau.
pub const NOTE_MAX: usize = 100;

/// Un login lu dans le Riot Client. `{:?}` ne le montre pas : il ne doit jamais
/// finir dans un message d'erreur ou un journal.
#[derive(Clone, PartialEq)]
pub struct Login(String);

impl Login {
    /// `None` s'il est vide.
    pub fn new(text: &str) -> Option<Self> {
        clean(text).map(Self)
    }
}

impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Login(masqué)")
    }
}

/// Ce qui est retenu pour un compte. Pas de `Debug`, pour la même raison.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct LoginsFile {
    version: u32,
    /// « Retenir mes logins ». Décochée, aucun login n'est dans le fichier.
    #[serde(default)]
    remember: bool,
    /// « Masquer » : des points à la place des logins et des notes.
    #[serde(default)]
    hidden: bool,
    /// Par PUUID.
    accounts: BTreeMap<String, Entry>,
}

impl Default for LoginsFile {
    fn default() -> Self {
        Self {
            version: FILE_VERSION,
            // Un login est à moitié un identifiant de connexion : rien n'est lu
            // tant que tu ne l'as pas demandé.
            remember: false,
            hidden: false,
            accounts: BTreeMap::new(),
        }
    }
}

/// Pourquoi le fichier existant ne peut pas être utilisé. Tant que c'est le cas,
/// rien n'est modifiable : la prochaine note effacerait toutes les autres.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    /// Abîmé, ou chiffré par un autre compte Windows ou un autre PC.
    Unreadable,
    /// Écrit par une version plus récente du tracker.
    Newer,
}

#[derive(Default)]
pub struct Logins {
    /// `None` : rien n'est écrit (démo).
    path: Option<PathBuf>,
    file: LoginsFile,
    blocked: Option<Blocked>,
    /// La dernière écriture a échoué : une phrase à afficher.
    error: Option<String>,
}

impl Logins {
    pub fn load() -> Self {
        match history::cache_dir() {
            Some(dir) => Self::load_from(&dir.join(FILE_NAME)),
            None => Self {
                error: Some(not_saved(t!("dossier LOCALAPPDATA introuvable", "LOCALAPPDATA folder not found"))),
                ..Self::default()
            },
        }
    }

    pub fn load_from(path: &Path) -> Self {
        let read = match std::fs::read(path) {
            Ok(bytes) => decode(&bytes),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(LoginsFile::default()),
            Err(e) => {
                crate::journal::error(&format!("Logins : {e}"));
                Err(Blocked::Unreadable)
            }
        };
        let path = Some(path.to_path_buf());
        match read {
            Ok(file) => Self { path, file, ..Self::default() },
            Err(blocked) => Self { path, blocked: Some(blocked), ..Self::default() },
        }
    }

    pub fn blocked(&self) -> Option<Blocked> {
        self.blocked
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// À ta demande, quand le fichier est illisible : le relit et, s'il l'est
    /// toujours, le met de côté (il n'est jamais effacé) pour repartir de zéro.
    pub fn start_over(&mut self) {
        let Some(path) = self.path.clone().filter(|_| self.blocked.is_some()) else {
            return;
        };
        *self = Self::load_from(&path);
        if self.blocked != Some(Blocked::Unreadable) {
            return;
        }
        let aside = path.with_extension(format!("illisible-{}.dat", history::now_millis()));
        match std::fs::rename(&path, aside) {
            Ok(()) => *self = Self::load_from(&path),
            Err(e) => self.error = Some(tf!("Fichier pas mis de côté : {e}", "File not set aside: {e}")),
        }
    }

    /// Faut-il lire et retenir les logins ? Jamais tant que le fichier est inutilisable.
    pub fn remember(&self) -> bool {
        self.file.remember
    }

    /// Décocher efface les logins retenus. Les notes restent : c'est toi qui les as écrites.
    pub fn set_remember(&mut self, remember: bool) {
        if self.blocked.is_some() || remember == self.file.remember {
            return;
        }
        self.file.remember = remember;
        if !remember {
            self.file.accounts.retain(|_, entry| {
                entry.login = None;
                entry.note.is_some()
            });
        }
        self.save();
    }

    pub fn hidden(&self) -> bool {
        self.file.hidden
    }

    pub fn set_hidden(&mut self, hidden: bool) {
        if self.blocked.is_some() || hidden == self.file.hidden {
            return;
        }
        self.file.hidden = hidden;
        self.save();
    }

    pub fn get(&self, puuid: &str) -> Entry {
        self.file.accounts.get(puuid).cloned().unwrap_or_default()
    }

    /// Rien n'est retenu ni noté.
    pub fn is_empty(&self) -> bool {
        self.file.accounts.is_empty()
    }

    /// Nombre de comptes dont le login est retenu.
    pub fn count(&self) -> usize {
        self.file.accounts.values().filter(|e| e.login.is_some()).count()
    }

    /// Sans effet si tu n'as pas demandé de retenir les logins.
    pub fn set_login(&mut self, puuid: &str, login: &Login) {
        if self.file.remember {
            self.change(puuid, |e| e.login = Some(login.0.clone()));
        }
    }

    /// Une note vide efface la note.
    pub fn set_note(&mut self, puuid: &str, note: &str) {
        self.change(puuid, |e| e.note = clean(note));
    }

    /// Compte retiré de la liste.
    pub fn forget(&mut self, puuid: &str) {
        self.change(puuid, |e| *e = Entry::default());
    }

    /// Modifie un compte, et écrit le fichier si quelque chose a changé.
    fn change(&mut self, puuid: &str, f: impl FnOnce(&mut Entry)) {
        if self.blocked.is_some() {
            return;
        }
        let before = self.get(puuid);
        let mut after = before.clone();
        f(&mut after);
        if after == before {
            return;
        }
        if after == Entry::default() {
            self.file.accounts.remove(puuid);
        } else {
            self.file.accounts.insert(puuid.to_string(), after);
        }
        self.save();
    }

    /// Écrit tout. Fait à chaque changement ; à rappeler si l'écriture a échoué.
    pub fn save(&mut self) {
        // Un fichier inutilisable n'est jamais remplacé, même pour un nouvel essai :
        // il est peut-être seulement tenu un moment par un antivirus.
        let Some(path) = self.path.as_ref().filter(|_| self.blocked.is_none()) else {
            return;
        };
        let result = encode(&self.file).and_then(|bytes| history::write_file(path, &bytes));
        self.error = result.err().map(|e| {
            let message = format!("{e:#}");
            crate::journal::error(&format!("Logins : {message}"));
            not_saved(&message)
        });
    }
}

fn not_saved(why: &str) -> String {
    tf!("Logins et notes pas enregistrés : {why}", "Logins and notes not saved: {why}")
}

/// Une seule ligne, sans espaces autour. `None` s'il ne reste rien.
fn clean(text: &str) -> Option<String> {
    let line: String = text
        .trim()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(NOTE_MAX)
        .collect();
    let line = line.trim_end();
    (!line.is_empty()).then(|| line.to_string())
}

fn encode(file: &LoginsFile) -> Result<Vec<u8>> {
    platform::protect(&serde_json::to_vec(file)?)
}

fn decode(bytes: &[u8]) -> Result<LoginsFile, Blocked> {
    #[derive(Deserialize)]
    struct Version {
        version: u32,
    }
    let read = || -> Result<(u32, Option<LoginsFile>)> {
        let json = platform::unprotect(bytes)?;
        // Le message de serde pourrait citer une valeur du fichier : il n'est pas repris.
        let Version { version } = serde_json::from_slice(&json).ok().context("JSON")?;
        Ok((version, serde_json::from_slice(&json).ok()))
    };
    match read() {
        Ok((version, _)) if version > FILE_VERSION => Err(Blocked::Newer),
        Ok((_, Some(file))) => Ok(file),
        Ok((_, None)) => {
            crate::journal::error("Logins : contenu inattendu");
            Err(Blocked::Unreadable)
        }
        Err(e) => {
            crate::journal::error(&format!("Logins : {e:#}"));
            Err(Blocked::Unreadable)
        }
    }
}

#[cfg(test)]
mod tests;
