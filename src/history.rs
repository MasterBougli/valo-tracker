//! Ton historique : tes parties terminées, gardées en cache sur le disque.
//!
//! Seule ta propre ligne de chaque partie est enregistrée (stats, résultat,
//! RR) : rien sur les autres joueurs dans ce fichier. Les joueurs déjà
//! croisés ont leur propre fichier (voir `encounters`).

use crate::advanced::{self, AdvancedLine, WeaponLine};
use crate::riot::models::{CompetitiveUpdate, MatchDetails, TeamResult};
use crate::stats::{self, Aggregate, MatchLine};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// À changer quand le calcul d'une partie change : l'ancien cache est alors ignoré.
const CACHE_VERSION: u32 = 2;
/// Parties gardées sur le disque, au plus.
pub const MAX_CACHED: usize = 500;
/// À augmenter quand on lit plus de choses dans les détails d'une partie :
/// les parties encore proposées par le serveur sont alors relues, les plus
/// anciennes gardent ce qu'elles ont.
/// 1 : stats avancées. 2 : armes et économie.
pub const DETAILS_VERSION: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Win,
    Loss,
    Draw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RrChange {
    pub tier_before: u32,
    pub tier_after: u32,
    pub rr_before: i64,
    pub rr_after: i64,
    pub earned: i64,
}

impl RrChange {
    /// Match de placement : pas encore de rang avant la partie, 0 RR gagné.
    pub fn is_placement(&self) -> bool {
        self.tier_before < 3
    }
}

impl From<&CompetitiveUpdate> for RrChange {
    fn from(u: &CompetitiveUpdate) -> Self {
        Self {
            tier_before: u.tier_before_update,
            tier_after: u.tier_after_update,
            rr_before: u.ranked_rating_before_update,
            rr_after: u.ranked_rating_after_update,
            earned: u.ranked_rating_earned,
        }
    }
}

/// Une de tes parties terminées.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OwnMatch {
    pub match_id: String,
    pub start_millis: u64,
    pub length_millis: u64,
    pub queue_id: String,
    pub custom: bool,
    pub map_id: String,
    pub season_id: String,
    pub agent_id: String,
    pub outcome: Outcome,
    /// Manches gagnées / perdues (modes à deux équipes).
    pub score: Option<(u32, u32)>,
    pub line: MatchLine,
    pub rr: Option<RrChange>,
    /// Premiers kills, KAST, clutchs… (modes avec spike seulement).
    #[serde(default)]
    pub advanced: Option<AdvancedLine>,
    /// Tes kills et tes manches par arme (mêmes modes).
    #[serde(default)]
    pub weapons: Vec<WeaponLine>,
    /// Voir [`DETAILS_VERSION`].
    #[serde(default)]
    pub details_version: u8,
}

impl OwnMatch {
    pub fn is_competitive(&self) -> bool {
        !self.custom && self.queue_id == "competitive"
    }
}

/// Ta partie, à partir de ses détails. `None` si tu n'y as pas joué.
pub fn own_match(md: &MatchDetails, me: &str) -> Option<OwnMatch> {
    let info = md.match_info.as_ref()?;
    let player = md.players.iter().find(|p| p.subject == me)?;
    let line = stats::summarize(md).remove(me).unwrap_or_default();
    let teams = md.teams.as_deref().unwrap_or_default();
    let mine = teams.iter().find(|t| t.team_id == player.team_id);
    let outcome = match mine {
        Some(t) if t.won => Outcome::Win,
        _ if teams.iter().any(|t| t.won) => Outcome::Loss,
        _ => Outcome::Draw,
    };
    // `numPoints` : manches gagnées, ou points dans les modes sans manches
    // (Team Deathmatch, Escalation…), là où `roundsWon` vaut 0 ou 1.
    let points = |t: &TeamResult| t.num_points.unwrap_or(t.rounds_won);
    let rounds = advanced::breakdown(md, me);
    let score = match mine {
        Some(m) if teams.len() == 2 => teams
            .iter()
            .find(|t| t.team_id != m.team_id)
            .map(|other| (points(m), points(other))),
        _ => None,
    };
    Some(OwnMatch {
        match_id: info.match_id.clone(),
        start_millis: info.game_start_millis,
        length_millis: info.game_length_millis.unwrap_or_default(),
        queue_id: info.queue_id.clone(),
        custom: info.provisioning_flow == "CustomGame",
        map_id: info.map_id.clone(),
        season_id: info.season_id.clone(),
        agent_id: player.character_id.clone(),
        outcome,
        score,
        line,
        rr: None,
        advanced: rounds.as_ref().map(advanced::advanced_line),
        weapons: rounds.as_ref().map(advanced::weapon_lines).unwrap_or_default(),
        details_version: DETAILS_VERSION,
    })
}

