//! Tes comptes : les comptes Riot vus sur ce PC, avec leur rang, leur niveau
//! et leurs sanctions.
//!
//! Confidentialité :
//! - un compte n'entre dans la liste que s'il a joué sur ce PC (dossier de
//!   réglages du jeu) ou s'y est connecté avec le tracker ouvert, jamais en
//!   tapant un pseudo ;
//! - le niveau et les sanctions ne sont lus que pour le compte connecté (le jeu
//!   ne les donne à personne d'autre). Pour les autres comptes, seulement ce que
//!   tout le monde voit : pseudo et rang, comme pour un joueur d'une partie ;
//! - tout reste dans `comptes.json`, sur ce PC. Aucun mot de passe ni session
//!   du Riot Client n'est lu.

use crate::history;
use crate::riot::models::PenaltiesResponse;
use crate::stats::Rank;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const FILE_VERSION: u32 = 1;
const FILE_NAME: &str = "comptes.json";

/// Quelles files une restriction bloque.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QueueScope {
    /// Tous les modes, non classé compris.
    All,
    /// Le classé, mais pas le non classé.
    Competitive,
    /// Quelques modes seulement.
    Some(u32),
}

/// Ce que fait une sanction, d'après l'effet rempli dans la réponse du jeu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PenaltyKind {
    /// Simple avertissement ; son type tel que le jeu le donne.
    Warning(String),
    QueueRestriction(QueueScope),
    /// Attente imposée avant de relancer une partie.
    QueueDelay,
    RankedRatingPenalty,
    GameBan,
    /// Restriction posée par Riot (chat écrit, vocal…) ; son type s'il est donné.
    RiotRestriction(String),
    PremierRestriction,
    RankReset,
    XpMultiplier,
    /// Effet que le tracker ne connaît pas encore (son nom dans la réponse).
    Other(String),
}

impl PenaltyKind {
    /// Du plus grave au moins grave, pour choisir ce qui s'affiche en premier.
    fn severity(&self) -> u8 {
        match self {
            PenaltyKind::GameBan => 0,
            PenaltyKind::QueueRestriction(QueueScope::All) => 1,
            PenaltyKind::QueueRestriction(_) => 2,
            PenaltyKind::PremierRestriction => 3,
            PenaltyKind::RiotRestriction(_) => 4,
            PenaltyKind::QueueDelay => 5,
            PenaltyKind::RankedRatingPenalty => 6,
            PenaltyKind::RankReset => 7,
            PenaltyKind::XpMultiplier => 8,
            PenaltyKind::Other(_) => 9,
            PenaltyKind::Warning(_) => 10,
        }
    }

    /// Un avertissement ne bloque rien.
    pub fn is_warning(&self) -> bool {
        matches!(self, PenaltyKind::Warning(_))
    }

    pub fn label(&self) -> String {
        match self {
            PenaltyKind::Warning(_) => t!("Avertissement", "Warning").to_string(),
            PenaltyKind::QueueRestriction(QueueScope::All) => {
                t!("Files bloquées (tous les modes)", "Queues blocked (all modes)").to_string()
            }
            PenaltyKind::QueueRestriction(QueueScope::Competitive) => {
                t!("Classé bloqué", "Competitive blocked").to_string()
            }
            PenaltyKind::QueueRestriction(QueueScope::Some(n)) => {
                tf!("Files bloquées ({n} modes)", "Queues blocked ({n} modes)")
            }
            PenaltyKind::QueueDelay => t!("Attente avant de relancer", "Queue delay").to_string(),
            PenaltyKind::RankedRatingPenalty => t!("Pénalité de RR", "RR penalty").to_string(),
            PenaltyKind::GameBan => t!("Ban du jeu", "Game ban").to_string(),
            PenaltyKind::RiotRestriction(_) => {
                t!("Restriction de communication", "Communication restriction").to_string()
            }
            PenaltyKind::PremierRestriction => t!("Premier bloqué", "Premier blocked").to_string(),
            PenaltyKind::RankReset => t!("Rang réinitialisé", "Rank reset").to_string(),
            PenaltyKind::XpMultiplier => t!("XP réduite", "Reduced XP").to_string(),
            PenaltyKind::Other(_) => t!("Autre sanction", "Other penalty").to_string(),
        }
    }

