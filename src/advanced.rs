//! Tes stats avancées, manche par manche : premiers kills, KAST, clutchs,
//! multi-kills, spikes, armes et économie. Calculées seulement pour toi :
//! les autres joueurs de la partie ne servent qu'à savoir qui est en vie.

use crate::riot::models::{FinishingDamage, KillEvent, MatchDetails};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Ta mort est « échangée » si un coéquipier tue ton tueur dans ce délai.
const TRADE_WINDOW_MS: u64 = 5_000;
/// Modes à manches avec spike, où ces stats ont un sens.
const SPIKE_QUEUES: [&str; 5] = ["competitive", "unrated", "swiftplay", "spikerush", "premier"];
/// Modes avec l'économie normale (manches pistolet 1 et 13, achats libres).
const STANDARD_ECONOMY: [&str; 3] = ["competitive", "unrated", "premier"];
/// Premières manches de chaque mi-temps (numérotées à partir de 1), en économie normale.
const PISTOL_ROUNDS: [u32; 2] = [1, 13];

/// Clés des kills qui ne viennent pas d'une arme.
pub const ABILITY: &str = "ability";
pub const MELEE: &str = "melee";
pub const SPIKE: &str = "bomb";
pub const OTHER: &str = "other";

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
    /// Manches pistolet (économie normale seulement).
    pub pistol_rounds: u32,
    pub pistol_won: u32,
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
        self.pistol_rounds += o.pistol_rounds;
        self.pistol_won += o.pistol_won;
    }

    /// KAST en %.
    pub fn kast_percent(&self) -> Option<f32> {
        (self.rounds > 0).then(|| self.kast_rounds as f32 * 100.0 / self.rounds as f32)
    }
}

/// Une arme (ou capacité, couteau, spike) dans une ou plusieurs de tes parties.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeaponLine {
    /// UUID de l'arme en minuscules, ou [`ABILITY`], [`MELEE`], [`SPIKE`], [`OTHER`].
    /// Vide : manches sans arme principale.
    pub id: String,
    /// Tes kills avec.
    pub kills: u32,
    /// Manches où c'était ton arme principale.
    pub rounds: u32,
    /// Tes tirs touchés pendant ces manches.
    pub headshots: u32,
    pub bodyshots: u32,
    pub legshots: u32,
    /// Manches achetées avec (économie normale, hors manches pistolet), et gagnées.
    pub buy_rounds: u32,
    pub buy_won: u32,
}

impl WeaponLine {
    pub fn add(&mut self, o: &WeaponLine) {
        self.kills += o.kills;
        self.rounds += o.rounds;
        self.headshots += o.headshots;
        self.bodyshots += o.bodyshots;
        self.legshots += o.legshots;
        self.buy_rounds += o.buy_rounds;
        self.buy_won += o.buy_won;
    }

    pub fn headshot_percent(&self) -> Option<f32> {
        let shots = self.headshots + self.bodyshots + self.legshots;
        (shots > 0).then(|| self.headshots as f32 * 100.0 / shots as f32)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Attack,
    Defense,
}

/// Comment la manche s'est terminée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundEnd {
    Elimination,
    Detonated,
    Defused,
    Time,
    Surrender,
    Other,
}

/// Une manche, de ton point de vue.
#[derive(Debug, Clone, PartialEq)]
pub struct RoundLine {
    /// À partir de 1.
    pub number: u32,
    pub won: bool,
    /// Inconnu si le serveur ne donne pas le rôle de l'équipe gagnante.
    pub side: Option<Side>,
    pub end: RoundEnd,
    /// Ce avec quoi tu as tué, un élément par kill (voir [`WeaponLine::id`]).
    pub kills: Vec<String>,
    /// Ce qui t'a tué, si tu es mort.
    pub killed_by: Option<String>,
    pub assists: u32,
    pub damage: u32,
    pub headshots: u32,
    pub bodyshots: u32,
    pub legshots: u32,
    pub first_kill: bool,
    pub first_death: bool,
    pub kast: bool,
    /// Adversaires en vie quand tu es resté seul de ton équipe.
    pub clutch: Option<u32>,
    pub planted: bool,
    pub defused: bool,
    pub loadout: u32,
    pub spent: u32,
    /// Arme principale au début de la manche (vide : aucune).
    pub weapon: String,
    /// Manche pistolet (économie normale seulement).
    pub pistol: bool,
}

