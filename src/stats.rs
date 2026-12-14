//! Calculs : KDA, %HS, ACS, victoires, séries ; rangs (acte en cours, acte
//! précédent, meilleur rang) ; groupes probables.

use crate::riot::models::{MatchDetails, Mmr};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Ligne d'un joueur dans une partie terminée.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MatchLine {
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub score: u32,
    pub rounds: u32,
    pub damage: f64,
    pub headshots: u32,
    pub bodyshots: u32,
    pub legshots: u32,
    pub won: bool,
}

/// Une ligne par joueur de la partie (clé : PUUID).
pub fn summarize(md: &MatchDetails) -> HashMap<String, MatchLine> {
    let winners: Vec<&str> = md
        .teams
        .iter()
        .flatten()
        .filter(|t| t.won)
        .map(|t| t.team_id.as_str())
        .collect();
    let mut out: HashMap<String, MatchLine> = HashMap::new();
    for p in &md.players {
        let line = out.entry(p.subject.clone()).or_default();
        line.won = winners.contains(&p.team_id.as_str());
        if let Some(s) = &p.stats {
            line.kills = s.kills;
            line.deaths = s.deaths;
            line.assists = s.assists;
            line.score = s.score;
            line.rounds = s.rounds_played;
        }
    }
    for round in md.round_results.iter().flatten() {
        for ps in round.player_stats.iter().flatten() {
            let line = out.entry(ps.subject.clone()).or_default();
            for d in ps.damage.iter().flatten() {
                line.damage += d.damage;
                line.headshots += d.headshots;
                line.bodyshots += d.bodyshots;
                line.legshots += d.legshots;
            }
        }
    }
    out
}

/// Ce que le tableau garde en mémoire d'un joueur dans une partie.
#[derive(Debug, Clone, Default)]
pub struct LiveLine {
    pub line: MatchLine,
    pub agent_id: String,
    pub party_id: String,
}

/// Une entrée par joueur de la partie (clé : PUUID).
pub fn live_lines(md: &MatchDetails) -> HashMap<String, LiveLine> {
    let mut lines = summarize(md);
    md.players
        .iter()
        .map(|p| {
            let live = LiveLine {
                line: lines.remove(&p.subject).unwrap_or_default(),
                agent_id: p.character_id.to_lowercase(),
                party_id: p.party_id.clone(),
            };
            (p.subject.clone(), live)
        })
        .collect()
}

/// Stats d'un joueur de la partie en cours, sur ses dernières parties.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerStats {
    pub overall: Aggregate,
    /// Agent joué et ligne, de la partie la plus récente à la plus ancienne.
    pub recent: Vec<(String, MatchLine)>,
}

/// Série en cours, comptée à partir de 3 parties.
pub const STREAK_MIN: u32 = 3;

impl PlayerStats {
    pub fn new(recent: Vec<(String, MatchLine)>) -> Self {
        Self {
            overall: Aggregate::of(recent.iter().map(|(_, l)| l)),
            recent,
        }
    }

    /// Ses parties avec cet agent.
    pub fn on_agent(&self, agent_id: &str) -> Aggregate {
        Aggregate::of(
            self.recent
                .iter()
                .filter(|(a, _)| a.eq_ignore_ascii_case(agent_id))
                .map(|(_, l)| l),
        )
    }

    /// `(victoires ?, nombre)` d'affilée sur ses dernières parties, à partir de 3.
    pub fn streak(&self) -> Option<(bool, u32)> {
        let won = self.recent.first()?.1.won;
        let count = self.recent.iter().take_while(|(_, l)| l.won == won).count() as u32;
        (count >= STREAK_MIN).then_some((won, count))
    }
}