    /// Version courte, pour une cellule de tableau.
    pub fn short_label(&self) -> String {
        match self {
            PenaltyKind::QueueRestriction(QueueScope::All) => t!("Files bloquées", "Queues blocked").to_string(),
            other => other.label(),
        }
    }

    /// Le type brut donné par le jeu, en clair (« text chat banned ranked ban »).
    pub fn detail(&self) -> Option<String> {
        let raw = match self {
            PenaltyKind::Warning(kind) | PenaltyKind::RiotRestriction(kind) => kind.as_str(),
            PenaltyKind::Other(effect) => effect.strip_suffix("Effect").unwrap_or(effect),
            _ => return None,
        };
        let text = raw.replace('_', " ").to_lowercase();
        (!text.is_empty()).then_some(text)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Penalty {
    pub kind: PenaltyKind,
    /// Fin de la sanction (millisecondes depuis 1970), si le jeu en donne une.
    #[serde(default)]
    pub expiry_millis: Option<u64>,
    /// Début de la partie qui l'a déclenchée.
    #[serde(default)]
    pub issued_millis: Option<u64>,
    /// Motif donné par le jeu (« comms »…).
    #[serde(default)]
    pub reason: Option<String>,
}

impl Penalty {
    /// Sans date de fin, elle est considérée comme toujours en cours.
    pub fn is_active(&self, now_millis: u64) -> bool {
        self.expiry_millis.is_none_or(|e| e > now_millis)
    }
}

/// Le motif d'une sanction, en clair.
pub fn reason_label(reason: &str) -> String {
    match reason {
        "comms" => t!("communication (chat écrit ou vocal)", "communication (text or voice chat)").to_string(),
        "afk" => t!("absence en partie (AFK)", "being AFK").to_string(),
        "queue_dodge" | "dodge" => t!("parties quittées avant le début", "queue dodging").to_string(),
        "cheating" => t!("triche", "cheating").to_string(),
        other => other.replace('_', " "),
    }
}

/// Les sanctions d'une réponse du jeu : une par effet rempli, sans doublon,
/// de la plus grave à la moins grave.
pub fn penalties_from(resp: &PenaltiesResponse) -> Vec<Penalty> {
    let reason_of = |infraction: Option<&str>| {
        let id = infraction?;
        resp.infractions
            .iter()
            .flatten()
            .find(|i| i.id == id)
            .map(|i| i.rating_name.clone())
            .filter(|r| !r.is_empty())
    };
    let mut list: Vec<Penalty> = Vec::new();
    for p in resp.penalties.iter().flatten() {
        let expiry_millis = p.expiry.as_deref().and_then(parse_iso_millis);
        let mut effects: Vec<(&String, &serde_json::Value)> = p
            .rest
            .iter()
            .filter(|(key, value)| key.ends_with("Effect") && !value.is_null())
            .collect();
        effects.sort_by_key(|(key, _)| key.as_str());
        for (key, value) in effects {
            let penalty = Penalty {
                kind: kind_of(key, value),
                expiry_millis,
                issued_millis: p.issued_millis.and_then(|m| u64::try_from(m).ok()).filter(|m| *m > 0),
                reason: reason_of(p.infraction_id.as_deref()),
            };
            // Le jeu renvoie souvent la même sanction deux fois, à quelques millisecondes près.
            let duplicate = list.iter().any(|other| {
                other.kind == penalty.kind
                    && other.reason == penalty.reason
                    && same_minute(other.expiry_millis, penalty.expiry_millis)
            });
            if !duplicate {
                list.push(penalty);
            }
        }
    }
    list.sort_by_key(|p| (p.kind.severity(), std::cmp::Reverse(p.expiry_millis)));
    list
}

fn same_minute(a: Option<u64>, b: Option<u64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a / 60_000 == b / 60_000,
        (None, None) => true,
        _ => false,
    }
}

fn kind_of(effect: &str, value: &serde_json::Value) -> PenaltyKind {
    let text = |field: &str| value.get(field).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    match effect {
        "WarningEffect" => PenaltyKind::Warning(text("WarningType")),
        "QueueRestrictionEffect" => {
            let queues: Vec<&str> = value
                .get("QueueIDs")
                .and_then(|v| v.as_array())
                .map(|list| list.iter().filter_map(|q| q.as_str()).collect())
                .unwrap_or_default();
            let has = |queue: &str| queues.contains(&queue);
            PenaltyKind::QueueRestriction(if queues.is_empty() || (has("competitive") && has("unrated")) {
                QueueScope::All
            } else if has("competitive") {
                QueueScope::Competitive
            } else {
                QueueScope::Some(queues.len() as u32)
            })
        }
        "QueueDelayEffect" => PenaltyKind::QueueDelay,
        "RankedRatingPenaltyEffect" => PenaltyKind::RankedRatingPenalty,
        "GameBanEffect" => PenaltyKind::GameBan,
        "RiotRestrictionEffect" => PenaltyKind::RiotRestriction(text("RestrictionType")),
        "PremierRestrictionEffect" => PenaltyKind::PremierRestriction,
        "ResetRankEffect" => PenaltyKind::RankReset,
        "XPMultiplierEffect" => PenaltyKind::XpMultiplier,
        other => PenaltyKind::Other(other.to_string()),
    }
}

/// `2026-12-24T21:51:46.591Z` → millisecondes depuis 1970 (UTC).
pub fn parse_iso_millis(s: &str) -> Option<u64> {
    let (date, time) = s.trim().trim_end_matches('Z').split_once('T')?;
    let mut d = date.split('-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (d.next()??, d.next()??, d.next()??);
    let (clock, fraction) = time.split_once('.').unwrap_or((time, ""));
    let mut t = clock.split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (t.next()??, t.next()??, t.next()??);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    // Jours depuis 1970 (calendrier grégorien).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let millis: i64 = format!("{fraction:0<3}").get(..3)?.parse().ok()?;
    let total = ((days * 24 + hour) * 60 + minute) * 60 + second;
    u64::try_from(total * 1000 + millis).ok()
}

/// Un de tes comptes, tel qu'il est gardé sur le disque.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Account {
    pub puuid: String,
    /// Région des serveurs du compte (« eu », « na »…).
    pub shard: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub rank: Option<Rank>,
    #[serde(default)]
    pub rank_at: Option<u64>,
    #[serde(default)]
    pub level: Option<u32>,
    #[serde(default)]
    pub penalties: Vec<Penalty>,
    /// Dernière lecture du niveau et des sanctions (le compte était connecté).
    #[serde(default)]
    pub seen_at: Option<u64>,
    /// Dernière fois que le jeu a tourné avec ce compte sur ce PC.
    #[serde(default)]
    pub last_played: Option<u64>,
    /// Retiré de la liste par l'utilisateur : on ne garde que son identifiant,
    /// pour ne pas le rajouter à la prochaine lecture des dossiers du jeu.
    #[serde(default)]
    pub removed: bool,
}

impl Account {
    /// Les sanctions encore en cours, de la plus grave à la moins grave.
    pub fn active_penalties(&self, now_millis: u64) -> Vec<&Penalty> {
        self.penalties.iter().filter(|p| p.is_active(now_millis)).collect()
    }
}

/// Un compte trouvé dans les dossiers de réglages du jeu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalAccount {
    pub puuid: String,
    pub shard: String,
    pub last_played: Option<u64>,
}

