//! Ton historique : tes parties terminées, gardées en cache sur le disque.
//!
//! Seule ta propre ligne de chaque partie est enregistrée (stats, résultat,
//! RR) : rien sur les autres joueurs dans ce fichier. Les joueurs déjà
//! croisés ont leur propre fichier (voir `encounters`).

use crate::advanced::{self, AdvancedLine};
use crate::riot::models::{CompetitiveUpdate, MatchDetails, TeamResult};
use crate::stats::{self, Aggregate, MatchLine};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// À changer quand le calcul d'une partie change : l'ancien cache est alors ignoré.
const CACHE_VERSION: u32 = 2;
/// Parties gardées sur le disque, au plus.
pub const MAX_CACHED: usize = 500;
/// À augmenter quand on lit plus de choses dans les détails d'une partie :
/// les parties encore proposées par le serveur sont alors relues, les plus
/// anciennes gardent ce qu'elles ont.
pub const DETAILS_VERSION: u8 = 1;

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
        advanced: advanced::advanced_line(md, me),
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

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

pub fn relative_time(start_millis: u64, now_millis: u64) -> String {
    let minutes = now_millis.saturating_sub(start_millis) / 60_000;
    match minutes {
        0 => "à l'instant".to_string(),
        1..=59 => format!("il y a {minutes} min"),
        60..=1439 => format!("il y a {} h", minutes / 60),
        1440..=2879 => "hier".to_string(),
        _ => format!("il y a {} j", minutes / 1440),
    }
}

// ---------- Cache disque ----------

#[derive(Serialize, Deserialize)]
struct CacheFile {
    version: u32,
    matches: Vec<OwnMatch>,
}

