//! Calculs : KDA, %HS, ACS, victoires ; rang de l'acte en cours et meilleur rang.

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
    /// Le joueur cache son badge d'acte : on n'affiche pas son meilleur rang.
    pub peak_hidden: bool,
}

/// Rang de l'acte en cours et meilleur rang de l'acte.
///
/// `is_me` : pour son propre compte, le meilleur rang s'affiche même si le
/// badge d'acte est caché aux autres.
pub fn rank_info(mmr: &Mmr, active_act: Option<&str>, is_me: bool) -> Rank {
    let peak_hidden = mmr.is_act_rank_badge_hidden && !is_me;
    let mut rank = Rank {
        tier: 0,
        ranked_rating: 0,
        peak_tier: None,
        peak_hidden,
    };
    match active_act {
        Some(act) => {
            let season = mmr
                .queue_skills
                .get("competitive")
                .and_then(|q| q.seasonal_info.as_ref())
                .and_then(|seasons| seasons.get(act));
            if let Some(s) = season {
                rank.tier = s.competitive_tier;
                rank.ranked_rating = s.ranked_rating;
                if !peak_hidden {
                    let best_win = s
                        .wins_by_tier
                        .iter()
                        .flatten()
                        .filter(|(_, wins)| **wins > 0)
                        .filter_map(|(tier, _)| tier.parse::<u32>().ok())
                        .max();
                    rank.peak_tier = best_win
                        .into_iter()
                        .chain((s.competitive_tier >= 3).then_some(s.competitive_tier))
                        .max();
                }
            }
        }
        None => {
            if let Some(u) = &mmr.latest_competitive_update {
                rank.tier = u.tier_after_update;
                rank.ranked_rating = u.ranked_rating_after_update;
            }
        }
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

    #[test]
    fn rank_and_peak() {
        let mmr: Mmr = serde_json::from_str(MMR).unwrap();
        let r = rank_info(&mmr, Some("act-now"), false);
        assert_eq!((r.tier, r.ranked_rating, r.peak_tier), (14, 52, Some(16)));
        let old = rank_info(&mmr, Some("act-old"), false);
        assert_eq!((old.tier, old.peak_tier), (9, Some(9)));
        assert_eq!(rank_info(&mmr, Some("act-new"), false).tier, 0);
        let latest = rank_info(&mmr, None, false);
        assert_eq!((latest.tier, latest.ranked_rating), (13, 80));
    }

    #[test]
    fn peak_respects_hidden_badge() {
        let mut mmr: Mmr = serde_json::from_str(MMR).unwrap();
        mmr.is_act_rank_badge_hidden = true;
        let other = rank_info(&mmr, Some("act-now"), false);
        assert!(other.peak_hidden);
        assert_eq!(other.peak_tier, None);
        assert_eq!(other.tier, 14, "le rang actuel reste affiché");
        let me = rank_info(&mmr, Some("act-now"), true);
        assert_eq!(me.peak_tier, Some(16));
    }

    #[test]
    fn empty_seasonal_info() {
        let empty: Mmr = serde_json::from_str(
            r#"{ "QueueSkills": { "competitive": { "SeasonalInfoBySeasonID": null } } }"#,
        )
        .unwrap();
        assert_eq!(rank_info(&empty, Some("act-now"), false).tier, 0);
    }
}