impl OwnMatch {
    /// Fixe l'ID de la partie (celui demandé au serveur fait foi).
    pub fn with_id(mut self, match_id: &str) -> Self {
        self.match_id = match_id.to_string();
        self
    }
}

/// Moyenne de tes parties précédentes du même mode, pour comparer une partie.
pub fn baseline<'a>(
    history: impl IntoIterator<Item = &'a OwnMatch>,
    current: &OwnMatch,
    limit: usize,
) -> Aggregate {
    let mut previous: Vec<&OwnMatch> = history
        .into_iter()
        .filter(|m| {
            m.match_id != current.match_id
                && m.queue_id == current.queue_id
                && m.start_millis < current.start_millis
        })
        .collect();
    previous.sort_by_key(|m| Reverse(m.start_millis));
    Aggregate::of(previous.iter().take(limit).map(|m| &m.line))
}

/// Stats regroupées (par agent, par carte…), les plus jouées d'abord.
pub fn group_by<'a>(
    matches: impl IntoIterator<Item = &'a OwnMatch>,
    key: impl Fn(&OwnMatch) -> &str,
) -> Vec<(String, Aggregate)> {
    let mut groups: HashMap<String, Aggregate> = HashMap::new();
    for m in matches {
        groups.entry(key(m).to_string()).or_default().add(&m.line);
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by(|a, b| b.1.matches.cmp(&a.1.matches).then_with(|| a.0.cmp(&b.0)));
    groups
}

/// Un point de la courbe de RR.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RrPoint {
    pub start_millis: u64,
    pub tier: u32,
    pub rr: i64,
    pub earned: i64,
    pub placement: bool,
    /// Position sur l'échelle (voir [`ladder_value`]).
    pub value: i64,
}

/// 100 points par rang (Fer 1 = 0) ; à partir d'Immortel, les RR s'accumulent.
pub fn ladder_value(tier: u32, rr: i64) -> i64 {
    if tier < 3 {
        return 0;
    }
    let base = (i64::from(tier.min(24)) - 3) * 100;
    if tier >= 24 { base + rr.max(0) } else { base + rr.clamp(0, 99) }
}

/// Tes parties classées de l'acte, dans l'ordre chronologique.
pub fn rr_curve<'a>(
    matches: impl IntoIterator<Item = &'a OwnMatch>,
    act: Option<&str>,
) -> Vec<RrPoint> {
    let mut points: Vec<RrPoint> = matches
        .into_iter()
        .filter(|m| act.is_none_or(|a| m.season_id == a))
        .filter_map(|m| {
            let rr = m.rr?;
            (rr.tier_after >= 3).then(|| RrPoint {
                start_millis: m.start_millis,
                tier: rr.tier_after,
                rr: rr.rr_after,
                earned: rr.earned,
                placement: rr.is_placement(),
                value: ladder_value(rr.tier_after, rr.rr_after),
            })
        })
        .collect();
    points.sort_by_key(|p| p.start_millis);
    points
}

/// Ta session de jeu en cours : tes dernières parties à moins de 3 h l'une
/// de l'autre, si la plus récente date de moins de 6 h.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Session {
    pub games: u32,
    pub wins: u32,
    pub losses: u32,
    pub draws: u32,
    /// RR gagnés ou perdus en classé (hors placements).
    pub rr: i64,
    pub ranked: u32,
}