/// Groupes probables parmi les joueurs visibles : deux joueurs de la même
/// équipe qui avaient le même groupe dans la dernière partie de l'un d'eux.
///
/// `players` : (PUUID, équipe) des joueurs visibles uniquement.
/// `last_match` : dernière partie connue de chaque joueur.
/// Renvoie un numéro de groupe (1, 2…) pour les joueurs groupés à au moins deux.
pub fn premades(
    players: &[(String, String)],
    last_match: &HashMap<String, String>,
    matches: &HashMap<String, HashMap<String, LiveLine>>,
) -> HashMap<String, u8> {
    let n = players.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for (a, (puuid, team)) in players.iter().enumerate() {
        let Some(lines) = last_match.get(puuid).and_then(|id| matches.get(id)) else {
            continue;
        };
        let Some(party) = lines.get(puuid).map(|l| l.party_id.as_str()).filter(|p| !p.is_empty())
        else {
            continue;
        };
        for (b, (other, other_team)) in players.iter().enumerate() {
            let same_party = lines.get(other).is_some_and(|l| l.party_id == party);
            if b != a && other_team == team && same_party {
                let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
                parent[ra] = rb;
            }
        }
    }
    let mut sizes: HashMap<usize, usize> = HashMap::new();
    for i in 0..n {
        *sizes.entry(root(&mut parent, i)).or_default() += 1;
    }
    let mut numbers: HashMap<usize, u8> = HashMap::new();
    let mut out = HashMap::new();
    for (i, (puuid, _)) in players.iter().enumerate() {
        let r = root(&mut parent, i);
        if sizes[&r] >= 2 {
            let next = numbers.len() as u8 + 1;
            out.insert(puuid.clone(), *numbers.entry(r).or_insert(next));
        }
    }
    out
}

/// Cumul sur plusieurs parties.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Aggregate {
    pub matches: u32,
    pub wins: u32,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub score: u32,
    pub rounds: u32,
    pub damage: f64,
    pub headshots: u32,
    pub bodyshots: u32,
    pub legshots: u32,
}

impl Aggregate {
    pub fn add(&mut self, l: &MatchLine) {
        self.matches += 1;
        self.wins += u32::from(l.won);
        self.kills += l.kills;
        self.deaths += l.deaths;
        self.assists += l.assists;
        self.score += l.score;
        self.rounds += l.rounds;
        self.damage += l.damage;
        self.headshots += l.headshots;
        self.bodyshots += l.bodyshots;
        self.legshots += l.legshots;
    }

    pub fn of<'a>(lines: impl IntoIterator<Item = &'a MatchLine>) -> Self {
        let mut agg = Self::default();
        for l in lines {
            agg.add(l);
        }
        agg
    }

    /// Kills, morts et assists moyens par partie.
    pub fn average_kda(&self) -> Option<(f32, f32, f32)> {
        if self.matches == 0 {
            return None;
        }
        let n = self.matches as f32;
        Some((
            self.kills as f32 / n,
            self.deaths as f32 / n,
            self.assists as f32 / n,
        ))
    }

    /// Ratio kills / morts (0 mort compte comme 1).
    pub fn kd(&self) -> Option<f32> {
        (self.matches > 0).then(|| self.kills as f32 / self.deaths.max(1) as f32)
    }

    /// Part des tirs touchés à la tête, en %.
    pub fn headshot_percent(&self) -> Option<f32> {
        let total = self.headshots + self.bodyshots + self.legshots;
        (total > 0).then(|| self.headshots as f32 * 100.0 / total as f32)
    }

    /// Score de combat moyen par manche.
    pub fn acs(&self) -> Option<f32> {
        (self.rounds > 0).then(|| self.score as f32 / self.rounds as f32)
    }

    /// Dégâts moyens par manche.
    pub fn adr(&self) -> Option<f32> {
        (self.rounds > 0).then(|| self.damage as f32 / self.rounds as f32)
    }

    /// Part de victoires, en %.
    pub fn win_rate(&self) -> Option<f32> {
        (self.matches > 0).then(|| self.wins as f32 * 100.0 / self.matches as f32)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rank {
    /// 0-2 : non classé ; 3 : Fer 1 ; … ; 27 : Radiant.
    pub tier: u32,
    pub ranked_rating: i64,
    /// Meilleur rang atteint pendant l'acte, s'il est connu et visible.
    pub peak_tier: Option<u32>,
    /// Le joueur cache son badge d'acte : on n'affiche ni son meilleur rang,
    /// ni ses rangs passés.
    pub peak_hidden: bool,
    /// Rang final de son dernier acte classé avant celui-ci.
    pub previous_tier: Option<u32>,
    /// Meilleur rang depuis 2022, tous actes confondus.
    pub career_peak: Option<u32>,
}

/// Début de l'épisode 5 (arrivée d'Ascendant). Avant, les rangs au-dessus de
/// Diamant avaient d'autres numéros : on ne regarde pas plus loin.
const ASCENDANT_ERA: &str = "2022-06-22";

/// Les actes classés, pour lire les rangs passés.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Acts {
    /// Acte en cours.
    pub active: Option<String>,
    /// Actes depuis 2022, du plus récent (l'acte en cours) au plus ancien.
    pub history: Vec<String>,
}

