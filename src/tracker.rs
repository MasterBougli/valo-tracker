//! Boucle de fond : détecte la partie en cours et charge les infos des joueurs.
//!
//! Règle de confidentialité : pour un joueur qui a activé « Masquer mon nom »,
//! aucune requête n'est faite (ni pseudo, ni rang, ni historique). Son PUUID
//! n'est envoyé nulle part ; seule la ligne « Agent — Masqué » est affichée.

use crate::content::{self, Content};
use crate::riot::local::{self, Deployment, LocalApi, Lockfile};
use crate::riot::models::MatchDetails;
use crate::riot::remote::RemoteApi;
use crate::stats::{self, Aggregate, MatchLine, Rank};
use anyhow::{Result, anyhow};
use futures::StreamExt;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const POLL_INTERVAL: Duration = Duration::from_secs(5);
/// Nombre de parties classées utilisées pour le KDA et le %HS.
pub const MATCHES_PER_PLAYER: usize = 5;
const PARALLEL_REQUESTS: usize = 3;
const MAX_CACHED_MATCHES: usize = 1000;

#[derive(Debug, Clone, PartialEq)]
pub enum Load<T> {
    Pending,
    Ready(T),
    Failed(String),
    /// Joueur masqué : rien n'est demandé.
    Hidden,
}

impl<T> Load<T> {
    fn initial(hidden: bool) -> Self {
        if hidden { Load::Hidden } else { Load::Pending }
    }
}

#[derive(Debug, Clone)]
pub struct PlayerRow {
    pub puuid: String,
    pub team: String,
    pub agent: String,
    pub is_me: bool,
    pub hidden: bool,
    pub name: Load<String>,
    pub rank: Load<Rank>,
    pub stats: Load<Aggregate>,
}

#[derive(Debug, Clone)]
pub struct GameView {
    pub map: String,
    pub mode: String,
    pub my_team: String,
    pub players: Vec<PlayerRow>,
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub status: String,
    pub error: Option<String>,
    pub game: Option<GameView>,
}

pub type Shared = Arc<Mutex<Snapshot>>;
pub type Notify = Box<dyn Fn() + Send>;

struct GameEnv {
    deployment: Deployment,
    client_version: String,
}

pub struct Tracker {
    shared: Shared,
    notify: Notify,
    http: reqwest::Client,
    content: Content,
    env: Option<GameEnv>,
    current_match: Option<String>,
    active_act: Option<Option<String>>,
    /// Résumés des parties déjà téléchargées (clé : ID de partie).
    summaries: HashMap<String, HashMap<String, MatchLine>>,
}

