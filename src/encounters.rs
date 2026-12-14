//! Joueurs déjà croisés dans tes parties précédentes.
//!
//! Pour chaque partie suivie en direct, on garde l'identifiant interne (PUUID)
//! des joueurs qui ne masquaient pas leur nom, et s'ils étaient avec toi ou
//! contre toi. Rien d'autre : ni pseudo, ni stats.
//!
//! - Un joueur masqué n'est jamais enregistré, et un joueur masqué dans la
//!   partie actuelle n'est jamais comparé : impossible de s'en servir pour
//!   reconnaître quelqu'un qui cache son nom.
//! - L'historique du serveur n'est pas utilisé : on ne saurait pas qui y
//!   masquait son nom. Seules comptent les parties vues pendant que l'app tourne.
//! - Toi et les membres de ton groupe êtes ignorés.
//!
//! Fichier : `%LOCALAPPDATA%\valo-tracker\croises-{ton PUUID}.json`.

use crate::history;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const FILE_VERSION: u32 = 1;
/// Parties gardées, au plus.
pub const MAX_SEEN: usize = 300;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeenMatch {
    pub match_id: String,
    /// Moment où la partie a été vue en direct (ms depuis 1970).
    pub seen_millis: u64,
    pub map_id: String,
    /// Joueurs visibles de ton équipe (hors toi et ton groupe).
    pub allies: Vec<String>,
    /// Joueurs visibles de l'équipe adverse.
    pub opponents: Vec<String>,
}

/// Un joueur déjà croisé.
#[derive(Debug, Clone, PartialEq)]
pub struct Met {
    /// Parties où il était dans ton équipe.
    pub with: u32,
    /// Parties où il était contre toi.
    pub against: u32,
    /// La dernière fois, il était dans ton équipe.
    pub last_ally: bool,
    pub last_millis: u64,
    pub last_match_id: String,
    pub last_map_id: String,
    /// La dernière fois, c'était ta partie précédente.
    pub previous_game: bool,
}

/// Un joueur de la partie, tel que vu en direct.
pub struct Seat<'a> {
    pub puuid: &'a str,
    pub team: &'a str,
    pub hidden: bool,
}

/// Ce qu'on garde d'une partie : les joueurs visibles, hors toi et ton groupe.
pub fn seen_match<'a>(
    match_id: &str,
    map_id: &str,
    now_millis: u64,
    me: &str,
    my_team: &str,
    seats: impl IntoIterator<Item = Seat<'a>>,
    party: &HashSet<String>,
) -> SeenMatch {
    let mut seen = SeenMatch {
        match_id: match_id.to_string(),
        seen_millis: now_millis,
        map_id: map_id.to_string(),
        allies: Vec::new(),
        opponents: Vec::new(),
    };
    for s in seats {
        if s.hidden || s.puuid == me || party.contains(s.puuid) {
            continue;
        }
        let list = if s.team == my_team {
            &mut seen.allies
        } else {
            &mut seen.opponents
        };
        list.push(s.puuid.to_string());
    }
    seen
}

#[derive(Debug, Default)]
pub struct SeenLog {
    /// Les plus récentes d'abord.
    matches: Vec<SeenMatch>,
}

#[derive(Deserialize)]
struct SeenFile {
    version: u32,
    matches: Vec<SeenMatch>,
}

#[derive(Serialize)]
struct SeenFileRef<'a> {
    version: u32,
    matches: &'a [SeenMatch],
}

impl SeenLog {
    pub fn load(me: &str) -> Self {
        path(me).map(|p| Self::load_from(&p)).unwrap_or_default()
    }