impl Acts {
    /// `seasons` : (ID, date de début ISO, en cours ?) des actes.
    pub fn new(seasons: Vec<(String, String, bool)>) -> Self {
        let mut seasons: Vec<_> = seasons
            .into_iter()
            .filter(|(_, start, _)| start.as_str() >= ASCENDANT_ERA)
            .collect();
        seasons.sort_by(|a, b| b.1.cmp(&a.1));
        let active = seasons.iter().position(|(_, _, active)| *active);
        // Les actes annoncés mais pas encore commencés sont ignorés.
        let started = active.map_or(seasons.as_slice(), |i| &seasons[i..]);
        Self {
            active: active.map(|i| seasons[i].0.clone()),
            history: started.iter().map(|(id, _, _)| id.clone()).collect(),
        }
    }
}

/// Rang de l'acte en cours, meilleur rang de l'acte, rang de l'acte précédent
/// et meilleur rang depuis 2022.
///
/// `is_me` : pour son propre compte, tout s'affiche même si le badge d'acte
/// est caché aux autres.
pub fn rank_info(mmr: &Mmr, acts: &Acts, is_me: bool) -> Rank {
    let peak_hidden = mmr.is_act_rank_badge_hidden && !is_me;
    let mut rank = Rank {
        tier: 0,
        ranked_rating: 0,
        peak_tier: None,
        peak_hidden,
        previous_tier: None,
        career_peak: None,
    };
    let seasons = mmr
        .queue_skills
        .get("competitive")
        .and_then(|q| q.seasonal_info.as_ref());
    let season = |act: &str| seasons.and_then(|s| s.get(act));
    // Meilleur rang d'un acte : rang avec au moins une victoire, ou rang final.
    let best_of = |act: &str| {
        let s = season(act)?;
        let best_win = s
            .wins_by_tier
            .iter()
            .flatten()
            .filter(|(_, wins)| **wins > 0)
            .filter_map(|(tier, _)| tier.parse::<u32>().ok())
            .max();
        best_win
            .into_iter()
            .chain((s.competitive_tier >= 3).then_some(s.competitive_tier))
            .max()
    };
    match acts.active.as_deref() {
        Some(act) => {
            if let Some(s) = season(act) {
                rank.tier = s.competitive_tier;
                rank.ranked_rating = s.ranked_rating;
            }
            if !peak_hidden {
                rank.peak_tier = best_of(act);
            }
        }
        None => {
            if let Some(u) = &mmr.latest_competitive_update {
                rank.tier = u.tier_after_update;
                rank.ranked_rating = u.ranked_rating_after_update;
            }
        }
    }
    if !peak_hidden {
        rank.previous_tier = acts
            .history
            .iter()
            .filter(|act| acts.active.as_ref() != Some(*act))
            .filter_map(|act| season(act).map(|s| s.competitive_tier))
            .find(|tier| *tier >= 3);
        rank.career_peak = acts.history.iter().filter_map(|act| best_of(act)).max();
    }
    rank
}

#[cfg(test)]
mod tests {
    use super::*;