/// `%LOCALAPPDATA%\valo-tracker`
pub fn cache_dir() -> Option<PathBuf> {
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

/// Écriture dans un fichier temporaire puis renommage : pas de fichier à moitié écrit.
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(value)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn load(puuid: &str) -> Vec<OwnMatch> {
    cache_path(puuid).map(|p| load_from(&p)).unwrap_or_default()
}

pub fn save(puuid: &str, matches: &[OwnMatch]) -> Result<()> {
    let path = cache_path(puuid).context("dossier LOCALAPPDATA introuvable")?;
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
mod tests {
    use super::*;

    const MATCH: &str = r#"{
        "matchInfo": { "matchId": "m1", "mapId": "/Game/Maps/Ascent/Ascent", "queueID": "competitive",
                       "gameStartMillis": 1000, "gameLengthMillis": 2400000,
                       "seasonId": "act-now", "provisioningFlowID": "Matchmaking" },
        "teams": [
            { "teamId": "Blue", "won": false, "roundsPlayed": 22, "roundsWon": 9 },
            { "teamId": "Red", "won": true, "roundsPlayed": 22, "roundsWon": 13 }
        ],
        "players": [
            { "subject": "me", "teamId": "Blue", "characterId": "agent-jett",
              "stats": { "score": 4400, "roundsPlayed": 22, "kills": 18, "deaths": 17, "assists": 4 } },
            { "subject": "enemy", "gameName": "Pas lu", "teamId": "Red", "characterId": "agent-raze",
              "stats": { "score": 6000, "roundsPlayed": 22, "kills": 25, "deaths": 12, "assists": 3 } }
        ],
        "roundResults": null
    }"#;

    #[test]
    fn builds_own_match() {
        let md: MatchDetails = serde_json::from_str(MATCH).unwrap();
        let m = own_match(&md, "me").unwrap().with_id("m1");
        assert_eq!(m.match_id, "m1");
        assert_eq!(m.outcome, Outcome::Loss);
        assert_eq!(m.score, Some((9, 13)));
        assert_eq!(m.agent_id, "agent-jett");
        assert_eq!((m.line.kills, m.line.score, m.line.rounds), (18, 4400, 22));
        assert!(m.is_competitive());
        assert!(own_match(&md, "stranger").is_none());
    }

    #[test]
    fn score_uses_points_when_rounds_do_not_count() {
        // Escalation : une seule « manche », le score est en points.
        let json = MATCH
            .replace(r#""roundsWon": 9 }"#, r#""roundsWon": 0, "numPoints": 12 }"#)
            .replace(r#""roundsWon": 13 }"#, r#""roundsWon": 1, "numPoints": 13 }"#);
        let md: MatchDetails = serde_json::from_str(&json).unwrap();
        assert_eq!(own_match(&md, "me").unwrap().score, Some((12, 13)));
    }

    #[test]
    fn draw_when_no_team_won() {
        let json = MATCH.replace(r#""won": true"#, r#""won": false"#);
        let md: MatchDetails = serde_json::from_str(&json).unwrap();
        assert_eq!(own_match(&md, "me").unwrap().outcome, Outcome::Draw);
    }

    fn sample(id: &str, start: u64, queue: &str, kills: u32, agent: &str) -> OwnMatch {
        OwnMatch {
            match_id: id.to_string(),
            start_millis: start,
            length_millis: 0,
            queue_id: queue.to_string(),
            custom: false,
            map_id: "/Game/Maps/Bind/Bind".to_string(),
            season_id: "act".to_string(),
            agent_id: agent.to_string(),
            outcome: Outcome::Win,
            score: Some((13, 5)),
            line: MatchLine { kills, deaths: 10, ..Default::default() },
            rr: None,
            advanced: None,
            details_version: DETAILS_VERSION,
        }
    }

    #[test]
    fn session_stops_at_a_long_break() {
        let hour = 3_600_000;
        let now = 100 * hour;
        let m = |id: &str, start: u64, outcome: Outcome, earned: Option<i64>| {
            let mut x = sample(id, start, "competitive", 10, "x");
            x.length_millis = hour / 2;
            x.outcome = outcome;
            x.rr = earned.map(|e| RrChange { tier_before: 10, tier_after: 10, rr_before: 50, rr_after: 50, earned: e });
            x
        };
        // Les plus récentes d'abord : 3 parties ce soir, puis une la veille.
        let matches = vec![
            m("c", now - 2 * hour, Outcome::Win, Some(20)),
            m("b", now - 3 * hour, Outcome::Loss, Some(-15)),
            m("a", now - 4 * hour, Outcome::Win, None),
            m("old", now - 30 * hour, Outcome::Win, Some(25)),
        ];
        let s = session(&matches, now).unwrap();
        assert_eq!((s.games, s.wins, s.losses), (3, 2, 1));
        assert_eq!((s.rr, s.ranked), (5, 2));
        // Plus rien depuis 10 h : pas de session en cours.
        assert_eq!(session(&matches, now + 10 * hour), None);
        assert_eq!(session(&[], now), None);
    }

    #[test]
    fn baseline_uses_previous_same_mode() {
        let history = vec![
            sample("a", 1, "competitive", 10, "x"),
            sample("b", 2, "unrated", 30, "x"),
            sample("c", 3, "competitive", 20, "x"),
            sample("d", 4, "competitive", 99, "x"),
        ];
        let current = history[3].clone();
        let base = baseline(&history, &current, 20);
        assert_eq!(base.matches, 2);
        assert_eq!(base.kills, 30);
        assert_eq!(baseline(&history, &current, 1).kills, 20, "seulement la plus récente");
    }

    #[test]
    fn groups_sorted_by_games() {
        let history = vec![
            sample("a", 1, "competitive", 10, "sova"),
            sample("b", 2, "competitive", 10, "jett"),
            sample("c", 3, "competitive", 10, "jett"),
        ];
        let groups = group_by(&history, |m| &m.agent_id);
        assert_eq!(groups[0].0, "jett");
        assert_eq!(groups[0].1.matches, 2);
        assert_eq!(groups[1].0, "sova");
    }

    #[test]
    fn ladder_and_curve() {
        assert_eq!(ladder_value(3, 50), 50);
        assert_eq!(ladder_value(14, 52), 1152);
        assert_eq!(ladder_value(24, 0), 2100);
        assert_eq!(ladder_value(26, 250), 2350);
        assert_eq!(ladder_value(0, 0), 0);

        let mut late = sample("late", 20, "competitive", 0, "x");
        late.rr = Some(RrChange { tier_before: 9, tier_after: 10, rr_before: 90, rr_after: 8, earned: 18 });
        let mut early = sample("early", 10, "competitive", 0, "x");
        early.rr = Some(RrChange { tier_before: 9, tier_after: 9, rr_before: 70, rr_after: 90, earned: 20 });
        let mut placement = sample("p", 5, "competitive", 0, "x");
        placement.rr = Some(RrChange { tier_before: 0, tier_after: 0, rr_before: 0, rr_after: 0, earned: 0 });
        let mut other_act = sample("o", 1, "competitive", 0, "x");
        other_act.season_id = "old".to_string();
        other_act.rr = early.rr;

        let curve = rr_curve(&[late, early, placement, other_act], Some("act"));
        let values: Vec<i64> = curve.iter().map(|p| p.value).collect();
        assert_eq!(values, vec![690, 708]);
    }

    #[test]
    fn relative_times() {
        let now = 10 * 86_400_000;
        assert_eq!(relative_time(now, now), "à l'instant");
        assert_eq!(relative_time(now - 5 * 60_000, now), "il y a 5 min");
        assert_eq!(relative_time(now - 3 * 3_600_000, now), "il y a 3 h");
        assert_eq!(relative_time(now - 30 * 3_600_000, now), "hier");
        assert_eq!(relative_time(now - 4 * 86_400_000, now), "il y a 4 j");
    }

    #[test]
    fn cache_round_trip() {
        let dir = std::env::temp_dir().join(format!("valo-tracker-test-{}", std::process::id()));
        let path = dir.join("historique.json");
        let matches = vec![sample("a", 1, "competitive", 10, "x"), sample("b", 2, "unrated", 5, "y")];
        save_to(&path, &matches).unwrap();
        let loaded = load_from(&path);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].match_id, "b", "plus récente d'abord");
        assert_eq!(loaded[1], matches[0]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(load_from(&path).is_empty());
    }
}