impl RoundLine {
    pub fn died(&self) -> bool {
        self.killed_by.is_some()
    }
}

/// Tes manches d'une partie.
#[derive(Debug, Clone, PartialEq)]
pub struct Breakdown {
    pub rounds: Vec<RoundLine>,
    /// Économie normale : les stats d'achat ont un sens.
    pub standard_economy: bool,
}

/// Ce qui a fait le kill, en clé stable.
fn kill_key(fd: Option<&FinishingDamage>) -> String {
    let Some(fd) = fd else {
        return OTHER.to_string();
    };
    match fd.damage_type.as_str() {
        "Weapon" if !fd.damage_item.is_empty() => fd.damage_item.to_lowercase(),
        "Ability" => ABILITY.to_string(),
        "Melee" => MELEE.to_string(),
        "Bomb" => SPIKE.to_string(),
        _ => OTHER.to_string(),
    }
}

fn round_end(code: &str, text: &str) -> RoundEnd {
    match (code, text) {
        ("Elimination", _) | (_, "Eliminated") => RoundEnd::Elimination,
        ("Detonate", _) | (_, "Bomb detonated") => RoundEnd::Detonated,
        ("Defuse", _) | (_, "Bomb defused") => RoundEnd::Defused,
        ("Surrendered", _) | (_, "Surrendered") => RoundEnd::Surrender,
        (_, "Round timer expired") => RoundEnd::Time,
        _ => RoundEnd::Other,
    }
}

/// Tes manches dans cette partie, si le mode s'y prête.
pub fn breakdown(md: &MatchDetails, me: &str) -> Option<Breakdown> {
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
    let standard_economy = !custom && STANDARD_ECONOMY.contains(&info.queue_id.as_str());
    let mut out = Vec::with_capacity(rounds.len());

    for (i, round) in rounds.iter().enumerate() {
        let mut kills: Vec<&KillEvent> = round
            .player_stats
            .iter()
            .flatten()
            .flat_map(|ps| ps.kills.iter().flatten())
            .collect();
        kills.sort_by_key(|k| k.round_time);
        let mine = round.player_stats.iter().flatten().find(|ps| ps.subject == me);
        let won = round.winning_team == my_team;

        let my_kills: Vec<&&KillEvent> = kills.iter().filter(|k| k.killer == me).collect();
        let death = kills.iter().find(|k| k.victim == me);
        let assists = kills
            .iter()
            .filter(|k| k.assistants.iter().flatten().any(|a| a == me))
            .count() as u32;
        let traded = death.is_some_and(|d| {
            kills.iter().any(|k| {
                k.victim == d.killer
                    && k.round_time >= d.round_time
                    && k.round_time <= d.round_time + TRADE_WINDOW_MS
                    && team_of.get(k.killer.as_str()) == Some(&my_team)
            })
        });

        // Clutch : à un moment, tu es le dernier en vie de ton équipe.
        let mut alive: HashSet<&str> = team_of.keys().copied().collect();
        let mut clutch = None;
        for k in &kills {
            alive.remove(k.victim.as_str());
            let mates = alive
                .iter()
                .filter(|p| **p != me && team_of[*p] == my_team)
                .count();
            let enemies = alive.iter().filter(|p| team_of[*p] != my_team).count() as u32;
            if alive.contains(me) && mates == 0 && enemies > 0 {
                clutch = Some(enemies);
                break;
            }
        }

        let hits = mine.and_then(|m| m.damage.as_deref()).unwrap_or_default();
        let economy = mine.and_then(|m| m.economy.as_ref());
        // Le serveur donne le rôle des gagnants : on en déduit le tien.
        let side = round.winning_team_role.as_deref().and_then(|role| {
            let winners = match role {
                "Attacker" => Side::Attack,
                "Defender" => Side::Defense,
                _ => return None,
            };
            Some(match (won, winners) {
                (true, s) => s,
                (false, Side::Attack) => Side::Defense,
                (false, Side::Defense) => Side::Attack,
            })
        });
        // `roundNum` manque parfois : la position dans la liste fait alors foi.
        let number = if round.round_num > 0 || i == 0 { round.round_num } else { i as u32 } + 1;
        out.push(RoundLine {
            number,
            won,
            side,
            end: round_end(&round.round_result_code, &round.round_result),
            kills: my_kills
                .iter()
                .map(|k| kill_key(k.finishing_damage.as_ref()))
                .collect(),
            killed_by: death.map(|d| kill_key(d.finishing_damage.as_ref())),
            assists,
            damage: hits.iter().map(|h| h.damage.max(0.0)).sum::<f64>().round() as u32,
            headshots: hits.iter().map(|h| h.headshots).sum(),
            bodyshots: hits.iter().map(|h| h.bodyshots).sum(),
            legshots: hits.iter().map(|h| h.legshots).sum(),
            first_kill: kills.first().is_some_and(|k| k.killer == me),
            first_death: kills.first().is_some_and(|k| k.victim == me),
            kast: !my_kills.is_empty() || assists > 0 || death.is_none() || traded,
            clutch,
            planted: round.bomb_planter.as_deref() == Some(me),
            defused: round.bomb_defuser.as_deref() == Some(me),
            loadout: economy.map_or(0, |e| e.loadout_value),
            spent: economy.map_or(0, |e| e.spent),
            weapon: economy.map(|e| e.weapon.to_lowercase()).unwrap_or_default(),
            pistol: standard_economy && PISTOL_ROUNDS.contains(&number),
        });
    }
    Some(Breakdown {
        rounds: out,
        standard_economy,
    })
}

