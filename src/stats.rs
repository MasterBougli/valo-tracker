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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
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
mod tests;