    fn load_from(path: &Path) -> Self {
        let matches = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<SeenFile>(&bytes).ok())
            .filter(|f| f.version == FILE_VERSION)
            .map(|f| f.matches)
            .unwrap_or_default();
        let mut log = Self { matches };
        log.normalize();
        log
    }

    pub fn save(&self, me: &str) -> Result<()> {
        let path = path(me).context("dossier LOCALAPPDATA introuvable")?;
        self.save_to(&path)
    }

    fn save_to(&self, path: &Path) -> Result<()> {
        let file = SeenFileRef {
            version: FILE_VERSION,
            matches: &self.matches,
        };
        history::write_json(path, &file)
    }

    pub fn clear(me: &str) {
        if let Some(path) = path(me) {
            let _ = std::fs::remove_file(path);
        }
    }

    /// Ajoute une partie (ou la remplace si elle est déjà là).
    pub fn record(&mut self, seen: SeenMatch) {
        self.matches.retain(|m| m.match_id != seen.match_id);
        self.matches.push(seen);
        self.normalize();
    }

    fn normalize(&mut self) {
        self.matches.sort_by_key(|m| Reverse(m.seen_millis));
        self.matches.truncate(MAX_SEEN);
    }

    /// Ta dernière partie enregistrée, hors `current`.
    pub fn latest(&self, current: &str) -> Option<&SeenMatch> {
        self.matches.iter().find(|m| m.match_id != current)
    }

    /// Les fois où ce joueur était dans tes parties enregistrées, hors `current`.
    pub fn met(&self, puuid: &str, current: &str) -> Option<Met> {
        let mut met: Option<Met> = None;
        for m in self.matches.iter().filter(|m| m.match_id != current) {
            let ally = if m.allies.iter().any(|p| p == puuid) {
                true
            } else if m.opponents.iter().any(|p| p == puuid) {
                false
            } else {
                continue;
            };
            // Les parties sont triées : la première trouvée est la plus récente.
            let entry = met.get_or_insert_with(|| Met {
                with: 0,
                against: 0,
                last_ally: ally,
                last_millis: m.seen_millis,
                last_match_id: m.match_id.clone(),
                last_map_id: m.map_id.clone(),
                previous_game: false,
            });
            if ally {
                entry.with += 1;
            } else {
                entry.against += 1;
            }
        }
        met
    }
}

fn path(me: &str) -> Option<PathBuf> {
    history::account_file("croises", me)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seat<'a>(puuid: &'a str, team: &'a str, hidden: bool) -> Seat<'a> {
        Seat { puuid, team, hidden }
    }

    fn game(id: &str, millis: u64, allies: &[&str], opponents: &[&str]) -> SeenMatch {
        SeenMatch {
            match_id: id.to_string(),
            seen_millis: millis,
            map_id: format!("/Game/Maps/{id}"),
            allies: allies.iter().map(|s| s.to_string()).collect(),
            opponents: opponents.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn hidden_players_me_and_party_are_never_recorded() {
        let party: HashSet<String> = ["me", "friend"].iter().map(|s| s.to_string()).collect();
        let seats = vec![
            seat("me", "Blue", false),
            seat("friend", "Blue", false),
            seat("mate", "Blue", false),
            seat("ghost", "Blue", true),
            seat("enemy", "Red", false),
            seat("enemy-ghost", "Red", true),
        ];
        let seen = seen_match("m1", "/Game/Maps/Ascent/Ascent", 5, "me", "Blue", seats, &party);
        assert_eq!(seen.allies, vec!["mate"]);
        assert_eq!(seen.opponents, vec!["enemy"]);
    }

    #[test]
    fn counts_with_and_against_and_keeps_last() {
        let mut log = SeenLog::default();
        log.record(game("old", 100, &["p"], &[]));
        log.record(game("mid", 200, &[], &["p"]));
        log.record(game("new", 300, &["q"], &[]));
        let met = log.met("p", "now").unwrap();
        assert_eq!((met.with, met.against), (1, 1));
        assert!(!met.last_ally);
        assert_eq!(met.last_match_id, "mid");
        assert_eq!(log.met("nobody", "now"), None);
        // La partie en cours ne compte pas.
        assert_eq!(log.met("q", "new"), None);
        assert_eq!(log.latest("new").unwrap().match_id, "mid");
    }

    #[test]
    fn record_replaces_and_trims() {
        let mut log = SeenLog::default();
        for i in 0..(MAX_SEEN as u64 + 5) {
            log.record(game(&format!("m{i}"), i, &["p"], &[]));
        }
        log.record(game("m3", 9999, &[], &["p"]));
        assert_eq!(log.matches.len(), MAX_SEEN);
        assert_eq!(log.matches[0].match_id, "m3");
        assert_eq!(log.matches.iter().filter(|m| m.match_id == "m3").count(), 1);
    }

    #[test]
    fn file_round_trip() {
        let dir = std::env::temp_dir().join(format!("valo-tracker-croises-test-{}", std::process::id()));
        let path = dir.join("croises-test.json");
        let mut log = SeenLog::default();
        log.record(game("a", 1, &["p"], &["q"]));
        log.save_to(&path).unwrap();
        let back = SeenLog::load_from(&path);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(back.matches, log.matches);
    }
}