    const MATCH: &str = r#"{
        "matchInfo": { "queueID": "competitive" },
        "teams": [
            { "teamId": "Blue", "won": true, "roundsPlayed": 20, "roundsWon": 13, "numPoints": 13 },
            { "teamId": "Red", "won": false, "roundsPlayed": 20, "roundsWon": 7, "numPoints": 7 }
        ],
        "players": [
            { "subject": "me", "gameName": "x", "tagLine": "y", "teamId": "Blue", "characterId": "jett",
              "stats": { "score": 4000, "roundsPlayed": 20, "kills": 20, "deaths": 15, "assists": 6 } },
            { "subject": "other", "teamId": "Red",
              "stats": { "kills": 10, "deaths": 0, "assists": 2 } }
        ],
        "roundResults": [
            { "roundNum": 0, "playerStats": [
                { "subject": "me", "damage": [
                    { "receiver": "e1", "damage": 150, "legshots": 0, "bodyshots": 1, "headshots": 1 },
                    { "receiver": "e2", "damage": 40.5, "legshots": 1, "bodyshots": 1, "headshots": 0 }
                ] },
                { "subject": "other", "damage": null }
            ] },
            { "roundNum": 1, "playerStats": [
                { "subject": "me", "damage": [
                    { "receiver": "e1", "damage": 160, "legshots": 0, "bodyshots": 0, "headshots": 2 }
                ] }
            ] }
        ]
    }"#;

    #[test]
    fn summarize_match() {
        let md: MatchDetails = serde_json::from_str(MATCH).unwrap();
        let s = summarize(&md);
        let me = s["me"];
        assert_eq!((me.kills, me.deaths, me.assists), (20, 15, 6));
        assert_eq!((me.score, me.rounds), (4000, 20));
        assert_eq!((me.headshots, me.bodyshots, me.legshots), (3, 2, 1));
        assert_eq!(me.damage, 350.5);
        assert!(me.won);
        assert!(!s["other"].won);
        assert_eq!(s["other"].headshots, 0);
    }

    fn line(kills: u32, deaths: u32, assists: u32, hs: u32, body: u32, won: bool) -> MatchLine {
        MatchLine {
            kills,
            deaths,
            assists,
            score: kills * 200,
            rounds: 20,
            damage: kills as f64 * 150.0,
            headshots: hs,
            bodyshots: body,
            legshots: 0,
            won,
        }
    }

    #[test]
    fn aggregate_math() {
        let mut agg = Aggregate::default();
        assert_eq!(agg.average_kda(), None);
        assert_eq!(agg.headshot_percent(), None);
        assert_eq!(agg.acs(), None);
        agg.add(&line(20, 10, 4, 1, 3, true));
        agg.add(&line(10, 10, 6, 1, 3, false));
        assert_eq!(agg.average_kda(), Some((15.0, 10.0, 5.0)));
        assert_eq!(agg.kd(), Some(1.5));
        assert_eq!(agg.headshot_percent(), Some(25.0));
        assert_eq!(agg.acs(), Some(150.0));
        assert_eq!(agg.adr(), Some(112.5));
        assert_eq!(agg.win_rate(), Some(50.0));
    }

    #[test]
    fn kd_with_no_deaths() {
        let agg = Aggregate::of(&[MatchLine { kills: 7, ..Default::default() }]);
        assert_eq!(agg.kd(), Some(7.0));
    }

    const MMR: &str = r#"{
        "QueueSkills": { "competitive": { "SeasonalInfoBySeasonID": {
            "act-now": { "SeasonID": "act-now", "CompetitiveTier": 14, "RankedRating": 52,
                         "WinsByTier": { "13": 4, "16": 2, "14": 7 } },
            "act-old": { "SeasonID": "act-old", "CompetitiveTier": 9, "RankedRating": 10, "WinsByTier": null }
        } } },
        "LatestCompetitiveUpdate": { "TierAfterUpdate": 13, "RankedRatingAfterUpdate": 80 },
        "IsActRankBadgeHidden": false
    }"#;

    /// Actes du plus récent au plus ancien, `active` en cours.
    fn acts(active: Option<&str>, history: &[&str]) -> Acts {
        Acts {
            active: active.map(str::to_string),
            history: history.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn rank_and_peak() {
        let mmr: Mmr = serde_json::from_str(MMR).unwrap();
        let r = rank_info(&mmr, &acts(Some("act-now"), &["act-now", "act-old"]), false);
        assert_eq!((r.tier, r.ranked_rating, r.peak_tier), (14, 52, Some(16)));
        assert_eq!(r.previous_tier, Some(9));
        assert_eq!(r.career_peak, Some(16));
        let old = rank_info(&mmr, &acts(Some("act-old"), &["act-old"]), false);
        assert_eq!((old.tier, old.peak_tier, old.previous_tier), (9, Some(9), None));
        // Nouvel acte pas encore joué : non classé, mais l'acte d'avant est connu.
        let new = rank_info(&mmr, &acts(Some("act-new"), &["act-new", "act-now", "act-old"]), false);
        assert_eq!((new.tier, new.previous_tier, new.career_peak), (0, Some(14), Some(16)));
        let latest = rank_info(&mmr, &Acts::default(), false);
        assert_eq!((latest.tier, latest.ranked_rating), (13, 80));
    }

    #[test]
    fn hidden_badge_hides_past_ranks() {
        let mut mmr: Mmr = serde_json::from_str(MMR).unwrap();
        mmr.is_act_rank_badge_hidden = true;
        let all = acts(Some("act-now"), &["act-now", "act-old"]);
        let other = rank_info(&mmr, &all, false);
        assert!(other.peak_hidden);
        assert_eq!((other.peak_tier, other.previous_tier, other.career_peak), (None, None, None));
        assert_eq!(other.tier, 14, "le rang actuel reste affiché");
        let me = rank_info(&mmr, &all, true);
        assert_eq!((me.peak_tier, me.previous_tier), (Some(16), Some(9)));
    }

    #[test]
    fn empty_seasonal_info() {
        let empty: Mmr = serde_json::from_str(
            r#"{ "QueueSkills": { "competitive": { "SeasonalInfoBySeasonID": null } } }"#,
        )
        .unwrap();
        let r = rank_info(&empty, &acts(Some("act-now"), &["act-now"]), false);
        assert_eq!((r.tier, r.previous_tier, r.career_peak), (0, None, None));
    }

    #[test]
    fn acts_skip_future_and_pre_ascendant_acts() {
        let a = Acts::new(vec![
            ("e4".to_string(), "2022-01-11T00:00:00Z".to_string(), false),
            ("now".to_string(), "2026-11-04T13:00:00Z".to_string(), true),
            ("next".to_string(), "2027-01-06T13:00:00Z".to_string(), false),
            ("before".to_string(), "2026-08-26T13:00:00Z".to_string(), false),
        ]);
        assert_eq!(a.active.as_deref(), Some("now"));
        assert_eq!(a.history, vec!["now", "before"]);
    }

    fn won(won: bool) -> MatchLine {
        MatchLine { won, kills: 10, deaths: 10, ..Default::default() }
    }

    #[test]
    fn streak_and_agent_stats() {
        let s = PlayerStats::new(vec![
            ("jett".into(), won(false)),
            ("jett".into(), won(false)),
            ("sova".into(), won(false)),
            ("jett".into(), won(true)),
        ]);
        assert_eq!(s.streak(), Some((false, 3)));
        assert_eq!(s.on_agent("JETT").matches, 3);
        assert_eq!(s.on_agent("omen").matches, 0);
        let short = PlayerStats::new(vec![("jett".into(), won(true)), ("jett".into(), won(false))]);
        assert_eq!(short.streak(), None);
        assert_eq!(PlayerStats::default().streak(), None);
    }

    #[test]
    fn premades_from_last_matches() {
        let party = |p: &str| LiveLine { party_id: p.to_string(), ..Default::default() };
        // Dernière partie de a : a et b dans le même groupe, c ailleurs.
        // Dernière partie de d : d et e ensemble, mais e est dans l'autre équipe.
        let matches: HashMap<String, HashMap<String, LiveLine>> = [
            ("m-a".to_string(), [("a", party("p1")), ("b", party("p1")), ("c", party("p2"))]
                .into_iter().map(|(k, v)| (k.to_string(), v)).collect()),
            ("m-d".to_string(), [("d", party("p9")), ("e", party("p9"))]
                .into_iter().map(|(k, v)| (k.to_string(), v)).collect()),
        ]
        .into();
        let last: HashMap<String, String> = [("a", "m-a"), ("d", "m-d")]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let players: Vec<(String, String)> = [("a", "Blue"), ("b", "Blue"), ("c", "Blue"), ("d", "Red"), ("e", "Blue")]
            .into_iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect();
        let groups = premades(&players, &last, &matches);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups["a"], groups["b"]);
        assert!(!groups.contains_key("c") && !groups.contains_key("d") && !groups.contains_key("e"));
    }
}