/// Nom d'un dossier de réglages du jeu : `{puuid}-{région}`.
pub fn parse_config_dir(name: &str) -> Option<(String, String)> {
    let (puuid, shard) = (name.get(..36)?, name.get(36..)?.strip_prefix('-')?);
    let well_formed = puuid.chars().enumerate().all(|(i, c)| match i {
        8 | 13 | 18 | 23 => c == '-',
        _ => c.is_ascii_hexdigit() && !c.is_ascii_uppercase(),
    });
    let shard_ok = !shard.is_empty() && shard.len() <= 8 && shard.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    (well_formed && shard_ok).then(|| (puuid.to_string(), shard.to_string()))
}

/// Les comptes qui ont joué sur ce PC : le jeu garde un dossier de réglages
/// par compte. Seuls les noms et les dates des dossiers sont lus.
pub fn local_accounts() -> Vec<LocalAccount> {
    let Some(root) = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(r"VALORANT\Saved\Config")) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let (puuid, shard) = parse_config_dir(e.file_name().to_str()?)?;
            Some(LocalAccount {
                puuid,
                shard,
                last_played: last_write(&e.path()),
            })
        })
        .collect()
}

/// Date du fichier le plus récent du dossier (réglages enregistrés par le jeu).
fn last_write(dir: &Path) -> Option<u64> {
    let millis = |path: &Path| {
        let modified = std::fs::metadata(path).ok()?.modified().ok()?;
        Some(modified.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64)
    };
    let inner = dir.join("Windows");
    let files = std::fs::read_dir(&inner)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| millis(&e.path()));
    files.chain(millis(dir)).chain(millis(&inner)).max()
}

