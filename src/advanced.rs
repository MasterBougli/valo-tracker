//! Tes stats avancées, manche par manche : premiers kills, KAST, clutchs,
//! multi-kills, spikes posées et désamorcées. Calculées seulement pour toi.

use crate::riot::models::{KillEvent, MatchDetails};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Ta mort est « échangée » si un coéquipier tue ton tueur dans ce délai.
const TRADE_WINDOW_MS: u64 = 5_000;
/// Modes à manches avec spike, où ces stats ont un sens.
const SPIKE_QUEUES: [&str; 5] = ["competitive", "unrated", "swiftplay", "spikerush", "premier"];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AdvancedLine {
    pub rounds: u32,
    /// Premier kill de la manche.
    pub first_kills: u32,
    /// Premier mort de la manche.
    pub first_deaths: u32,
    /// Manches avec un kill, une assist, en vie à la fin ou mort échangée.
    pub kast_rounds: u32,
    pub triple_kills: u32,
    pub quadra_kills: u32,
    pub aces: u32,
    /// Manches où tu t'es retrouvé seul en vie face à au moins un adversaire.
    pub clutches: u32,
    pub clutches_won: u32,
    pub plants: u32,
    pub defuses: u32,
}

impl AdvancedLine {
    pub fn add(&mut self, o: &AdvancedLine) {
        self.rounds += o.rounds;
        self.first_kills += o.first_kills;
        self.first_deaths += o.first_deaths;
        self.kast_rounds += o.kast_rounds;
        self.triple_kills += o.triple_kills;
        self.quadra_kills += o.quadra_kills;
        self.aces += o.aces;
        self.clutches += o.clutches;
        self.clutches_won += o.clutches_won;
        self.plants += o.plants;
        self.defuses += o.defuses;
    }

    /// KAST en %.
    pub fn kast_percent(&self) -> Option<f32> {
        (self.rounds > 0).then(|| self.kast_rounds as f32 * 100.0 / self.rounds as f32)
    }
}