const SESSION_GAP_MILLIS: u64 = 3 * 3_600_000;
const SESSION_RECENT_MILLIS: u64 = 6 * 3_600_000;

/// `matches` : les plus récentes d'abord.
pub fn session(matches: &[OwnMatch], now_millis: u64) -> Option<Session> {
    let end = |m: &OwnMatch| m.start_millis + m.length_millis;
    let latest = matches.first()?;
    if now_millis.saturating_sub(end(latest)) > SESSION_RECENT_MILLIS {
        return None;
    }
    let mut session = Session::default();
    let mut previous_start = latest.start_millis;
    for m in matches {
        if previous_start.saturating_sub(end(m)) > SESSION_GAP_MILLIS {
            break;
        }
        previous_start = m.start_millis;
        session.games += 1;
        match m.outcome {
            Outcome::Win => session.wins += 1,
            Outcome::Loss => session.losses += 1,
            Outcome::Draw => session.draws += 1,
        }
        if let Some(rr) = m.rr.filter(|rr| m.is_competitive() && !rr.is_placement()) {
            session.rr += rr.earned;
            session.ranked += 1;
        }
    }
    Some(session)
}

/// Ce qu'il te manque pour le rang suivant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RankGoal {
    pub next_tier: u32,
    pub rr_needed: i64,
    /// RR moyens par victoire (positif) et par défaite (positif aussi).
    pub avg_win: Option<f32>,
    pub avg_loss: Option<f32>,
    /// Victoires nécessaires au gain moyen.
    pub wins_needed: Option<u32>,
    /// RR moyens par partie, victoires et défaites comprises.
    pub per_game: Option<f32>,
    /// Parties classées utilisées pour les moyennes.
    pub sample: u32,
}

/// Parties classées récentes utilisées pour l'objectif de rang.
pub const GOAL_SAMPLE: usize = 20;

/// Jusqu'à Ascendant 3 : à partir d'Immortel, les paliers ne sont plus de 100 RR.
pub fn rank_goal(matches: &[OwnMatch], tier: u32, rr: i64) -> Option<RankGoal> {
    if !(3..=23).contains(&tier) {
        return None;
    }
    let rr_needed = (100 - rr).max(1);
    let recent: Vec<(Outcome, i64)> = matches
        .iter()
        .filter(|m| m.is_competitive())
        .filter_map(|m| m.rr.filter(|r| !r.is_placement()).map(|r| (m.outcome, r.earned)))
        .take(GOAL_SAMPLE)
        .collect();
    let mean = |values: Vec<i64>| {
        (!values.is_empty()).then(|| values.iter().sum::<i64>() as f32 / values.len() as f32)
    };
    let avg_win = mean(
        recent
            .iter()
            .filter(|(o, e)| *o == Outcome::Win && *e > 0)
            .map(|(_, e)| *e)
            .collect(),
    );
    let avg_loss = mean(
        recent
            .iter()
            .filter(|(o, e)| *o == Outcome::Loss && *e < 0)
            .map(|(_, e)| -*e)
            .collect(),
    );
    Some(RankGoal {
        next_tier: tier + 1,
        rr_needed,
        avg_win,
        avg_loss,
        wins_needed: avg_win.map(|w| (rr_needed as f32 / w).ceil().max(1.0) as u32),
        per_game: mean(recent.iter().map(|(_, e)| *e).collect()),
        sample: recent.len() as u32,
    })
}

/// Moments de la journée, pour tes stats selon l'heure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DaySlot {
    Morning,
    Afternoon,
    Evening,
    Night,
}

impl DaySlot {
    pub const ALL: [DaySlot; 4] = [DaySlot::Morning, DaySlot::Afternoon, DaySlot::Evening, DaySlot::Night];