/// Le total de tes manches.
pub fn advanced_line(b: &Breakdown) -> AdvancedLine {
    let mut out = AdvancedLine::default();
    for r in &b.rounds {
        out.rounds += 1;
        out.first_kills += u32::from(r.first_kill);
        out.first_deaths += u32::from(r.first_death);
        out.kast_rounds += u32::from(r.kast);
        match r.kills.len() {
            3 => out.triple_kills += 1,
            4 => out.quadra_kills += 1,
            n if n >= 5 => out.aces += 1,
            _ => {}
        }
        if r.clutch.is_some() {
            out.clutches += 1;
            out.clutches_won += u32::from(r.won);
        }
        out.plants += u32::from(r.planted);
        out.defuses += u32::from(r.defused);
        if r.pistol {
            out.pistol_rounds += 1;
            out.pistol_won += u32::from(r.won);
        }
    }
    out
}

/// Tes stats par arme dans la partie, triées par clé.
pub fn weapon_lines(b: &Breakdown) -> Vec<WeaponLine> {
    let mut by_id: BTreeMap<String, WeaponLine> = BTreeMap::new();
    for r in &b.rounds {
        for k in &r.kills {
            by_id.entry(k.clone()).or_default().kills += 1;
        }
        let held = by_id.entry(r.weapon.clone()).or_default();
        held.rounds += 1;
        held.headshots += r.headshots;
        held.bodyshots += r.bodyshots;
        held.legshots += r.legshots;
        if b.standard_economy && !r.pistol {
            held.buy_rounds += 1;
            held.buy_won += u32::from(r.won);
        }
    }
    by_id
        .into_iter()
        .map(|(id, mut line)| {
            line.id = id;
            line
        })
        .collect()
}

/// Ajoute les lignes `from` à `into`, arme par arme.
pub fn merge_weapons<'a>(
    into: &mut BTreeMap<String, WeaponLine>,
    from: impl IntoIterator<Item = &'a WeaponLine>,
) {
    for w in from {
        let line = into.entry(w.id.clone()).or_insert_with(|| WeaponLine {
            id: w.id.clone(),
            ..WeaponLine::default()
        });
        line.add(w);
    }
}

#[cfg(test)]
mod tests;