impl Tracker {
    pub fn new(shared: Shared, notify: Notify) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()?;
        Ok(Self {
            shared,
            notify,
            http,
            content: Content::default(),
            env: None,
            current_match: None,
            active_act: None,
            summaries: HashMap::new(),
        })
    }

    pub async fn run(mut self) {
        loop {
            if let Err(e) = self.cycle().await {
                let msg = format!("{e:#}");
                self.update(|s| s.error = Some(msg));
            }
            tokio::time::sleep(POLL_INTERVAL).await;
        }
    }

    async fn cycle(&mut self) -> Result<()> {
        let Some(lock) = Lockfile::read()? else {
            self.env = None;
            self.idle("Riot Client non lancé.");
            return Ok(());
        };
        let local = LocalApi::new(&lock)?;
        let Ok(ent) = local.entitlements().await else {
            self.idle("Connecte-toi au Riot Client.");
            return Ok(());
        };
        let Some(args) = local.valorant_launch_args().await? else {
            // Le jeu a été fermé : on redétectera version et région au prochain lancement.
            self.env = None;
            self.active_act = None;
            self.idle("VALORANT n'est pas lancé.");
            return Ok(());
        };
        if self.env.is_none() {
            self.env = Some(self.detect_env(&args).await?);
        }
        let env = self.env.as_ref().expect("env défini juste au-dessus");
        let api = RemoteApi::new(
            self.http.clone(),
            &env.deployment,
            &env.client_version,
            &ent,
        )?;

        let Some(match_id) = api.current_match_id(&ent.subject).await? else {
            let status = if api.in_agent_select(&ent.subject).await.unwrap_or(false) {
                "Sélection d'agent… Les infos s'afficheront au début de la partie."
            } else {
                "En attente d'une partie…"
            };
            self.idle(status);
            return Ok(());
        };
        if self.current_match.as_deref() == Some(match_id.as_str()) {
            return Ok(());
        }
        self.load_match(&api, &ent.subject, &match_id).await
    }

    async fn detect_env(&self, launch_args: &[String]) -> Result<GameEnv> {
        let log = local::read_shooter_log();
        let deployment = Deployment::from_launch_args(launch_args)
            .or_else(|| log.as_deref().and_then(Deployment::from_log))
            .ok_or_else(|| anyhow!("région introuvable : relance VALORANT"))?;
        let client_version = match log.as_deref().and_then(local::client_version_from_log) {
            Some(v) => v,
            None => content::fetch_client_version(&self.http).await?,
        };
        Ok(GameEnv {
            deployment,
            client_version,
        })
    }

    async fn load_match(&mut self, api: &RemoteApi, me: &str, match_id: &str) -> Result<()> {
        if self.content.is_empty() {
            // Sans les noms d'agents/cartes on affiche juste « ? » : pas bloquant.
            if let Ok(c) = Content::fetch(&self.http).await {
                self.content = c;
            }
        }
        let game = api.current_match(match_id).await?;
        let my_team = game
            .players
            .iter()
            .find(|p| p.subject == me)
            .map(|p| p.team_id.clone())
            .unwrap_or_default();

        let mut players: Vec<PlayerRow> = game
            .players
            .iter()
            .filter(|p| !p.is_coach)
            .map(|p| {
                let is_me = p.subject == me;
                let hidden = !is_me && p.is_incognito();
                PlayerRow {
                    puuid: p.subject.clone(),
                    team: p.team_id.clone(),
                    agent: self.content.agent_name(&p.character_id),
                    is_me,
                    hidden,
                    name: Load::initial(hidden),
                    rank: Load::initial(hidden),
                    stats: Load::initial(hidden),
                }
            })
            .collect();
        // Mon équipe d'abord, moi en tête ; le reste garde l'ordre du serveur.
        players.sort_by_key(|r| (r.team != my_team, !r.is_me));

        let visible: Vec<String> = players
            .iter()
            .filter(|r| !r.hidden)
            .map(|r| r.puuid.clone())
            .collect();
        let custom = game.provisioning_flow == "CustomGame";
        let queue = game
            .matchmaking
            .as_ref()
            .map(|m| m.queue_id.as_str())
            .unwrap_or_default();
        let view = GameView {
            map: self.content.map_name(&game.map_id),
            mode: content::queue_name(queue, custom),
            my_team,
            players,
        };
        self.current_match = Some(match_id.to_string());
        self.update(|s| {
            s.status = "Partie en cours".to_string();
            s.error = None;
            s.game = Some(view);
        });

        // 1. Pseudos des joueurs visibles uniquement.
        match api.names(&visible).await {
            Ok(entries) => {
                let names: HashMap<String, String> = entries
                    .into_iter()
                    .filter(|n| !n.game_name.is_empty())
                    .map(|n| (n.subject, format!("{}#{}", n.game_name, n.tag_line)))
                    .collect();
                for puuid in &visible {
                    let load = names
                        .get(puuid)
                        .cloned()
                        .map(Load::Ready)
                        .unwrap_or_else(|| Load::Failed("pseudo introuvable".to_string()));
                    self.update_player(puuid, |r| r.name = load);
                }
            }
            Err(e) => {
                let msg = format!("{e:#}");
                for puuid in &visible {
                    let load = Load::Failed(msg.clone());
                    self.update_player(puuid, |r| r.name = load);
                }
            }
        }

        // 2. Rangs.
        let act = self.active_act(api).await;
        let mut ranks = futures::stream::iter(visible.iter().cloned())
            .map(|puuid| async move {
                let mmr = api.mmr(&puuid).await;
                (puuid, mmr)
            })
            .buffer_unordered(PARALLEL_REQUESTS);
        while let Some((puuid, mmr)) = ranks.next().await {
            let load = match mmr {
                Ok(mmr) => Load::Ready(stats::current_rank(&mmr, act.as_deref())),
                Err(e) => Load::Failed(format!("{e:#}")),
            };
            self.update_player(&puuid, |r| r.rank = load);
        }
        drop(ranks);

        // 3. KDA et %HS sur les dernières parties classées.
        for puuid in &visible {
            let load = match self.player_stats(api, puuid).await {
                Ok(agg) => Load::Ready(agg),
                Err(e) => Load::Failed(format!("{e:#}")),
            };
            self.update_player(puuid, |r| r.stats = load);
        }
        Ok(())
    }

    async fn player_stats(&mut self, api: &RemoteApi, puuid: &str) -> Result<Aggregate> {
        let ids = api.competitive_history(puuid, MATCHES_PER_PLAYER).await?;
        // Les coéquipiers d'un même groupe partagent des parties : chacune n'est téléchargée qu'une fois.
        let missing: Vec<String> = ids
            .iter()
            .filter(|id| !self.summaries.contains_key(*id))
            .cloned()
            .collect();
        let fetched: Vec<(String, Result<MatchDetails>)> = futures::stream::iter(missing)
            .map(|id| async move {
                let details = api.match_details(&id).await;
                (id, details)
            })
            .buffer_unordered(PARALLEL_REQUESTS)
            .collect()
            .await;

        if self.summaries.len() > MAX_CACHED_MATCHES {
            self.summaries.clear();
        }
        let mut first_error = None;
        for (id, details) in fetched {
            match details {
                Ok(md) => {
                    self.summaries.insert(id, stats::summarize(&md));
                }
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }

        let mut agg = Aggregate::default();
        for id in &ids {
            if let Some(line) = self.summaries.get(id).and_then(|s| s.get(puuid)) {
                agg.add(line);
            }
        }
        match first_error {
            Some(e) if agg.matches == 0 => Err(e),
            _ => Ok(agg),
        }
    }

    async fn active_act(&mut self, api: &RemoteApi) -> Option<String> {
        if let Some(act) = &self.active_act {
            return act.clone();
        }
        let act = api.active_act().await.ok()?;
        self.active_act = Some(act.clone());
        act
    }

    /// Hors partie : on vide le tableau (sans redessiner si rien ne change).
    fn idle(&mut self, status: &str) {
        self.current_match = None;
        let unchanged = {
            let s = self.lock();
            s.status == status && s.error.is_none() && s.game.is_none()
        };
        if !unchanged {
            self.update(|s| {
                s.status = status.to_string();
                s.error = None;
                s.game = None;
            });
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Snapshot> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn update(&self, f: impl FnOnce(&mut Snapshot)) {
        f(&mut self.lock());
        (self.notify)();
    }

    fn update_player(&self, puuid: &str, f: impl FnOnce(&mut PlayerRow)) {
        self.update(|s| {
            let row = s
                .game
                .as_mut()
                .and_then(|g| g.players.iter_mut().find(|r| r.puuid == puuid));
            // Garde-fou : une ligne masquée n'est jamais remplie.
            if let Some(row) = row.filter(|r| !r.hidden) {
                f(row);
            }
        });
    }
}

/// Faux joueurs pour prévisualiser l'interface (version debug uniquement) :
/// `$env:VALO_DEMO=1; cargo run`.
#[cfg(debug_assertions)]
pub fn demo_snapshot() -> Snapshot {
    let agg = |matches, kills, deaths, assists, hs, body| Aggregate {
        matches,
        kills,
        deaths,
        assists,
        headshots: hs,
        bodyshots: body,
        legshots: body / 10,
    };
    let row = |team: &str, agent: &str, name: Option<&str>, rank: Option<(u32, i64)>, stats| {
        let hidden = name.is_none();
        PlayerRow {
            puuid: format!("{agent}-{team}"),
            team: team.to_string(),
            agent: agent.to_string(),
            is_me: name == Some("Moi#EUW"),
            hidden,
            name: name.map_or(Load::Hidden, |n| Load::Ready(n.to_string())),
            rank: rank.map_or(Load::Hidden, |(tier, rr)| Load::Ready(Rank { tier, ranked_rating: rr })),
            stats: if hidden { Load::Hidden } else { stats },
        }
    };
    Snapshot {
        status: "Partie en cours".to_string(),
        error: None,
        game: Some(GameView {
            map: "Ascent".to_string(),
            mode: "Compétition".to_string(),
            my_team: "Blue".to_string(),
            players: vec![
                row("Blue", "Jett", Some("Moi#EUW"), Some((7, 78)), Load::Ready(agg(5, 59, 67, 27, 34, 520))),
                row("Blue", "Sova", Some("Coéquipier#1234"), Some((14, 52)), Load::Ready(agg(5, 82, 70, 31, 110, 380))),
                row("Blue", "Omen", None, None, Load::Hidden),
                row("Blue", "Killjoy", Some("Nouveau#FR"), Some((0, 0)), Load::Ready(Aggregate::default())),
                row("Blue", "Sage", Some("Lent#EUW"), Some((10, 5)), Load::Pending),
                row("Red", "Raze", Some("Adversaire#EUW"), Some((21, 34)), Load::Ready(agg(5, 101, 64, 22, 160, 300))),
                row("Red", "Reyna", None, None, Load::Hidden),
                row("Red", "Cypher", Some("Radiant#TOP"), Some((27, 512)), Load::Ready(agg(5, 120, 55, 30, 240, 260))),
                row("Red", "Breach", Some("Erreur#EUW"), Some((17, 90)), Load::Failed("historique : HTTP 503".to_string())),
                row("Red", "Viper", None, None, Load::Hidden),
            ],
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un cycle contre le vrai Riot Client : `cargo test -- --ignored --nocapture`.
    /// N'affiche ni pseudos ni jetons, seulement l'état détecté.
    #[test]
    #[ignore]
    fn live_cycle() {
        let shared = Shared::default();
        let mut tracker = Tracker::new(shared.clone(), Box::new(|| {})).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let result = rt.block_on(tracker.cycle());
        let s = shared.lock().unwrap();
        println!("cycle: {:?}", result.map_err(|e| format!("{e:#}")));
        println!("statut: {}", s.status);
        if let Some(env) = &tracker.env {
            println!(
                "région: {} / shard: {} / version: {}",
                env.deployment.region, env.deployment.shard, env.client_version
            );
        }
        if let Some(g) = &s.game {
            let hidden = g.players.iter().filter(|p| p.hidden).count();
            println!("partie: {} · {} · {} joueurs dont {hidden} masqués", g.map, g.mode, g.players.len());
        }
    }

    /// Rang et stats de son propre compte, hors partie : vérifie les formats réels
    /// des serveurs (acte, MMR, historique, détails de partie, pseudo).
    #[test]
    #[ignore]
    fn live_own_stats() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let lock = Lockfile::read().unwrap().expect("Riot Client non lancé");
            let ent = LocalApi::new(&lock).unwrap().entitlements().await.unwrap();
            let log = local::read_shooter_log().expect("log VALORANT absent");
            let dep = Deployment::from_log(&log).expect("région absente du log");
            let version = local::client_version_from_log(&log).expect("version absente du log");
            let mut tracker = Tracker::new(Shared::default(), Box::new(|| {})).unwrap();
            let api = RemoteApi::new(tracker.http.clone(), &dep, &version, &ent).unwrap();

            let act = tracker.active_act(&api).await;
            println!("acte en cours trouvé: {}", act.is_some());
            let mmr = api.mmr(&ent.subject).await.unwrap();
            let rank = stats::current_rank(&mmr, act.as_deref());
            println!("rang: {} ({} RR)", content::tier_name(rank.tier), rank.ranked_rating);
            let names = api.names(std::slice::from_ref(&ent.subject)).await.unwrap();
            println!("pseudo résolu: {}", names.iter().any(|n| !n.game_name.is_empty()));
            let agg = tracker.player_stats(&api, &ent.subject).await.unwrap();
            println!(
                "{} parties · K/D/A {:?} · K/D {:?} · %HS {:?}",
                agg.matches,
                agg.average_kda(),
                agg.kd(),
                agg.headshot_percent()
            );
        });
    }
}