    pub fn of_hour(hour: u32) -> Self {
        match hour {
            6..=11 => DaySlot::Morning,
            12..=17 => DaySlot::Afternoon,
            18..=23 => DaySlot::Evening,
            _ => DaySlot::Night,
        }
    }
}

/// Tes stats par moment de la journée. `local_hour` : heure locale d'un instant.
pub fn by_day_slot<'a>(
    matches: impl IntoIterator<Item = &'a OwnMatch>,
    local_hour: impl Fn(u64) -> u32,
) -> Vec<(DaySlot, Aggregate)> {
    let matches: Vec<&OwnMatch> = matches.into_iter().collect();
    DaySlot::ALL
        .into_iter()
        .map(|slot| {
            let agg = Aggregate::of(
                matches
                    .iter()
                    .filter(|m| DaySlot::of_hour(local_hour(m.start_millis)) == slot)
                    .map(|m| &m.line),
            );
            (slot, agg)
        })
        .collect()
}

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

pub fn relative_time(start_millis: u64, now_millis: u64) -> String {
    let minutes = now_millis.saturating_sub(start_millis) / 60_000;
    let (hours, days) = (minutes / 60, minutes / 1440);
    match minutes {
        0 => t!("à l'instant", "just now").to_string(),
        1..=59 => tf!("il y a {minutes} min", "{minutes} min ago"),
        60..=1439 => tf!("il y a {hours} h", "{hours} h ago"),
        1440..=2879 => t!("hier", "yesterday").to_string(),
        _ => tf!("il y a {days} j", "{days} days ago"),
    }
}

// ---------- Cache disque ----------

#[derive(Serialize, Deserialize)]
struct CacheFile {
    version: u32,
    matches: Vec<OwnMatch>,
}

/// `%LOCALAPPDATA%\valo-tracker`. Les tests ont leur propre dossier : même ceux qui
/// parlent au vrai Riot Client ne doivent jamais toucher à tes fichiers.
pub fn cache_dir() -> Option<PathBuf> {
    if cfg!(test) {
        return Some(std::env::temp_dir().join("valo-tracker-test"));
    }
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("valo-tracker"))
}

/// Un fichier par compte Riot : `{kind}-{puuid}.json`.
pub fn account_file(kind: &str, puuid: &str) -> Option<PathBuf> {
    let safe: String = puuid.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    cache_dir().map(|d| d.join(format!("{kind}-{safe}.json")))
}

fn cache_path(puuid: &str) -> Option<PathBuf> {
    account_file("historique", puuid)
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    write_file(path, &serde_json::to_vec(value)?)
}

/// Écriture dans un fichier temporaire puis renommage : pas de fichier à moitié écrit.
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    // Sur le disque avant de remplacer l'ancien : une coupure de courant ne doit
    // pas laisser un fichier vide à la place.
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn load(puuid: &str) -> Vec<OwnMatch> {
    cache_path(puuid).map(|p| load_from(&p)).unwrap_or_default()
}

pub fn save(puuid: &str, matches: &[OwnMatch]) -> Result<()> {
    let path = cache_path(puuid).context(t!("dossier LOCALAPPDATA introuvable", "LOCALAPPDATA folder not found"))?;
    save_to(&path, matches)
}

pub fn clear(puuid: &str) {
    if let Some(path) = cache_path(puuid) {
        let _ = std::fs::remove_file(path);
    }
}

fn load_from(path: &Path) -> Vec<OwnMatch> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<CacheFile>(&bytes).ok())
        .filter(|c| c.version == CACHE_VERSION)
        .map(|c| c.matches)
        .unwrap_or_default()
}

fn save_to(path: &Path, matches: &[OwnMatch]) -> Result<()> {
    let mut newest: Vec<OwnMatch> = matches.to_vec();
    newest.sort_by_key(|m| Reverse(m.start_millis));
    newest.truncate(MAX_CACHED);
    let file = CacheFile {
        version: CACHE_VERSION,
        matches: newest,
    };
    write_json(path, &file)
}

#[cfg(test)]
mod tests;
