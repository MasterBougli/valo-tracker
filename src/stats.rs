//! Calculs : KDA et %HS sur les dernières parties, rang de l'acte en cours.

use crate::riot::models::{MatchDetails, Mmr};
use std::collections::HashMap;

/// Ligne d'un joueur dans une partie terminée.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MatchLine {
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub headshots: u32,
    pub bodyshots: u32,
    pub legshots: u32,
}

/// Une ligne par joueur de la partie (clé : PUUID).
pub fn summarize(md: &MatchDetails) -> HashMap<String, MatchLine> {
    let mut out: HashMap<String, MatchLine> = HashMap::new();
    for p in &md.players {
        let line = out.entry(p.subject.clone()).or_default();
        if let Some(s) = &p.stats {
            line.kills = s.kills;
            line.deaths = s.deaths;
            line.assists = s.assists;
        }
    }
    for round in md.round_results.iter().flatten() {
        for ps in round.player_stats.iter().flatten() {
            let line = out.entry(ps.subject.clone()).or_default();
            for d in ps.damage.iter().flatten() {
                line.headshots += d.headshots;
                line.bodyshots += d.bodyshots;
                line.legshots += d.legshots;
            }
        }
    }
    out
}

/// Cumul sur plusieurs parties.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Aggregate {
    pub matches: u32,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub headshots: u32,
    pub bodyshots: u32,
    pub legshots: u32,
}

impl Aggregate {
    pub fn add(&mut self, l: &MatchLine) {
        self.matches += 1;
        self.kills += l.kills;
        self.deaths += l.deaths;
        self.assists += l.assists;
        self.headshots += l.headshots;
        self.bodyshots += l.bodyshots;
        self.legshots += l.legshots;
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rank {
    /// 0-2 : non classé ; 3 : Fer 1 ; … ; 27 : Radiant.
    pub tier: u32,
    pub ranked_rating: i64,
}

/// Rang de l'acte en cours. Sans acte connu, on prend la dernière partie classée.
pub fn current_rank(mmr: &Mmr, active_act: Option<&str>) -> Rank {
    let unranked = Rank {
        tier: 0,
        ranked_rating: 0,
    };
    match active_act {
        Some(act) => mmr
            .queue_skills
            .get("competitive")
            .and_then(|q| q.seasonal_info.as_ref())
            .and_then(|seasons| seasons.get(act))
            .map(|s| Rank {
                tier: s.competitive_tier,
                ranked_rating: s.ranked_rating,
            })
            .unwrap_or(unranked),
        None => mmr
            .latest_competitive_update
            .as_ref()
            .map(|u| Rank {
                tier: u.tier_after_update,
                ranked_rating: u.ranked_rating_after_update,
            })
            .unwrap_or(unranked),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MATCH: &str = r#"{
        "matchInfo": { "queueID": "competitive" },
        "players": [
            { "subject": "me", "gameName": "x", "tagLine": "y",
              "stats": { "score": 4000, "roundsPlayed": 20, "kills": 20, "deaths": 15, "assists": 6 } },
            { "subject": "other",
              "stats": { "kills": 10, "deaths": 0, "assists": 2 } }
        ],
        "roundResults": [
            { "roundNum": 0, "playerStats": [
                { "subject": "me", "damage": [
                    { "receiver": "e1", "damage": 150, "legshots": 0, "bodyshots": 1, "headshots": 1 },
                    { "receiver": "e2", "damage": 40, "legshots": 1, "bodyshots": 1, "headshots": 0 }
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
        assert_eq!((me.headshots, me.bodyshots, me.legshots), (3, 2, 1));
        assert_eq!(s["other"].headshots, 0);
    }

    #[test]
    fn aggregate_math() {
        let mut agg = Aggregate::default();
        assert_eq!(agg.average_kda(), None);
        assert_eq!(agg.headshot_percent(), None);
        agg.add(&MatchLine { kills: 20, deaths: 10, assists: 4, headshots: 1, bodyshots: 3, legshots: 0 });
        agg.add(&MatchLine { kills: 10, deaths: 10, assists: 6, headshots: 1, bodyshots: 3, legshots: 0 });
        assert_eq!(agg.average_kda(), Some((15.0, 10.0, 5.0)));
        assert_eq!(agg.kd(), Some(1.5));
        assert_eq!(agg.headshot_percent(), Some(25.0));
    }

    #[test]
    fn kd_with_no_deaths() {
        let mut agg = Aggregate::default();
        agg.add(&MatchLine { kills: 7, ..Default::default() });
        assert_eq!(agg.kd(), Some(7.0));
    }

    #[test]
    fn rank_from_active_act_or_latest() {
        let mmr: Mmr = serde_json::from_str(
            r#"{
                "QueueSkills": { "competitive": { "SeasonalInfoBySeasonID": {
                    "act-now": { "SeasonID": "act-now", "CompetitiveTier": 14, "RankedRating": 52 },
                    "act-old": { "SeasonID": "act-old", "CompetitiveTier": 9, "RankedRating": 10 }
                } } },
                "LatestCompetitiveUpdate": { "TierAfterUpdate": 13, "RankedRatingAfterUpdate": 80 }
            }"#,
        )
        .unwrap();
        assert_eq!(current_rank(&mmr, Some("act-now")), Rank { tier: 14, ranked_rating: 52 });
        assert_eq!(current_rank(&mmr, Some("act-new")).tier, 0);
        assert_eq!(current_rank(&mmr, None), Rank { tier: 13, ranked_rating: 80 });

        let empty: Mmr = serde_json::from_str(r#"{ "QueueSkills": { "competitive": { "SeasonalInfoBySeasonID": null } } }"#).unwrap();
        assert_eq!(current_rank(&empty, Some("act-now")).tier, 0);
    }
}