/// Tes stats avancées dans cette partie, si le mode s'y prête.
pub fn advanced_line(md: &MatchDetails, me: &str) -> Option<AdvancedLine> {
    let info = md.match_info.as_ref()?;
    let custom = info.provisioning_flow == "CustomGame";
    if !custom && !SPIKE_QUEUES.contains(&info.queue_id.as_str()) {
        return None;
    }
    if md.teams.as_ref().is_none_or(|t| t.len() != 2) {
        return None;
    }
    let rounds = md.round_results.as_deref().filter(|r| !r.is_empty())?;
    let team_of: HashMap<&str, &str> = md
        .players
        .iter()
        .map(|p| (p.subject.as_str(), p.team_id.as_str()))
        .collect();
    let my_team = *team_of.get(me)?;
    let mut out = AdvancedLine::default();

    for round in rounds {
        let mut kills: Vec<&KillEvent> = round
            .player_stats
            .iter()
            .flatten()
            .flat_map(|ps| ps.kills.iter().flatten())
            .collect();
        kills.sort_by_key(|k| k.round_time);
        out.rounds += 1;

        if let Some(first) = kills.first() {
            if first.killer == me {
                out.first_kills += 1;
            } else if first.victim == me {
                out.first_deaths += 1;
            }
        }
        let my_kills = kills.iter().filter(|k| k.killer == me).count();
        match my_kills {
            3 => out.triple_kills += 1,
            4 => out.quadra_kills += 1,
            n if n >= 5 => out.aces += 1,
            _ => {}
        }

        let assisted = kills
            .iter()
            .any(|k| k.assistants.iter().flatten().any(|a| a == me));
        let death = kills.iter().find(|k| k.victim == me);
        let traded = death.is_some_and(|d| {
            kills.iter().any(|k| {
                k.victim == d.killer
                    && k.round_time >= d.round_time
                    && k.round_time <= d.round_time + TRADE_WINDOW_MS
                    && team_of.get(k.killer.as_str()) == Some(&my_team)
            })
        });
        if my_kills > 0 || assisted || death.is_none() || traded {
            out.kast_rounds += 1;
        }

        // Clutch : à un moment, tu es le dernier en vie de ton équipe.
        let mut alive: HashSet<&str> = team_of.keys().copied().collect();
        let mut clutch = false;
        for k in &kills {
            alive.remove(k.victim.as_str());
            let mates = alive
                .iter()
                .filter(|p| **p != me && team_of[*p] == my_team)
                .count();
            let enemies = alive.iter().filter(|p| team_of[*p] != my_team).count();
            if alive.contains(me) && mates == 0 && enemies > 0 {
                clutch = true;
                break;
            }
        }
        if clutch {
            out.clutches += 1;
            if round.winning_team == my_team {
                out.clutches_won += 1;
            }
        }

        if round.bomb_planter.as_deref() == Some(me) {
            out.plants += 1;
        }
        if round.bomb_defuser.as_deref() == Some(me) {
            out.defuses += 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deux manches en 2 contre 2 (moi + m contre e1 + e2).
    /// Manche 1 : je fais le premier kill, m meurt, je gagne le 1 contre 1 et je pose.
    /// Manche 2 : je meurs en premier, m tue mon tueur 2 s après (échange), on perd.
    const MATCH: &str = r#"{
        "matchInfo": { "queueID": "competitive", "provisioningFlowID": "Matchmaking" },
        "teams": [ { "teamId": "Blue", "won": true }, { "teamId": "Red", "won": false } ],
        "players": [
            { "subject": "me", "teamId": "Blue" }, { "subject": "m", "teamId": "Blue" },
            { "subject": "e1", "teamId": "Red" }, { "subject": "e2", "teamId": "Red" }
        ],
        "roundResults": [
            { "winningTeam": "Blue", "bombPlanter": "me", "playerStats": [
                { "subject": "me", "kills": [
                    { "killer": "me", "victim": "e1", "roundTime": 10000, "assistants": [] },
                    { "killer": "me", "victim": "e2", "roundTime": 40000, "assistants": [] } ] },
                { "subject": "e2", "kills": [
                    { "killer": "e2", "victim": "m", "roundTime": 20000, "assistants": ["e1"] } ] }
            ] },
            { "winningTeam": "Red", "playerStats": [
                { "subject": "e1", "kills": [
                    { "killer": "e1", "victim": "me", "roundTime": 5000, "assistants": null } ] },
                { "subject": "m", "kills": [
                    { "killer": "m", "victim": "e1", "roundTime": 7000 } ] },
                { "subject": "e2", "kills": [
                    { "killer": "e2", "victim": "m", "roundTime": 30000 } ] }
            ] }
        ]
    }"#;

    #[test]
    fn round_by_round_stats() {
        let md: MatchDetails = serde_json::from_str(MATCH).unwrap();
        let a = advanced_line(&md, "me").unwrap();
        assert_eq!(a.rounds, 2);
        assert_eq!((a.first_kills, a.first_deaths), (1, 1));
        assert_eq!(a.kast_rounds, 2, "manche 1 : kills ; manche 2 : mort échangée");
        assert_eq!((a.clutches, a.clutches_won), (1, 1));
        assert_eq!((a.plants, a.defuses), (1, 0));
        assert_eq!(a.kast_percent(), Some(100.0));
    }

    #[test]
    fn late_trade_does_not_count() {
        let json = MATCH.replace(r#""roundTime": 7000"#, r#""roundTime": 12000"#);
        let md: MatchDetails = serde_json::from_str(&json).unwrap();
        assert_eq!(advanced_line(&md, "me").unwrap().kast_rounds, 1);
    }

    #[test]
    fn other_modes_are_skipped() {
        let json = MATCH.replace(r#""queueID": "competitive""#, r#""queueID": "deathmatch""#);
        let md: MatchDetails = serde_json::from_str(&json).unwrap();
        assert_eq!(advanced_line(&md, "me"), None);
        let md: MatchDetails = serde_json::from_str(MATCH).unwrap();
        assert_eq!(advanced_line(&md, "absent"), None);
    }
}