/// Ajoute les comptes trouvés sur le PC et met à jour leur date. Un compte
/// retiré le reste. `true` si la liste a changé.
pub fn merge_local(accounts: &mut Vec<Account>, found: &[LocalAccount]) -> bool {
    let mut changed = false;
    for local in found {
        match accounts.iter_mut().find(|a| a.puuid == local.puuid) {
            Some(account) => {
                if !account.removed && local.last_played > account.last_played {
                    account.last_played = local.last_played;
                    changed = true;
                }
            }
            None => {
                accounts.push(Account {
                    puuid: local.puuid.clone(),
                    shard: local.shard.clone(),
                    last_played: local.last_played,
                    ..Account::default()
                });
                changed = true;
            }
        }
    }
    changed
}

/// Le compte connecté : ajouté s'il manque, et remis dans la liste s'il en
/// avait été retiré (s'y connecter montre qu'il est bien à toi).
pub fn connect<'a>(accounts: &'a mut Vec<Account>, puuid: &str, shard: &str) -> &'a mut Account {
    let index = match accounts.iter().position(|a| a.puuid == puuid) {
        Some(i) => i,
        None => {
            accounts.push(Account {
                puuid: puuid.to_string(),
                ..Account::default()
            });
            accounts.len() - 1
        }
    };
    let account = &mut accounts[index];
    account.shard = shard.to_string();
    account.removed = false;
    account
}

/// Retire un compte de la liste : ses données sont effacées, seul son
/// identifiant reste pour qu'il ne revienne pas tout seul.
pub fn remove(accounts: &mut [Account], puuid: &str) {
    if let Some(account) = accounts.iter_mut().find(|a| a.puuid == puuid) {
        *account = Account {
            puuid: account.puuid.clone(),
            shard: account.shard.clone(),
            removed: true,
            ..Account::default()
        };
    }
}

/// Remet dans la liste les comptes retirés.
pub fn restore_all(accounts: &mut [Account]) {
    for account in accounts.iter_mut() {
        account.removed = false;
    }
}

/// Les comptes à afficher : le compte connecté d'abord, puis du plus
/// récemment utilisé au plus ancien.
pub fn visible(accounts: &[Account], connected: Option<&str>) -> Vec<Account> {
    let mut list: Vec<Account> = accounts.iter().filter(|a| !a.removed).cloned().collect();
    list.sort_by_key(|a| {
        (
            connected != Some(a.puuid.as_str()),
            std::cmp::Reverse(a.last_played.max(a.seen_at)),
        )
    });
    list
}

#[derive(Serialize, Deserialize)]
struct AccountsFile {
    version: u32,
    accounts: Vec<Account>,
}

fn file() -> Option<PathBuf> {
    history::cache_dir().map(|d| d.join(FILE_NAME))
}

pub fn load() -> Vec<Account> {
    file().map(|p| load_from(&p)).unwrap_or_default()
}

pub fn save(accounts: &[Account]) -> Result<()> {
    let path = file().context(t!("dossier LOCALAPPDATA introuvable", "LOCALAPPDATA folder not found"))?;
    save_to(&path, accounts)
}

fn load_from(path: &Path) -> Vec<Account> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<AccountsFile>(&bytes).ok())
        .filter(|f| f.version == FILE_VERSION)
        .map(|f| f.accounts)
        .unwrap_or_default()
}

fn save_to(path: &Path, accounts: &[Account]) -> Result<()> {
    let file = AccountsFile {
        version: FILE_VERSION,
        accounts: accounts.to_vec(),
    };
    history::write_json(path, &file)
}

#[cfg(test)]
mod tests;
