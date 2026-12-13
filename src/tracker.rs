//! Boucle de fond : partie en cours, récap de fin de partie et historique perso.
//!
//! Règle de confidentialité : pour un joueur qui a activé « Masquer mon nom »,
//! aucune requête n'est faite (ni pseudo, ni rang, ni historique). Son PUUID
//! n'est envoyé nulle part ; seule la ligne « Agent — Masqué » est affichée.
//! Le cache disque ne contient que tes propres parties.

use crate::content::{self, Content};
use crate::history::{self, OwnMatch, RrChange};
use crate::riot::local::{self, Deployment, LocalApi, Lockfile};
use crate::riot::models::MatchDetails;
use crate::riot::remote::RemoteApi;
use crate::settings::Settings;
use crate::stats::{self, Aggregate, MatchLine, Rank};
use anyhow::Result;
use futures::StreamExt;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedReceiver;

const POLL_INTERVAL: Duration = Duration::from_secs(5);
const PARALLEL_REQUESTS: usize = 3;
const MAX_LIVE_CACHE: usize = 1000;
const CONTENT_RETRY: Duration = Duration::from_secs(60);
/// Le serveur met un peu de temps à publier une partie terminée.
const RECAP_DETAILS_WAIT: Duration = Duration::from_secs(10 * 60);
const RECAP_RR_WAIT: Duration = Duration::from_secs(3 * 60);
/// Parties précédentes utilisées pour comparer le récap.
const RECAP_BASELINE: usize = 20;

/// Demandes de l'interface au thread de fond.
pub enum Command {
    Settings(Settings),
    RefreshHistory,
    ClearHistoryCache,
}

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

    pub fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(v) => Some(v),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlayerRow {
    pub puuid: String,
    pub team: String,
    pub agent: String,
    pub is_me: bool,
    pub hidden: bool,
    /// Seulement si le joueur ne cache pas son niveau.
    pub account_level: Option<u32>,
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

/// Ta dernière partie terminée, comparée à ta moyenne dans ce mode.
#[derive(Debug, Clone)]
pub struct Recap {
    pub record: OwnMatch,
    pub baseline: Aggregate,
}

#[derive(Debug, Clone, Default)]
pub struct OwnView {
    pub loading: bool,
    pub error: Option<String>,
    /// Toutes tes parties connues, les plus récentes d'abord.
    pub matches: Arc<Vec<OwnMatch>>,
    pub rank: Option<Rank>,
    pub act: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub status: String,
    pub error: Option<String>,
    pub game: Option<GameView>,
    pub recap: Option<Recap>,
    pub own: OwnView,
    pub content: Arc<Content>,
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
    commands: UnboundedReceiver<Command>,
    settings: Settings,
    http: reqwest::Client,
    content: Content,
    content_attempt: Option<Instant>,
    env: Option<GameEnv>,
    env_with_valorant: bool,
    /// Partie dont le tableau est chargé.
    current_match: Option<String>,
    /// Partie jouée en ce moment, pour le récap quand elle se termine.
    last_live_match: Option<String>,
    pending_recap: Option<(String, Instant)>,
    active_act: Option<Option<String>>,
    /// Lignes des parties déjà téléchargées pour le tableau (en mémoire seulement).
    summaries: HashMap<String, HashMap<String, MatchLine>>,
    own_puuid: Option<String>,
    own: HashMap<String, OwnMatch>,
    own_rank: Option<Rank>,
    want_own_refresh: bool,
}

impl Tracker {
    pub fn new(
        shared: Shared,
        notify: Notify,
        commands: UnboundedReceiver<Command>,
        settings: Settings,
    ) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()?;
        Ok(Self {
            shared,
            notify,
            commands,
            settings,
            http,
            content: Content::default(),
            content_attempt: None,
            env: None,
            env_with_valorant: false,
            current_match: None,
            last_live_match: None,
            pending_recap: None,
            active_act: None,
            summaries: HashMap::new(),
            own_puuid: None,
            own: HashMap::new(),
            own_rank: None,
            want_own_refresh: true,
        })
    }

    pub async fn run(mut self) {
        loop {
            if let Err(e) = self.cycle().await {
                // La version du jeu a peut-être changé (patch) : on la redétectera.
                self.env = None;
                let msg = format!("{e:#}");
                self.update(|s| s.error = Some(msg));
            }
            tokio::select! {
                _ = tokio::time::sleep(POLL_INTERVAL) => {}
                cmd = self.commands.recv() => match cmd {
                    Some(cmd) => self.handle(cmd),
                    None => return, // fenêtre fermée
                },
            }
            while let Ok(cmd) = self.commands.try_recv() {
                self.handle(cmd);
            }
        }
    }

    fn handle(&mut self, cmd: Command) {
        match cmd {
            Command::Settings(s) => {
                if s.live_matches != self.settings.live_matches
                    || s.live_queue != self.settings.live_queue
                {
                    self.current_match = None; // recharge le tableau
                }
                if s.history_size != self.settings.history_size {
                    self.want_own_refresh = true;
                }
                self.settings = s;
            }
            Command::RefreshHistory => self.want_own_refresh = true,
            Command::ClearHistoryCache => {
                if let Some(me) = &self.own_puuid {
                    history::clear(me);
                }
                self.own.clear();
                self.want_own_refresh = true;
                self.publish_own(None, true);
            }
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
        let launch_args = local.valorant_launch_args().await?;
        let running = launch_args.is_some();
        if running != self.env_with_valorant {
            // VALORANT vient de démarrer ou de s'arrêter : version et région à revoir.
            self.env = None;
            self.active_act = None;
            self.env_with_valorant = running;
        }
        if self.env.is_none() {
            self.env = self.detect_env(launch_args.as_deref()).await;
        }
        let Some(env) = &self.env else {
            self.idle(if running {
                "Détection de la région…"
            } else {
                "VALORANT n'est pas lancé."
            });
            return Ok(());
        };
        let api = RemoteApi::new(self.http.clone(), &env.deployment, &env.client_version, &ent)?;
        let me = ent.subject.clone();
        self.ensure_account(&me);
        self.ensure_content().await;

        let live = if running {
            api.current_match_id(&me).await?
        } else {
            None
        };
        if live.is_none()
            && let Some(id) = self.last_live_match.take()
        {
            self.pending_recap = Some((id, Instant::now()));
        }
        if self.pending_recap.is_some() {
            self.try_recap(&api, &me).await;
        }

        let Some(match_id) = live else {
            // Hors partie : c'est le bon moment pour mettre l'historique à jour.
            if self.want_own_refresh {
                self.refresh_own(&api, &me).await;
            }
            let status = if !running {
                "VALORANT n'est pas lancé."
            } else if api.in_agent_select(&me).await.unwrap_or(false) {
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
        self.load_match(&api, &me, &match_id).await
    }

    async fn detect_env(&self, launch_args: Option<&[String]>) -> Option<GameEnv> {
        let log = local::read_shooter_log();
        let deployment = launch_args
            .and_then(Deployment::from_launch_args)
            .or_else(|| log.as_deref().and_then(Deployment::from_log))?;
        let client_version = match log.as_deref().and_then(local::client_version_from_log) {
            Some(v) => v,
            None => content::fetch_client_version(&self.http).await.ok()?,
        };
        Some(GameEnv {
            deployment,
            client_version,
        })
    }

    /// Noms des agents et des cartes (réessaie au plus une fois par minute).
    async fn ensure_content(&mut self) {
        if !self.content.is_empty()
            || self.content_attempt.is_some_and(|t| t.elapsed() < CONTENT_RETRY)
        {
            return;
        }
        self.content_attempt = Some(Instant::now());
        if let Ok(c) = Content::fetch(&self.http).await {
            self.content = c;
            let shared = Arc::new(self.content.clone());
            self.update(|s| s.content = shared);
        }
    }

    /// Charge le cache disque du compte connecté (et en change si besoin).
    fn ensure_account(&mut self, me: &str) {
        if self.own_puuid.as_deref() == Some(me) {
            return;
        }
        self.own_puuid = Some(me.to_string());
        self.own = history::load(me)
            .into_iter()
            .map(|m| (m.match_id.clone(), m))
            .collect();
        self.own_rank = None;
        self.want_own_refresh = true;
        self.publish_own(None, true);
    }

    async fn load_match(&mut self, api: &RemoteApi, me: &str, match_id: &str) -> Result<()> {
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
                    account_level: if hidden { None } else { p.visible_account_level() },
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
        let range = game.provisioning_flow == "ShootingRange";
        let queue = game
            .matchmaking
            .as_ref()
            .map(|m| m.queue_id.as_str())
            .unwrap_or_default();
        let view = GameView {
            map: self.content.map_name(&game.map_id),
            mode: if range {
                "Champ de tir".to_string()
            } else {
                content::queue_name(queue, custom)
            },
            my_team,
            players,
        };
        self.current_match = Some(match_id.to_string());
        // Pas de récap pour le champ de tir.
        self.last_live_match = (!range).then(|| match_id.to_string());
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

        // 2. Rang actuel et meilleur rang de l'acte.
        let act = self.active_act(api).await;
        let mut ranks = futures::stream::iter(visible.iter().cloned())
            .map(|puuid| async move {
                let mmr = api.mmr(&puuid).await;
                (puuid, mmr)
            })
            .buffer_unordered(PARALLEL_REQUESTS);
        while let Some((puuid, mmr)) = ranks.next().await {
            let load = match mmr {
                Ok(mmr) => Load::Ready(stats::rank_info(&mmr, act.as_deref(), puuid == me)),
                Err(e) => Load::Failed(format!("{e:#}")),
            };
            self.update_player(&puuid, |r| r.rank = load);
        }
        drop(ranks);

        // 3. Stats sur les dernières parties (nombre et mode réglables).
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
        let queue = self.settings.live_queue.api_value();
        let ids = api
            .match_history(puuid, self.settings.live_matches, queue)
            .await?;
        // Les coéquipiers d'un même groupe partagent des parties : chacune n'est téléchargée qu'une fois.
        let missing: Vec<String> = ids
            .iter()
            .filter(|id| !self.summaries.contains_key(*id))
            .cloned()
            .collect();
        let fetched = fetch_details(api, missing).await;

        if self.summaries.len() > MAX_LIVE_CACHE {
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

        let agg = Aggregate::of(
            ids.iter()
                .filter_map(|id| self.summaries.get(id).and_then(|s| s.get(puuid))),
        );
        match first_error {
            Some(e) if agg.matches == 0 => Err(e),
            _ => Ok(agg),
        }
    }

    // ---------- Historique perso ----------

    async fn refresh_own(&mut self, api: &RemoteApi, me: &str) {
        self.want_own_refresh = false;
        self.update(|s| {
            s.own.loading = true;
            s.own.error = None;
        });
        let result = self.load_own(api, me).await;
        self.publish_own(result.err().map(|e| format!("{e:#}")), false);
    }

    async fn load_own(&mut self, api: &RemoteApi, me: &str) -> Result<()> {
        let count = self.settings.history_size;
        let ids = api.match_history(me, count, None).await?;
        let missing: Vec<String> = ids
            .iter()
            .filter(|id| !self.own.contains_key(*id))
            .cloned()
            .collect();
        let mut first_error = None;
        for (id, details) in fetch_details(api, missing).await {
            match details {
                Ok(md) => {
                    if let Some(m) = history::own_match(&md, me) {
                        self.own.insert(id.clone(), m.with_id(&id));
                    }
                }
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        match api.competitive_updates(me, count).await {
            Ok(updates) => {
                for u in &updates {
                    if let Some(m) = self.own.get_mut(&u.match_id) {
                        m.rr = Some(RrChange::from(u));
                    }
                }
            }
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
        let act = self.active_act(api).await;
        match api.mmr(me).await {
            Ok(mmr) => self.own_rank = Some(stats::rank_info(&mmr, act.as_deref(), true)),
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
        self.save_own(me);
        first_error.map_or(Ok(()), Err)
    }

    /// Une partie vient de se terminer : récap dès que le serveur la publie.
    async fn try_recap(&mut self, api: &RemoteApi, me: &str) {
        let Some((id, since)) = self.pending_recap.clone() else {
            return;
        };
        let age = since.elapsed();
        let details = match api.match_details_opt(&id).await {
            Ok(Some(md)) => md,
            Ok(None) | Err(_) => {
                if age > RECAP_DETAILS_WAIT {
                    // Partie annulée ou publiée très tard : l'historique la rattrapera.
                    self.pending_recap = None;
                    self.want_own_refresh = true;
                }
                return;
            }
        };
        let Some(mut record) = history::own_match(&details, me).map(|m| m.with_id(&id)) else {
            self.pending_recap = None;
            return;
        };
        if record.is_competitive() {
            let update = api
                .competitive_updates(me, 5)
                .await
                .ok()
                .and_then(|u| u.into_iter().find(|u| u.match_id == id));
            match update {
                Some(u) => record.rr = Some(RrChange::from(&u)),
                None if age < RECAP_RR_WAIT => return, // RR pas encore publiés
                None => {}
            }
            let act = self.active_act(api).await;
            if let Ok(mmr) = api.mmr(me).await {
                self.own_rank = Some(stats::rank_info(&mmr, act.as_deref(), true));
            }
        }
        self.pending_recap = None;
        let baseline = history::baseline(self.own.values(), &record, RECAP_BASELINE);
        self.own.insert(id, record.clone());
        self.save_own(me);
        self.publish_own(None, false);
        self.update(|s| s.recap = Some(Recap { record, baseline }));
    }

    fn save_own(&mut self, me: &str) {
        if self.own.len() > history::MAX_CACHED {
            let mut starts: Vec<u64> = self.own.values().map(|m| m.start_millis).collect();
            starts.sort_unstable_by_key(|s| Reverse(*s));
            let cutoff = starts[history::MAX_CACHED - 1];
            self.own.retain(|_, m| m.start_millis >= cutoff);
        }
        let all: Vec<OwnMatch> = self.own.values().cloned().collect();
        // Un cache qui ne s'écrit pas n'empêche pas l'app de marcher.
        let _ = history::save(me, &all);
    }

    fn publish_own(&mut self, error: Option<String>, loading: bool) {
        let mut list: Vec<OwnMatch> = self.own.values().cloned().collect();
        list.sort_by_key(|m| Reverse(m.start_millis));
        let own = OwnView {
            loading,
            error,
            matches: Arc::new(list),
            rank: self.own_rank,
            act: self.active_act.clone().flatten(),
        };
        self.update(|s| s.own = own);
    }

    async fn active_act(&mut self, api: &RemoteApi) -> Option<String> {
        if let Some(act) = &self.active_act {
            return act.clone();
        }
        let act = api.active_act().await.ok()?;
        self.active_act = Some(act.clone());
        act
    }

    // ---------- État partagé avec l'interface ----------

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

async fn fetch_details(api: &RemoteApi, ids: Vec<String>) -> Vec<(String, Result<MatchDetails>)> {
    futures::stream::iter(ids)
        .map(|id| async move {
            let details = api.match_details(&id).await;
            (id, details)
        })
        .buffer_unordered(PARALLEL_REQUESTS)
        .collect()
        .await
}

/// Fausses données pour prévisualiser l'interface (version debug uniquement) :
/// `$env:VALO_DEMO=1; cargo run`.
#[cfg(debug_assertions)]
pub fn demo_snapshot() -> Snapshot {
    use crate::history::Outcome;

    let agg = |matches: u32, wins: u32, kills: u32, deaths: u32, assists: u32, hs: u32, body: u32| {
        Aggregate {
            matches,
            wins,
            kills,
            deaths,
            assists,
            score: kills * 230 + assists * 50,
            rounds: matches * 21,
            damage: f64::from(kills) * 140.0,
            headshots: hs,
            bodyshots: body,
            legshots: body / 10,
        }
    };
    let rank = |tier: u32, rr: i64, peak: Option<u32>| Rank {
        tier,
        ranked_rating: rr,
        peak_tier: peak,
        peak_hidden: peak.is_none() && tier > 0,
    };
    let row = |team: &str, agent: &str, name: Option<&str>, level: Option<u32>, r: Option<Rank>, stats| {
        let hidden = name.is_none();
        PlayerRow {
            puuid: format!("{agent}-{team}"),
            team: team.to_string(),
            agent: agent.to_string(),
            is_me: name == Some("Moi#EUW"),
            hidden,
            account_level: level,
            name: name.map_or(Load::Hidden, |n| Load::Ready(n.to_string())),
            rank: r.map_or(Load::Hidden, Load::Ready),
            stats: if hidden { Load::Hidden } else { stats },
        }
    };

    // 40 parties perso pseudo-aléatoires mais reproductibles.
    let maps = ["Ascent", "Bind", "Haven", "Lotus", "Sunset"];
    let agents = ["jett", "sova", "omen", "killjoy", "raze"];
    let now = history::now_millis();
    let mut seed = 7u64;
    let mut next = |max: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % max
    };
    let mut rr_total: i64 = 680;
    let mut matches = Vec::new();
    for i in (0..40u64).rev() {
        let won = next(100) < 52;
        let competitive = next(100) < 75;
        let kills = 8 + next(18) as u32;
        let deaths = 10 + next(9) as u32;
        let earned = if won { 14 + next(10) as i64 } else { -(12 + next(9) as i64) };
        let before = rr_total;
        if competitive {
            rr_total = (rr_total + earned).max(0);
        }
        let tier = |total: i64| 3 + (total / 100) as u32;
        let (mine, theirs) = if won { (13, 5 + next(8) as u32) } else { (5 + next(8) as u32, 13) };
        matches.push(OwnMatch {
            match_id: format!("demo-{i}"),
            start_millis: now - i * 5_400_000 - next(1_800_000),
            length_millis: 2_100_000,
            queue_id: if competitive { "competitive" } else { "unrated" }.to_string(),
            custom: false,
            map_id: {
                let m = maps[next(maps.len() as u64) as usize];
                format!("/Game/Maps/{m}/{m}")
            },
            season_id: "demo-act".to_string(),
            agent_id: agents[next(agents.len() as u64) as usize].to_string(),
            outcome: if won { Outcome::Win } else { Outcome::Loss },
            score: Some((mine, theirs)),
            line: MatchLine {
                kills,
                deaths,
                assists: 2 + next(8) as u32,
                score: kills * 230,
                rounds: mine + theirs,
                damage: f64::from(kills) * 145.0,
                headshots: 3 + next(8) as u32,
                bodyshots: 30 + next(25) as u32,
                legshots: next(6) as u32,
                won,
            },
            rr: competitive.then(|| RrChange {
                tier_before: tier(before),
                tier_after: tier(rr_total),
                rr_before: before % 100,
                rr_after: rr_total % 100,
                earned,
            }),
        });
    }
    matches.sort_by_key(|m| Reverse(m.start_millis));
    let last = matches
        .iter()
        .find(|m| m.is_competitive())
        .cloned()
        .expect("au moins une partie classée");
    let baseline = history::baseline(&matches, &last, RECAP_BASELINE);
    let current = last.rr.expect("partie classée");

    Snapshot {
        status: "Partie en cours".to_string(),
        error: None,
        game: Some(GameView {
            map: "Ascent".to_string(),
            mode: "Compétition".to_string(),
            my_team: "Blue".to_string(),
            players: vec![
                row("Blue", "Jett", Some("Moi#EUW"), Some(87), Some(rank(9, 78, Some(10))), Load::Ready(agg(5, 2, 59, 67, 27, 34, 520))),
                row("Blue", "Sova", Some("Coéquipier#1234"), Some(212), Some(rank(14, 52, None)), Load::Ready(agg(5, 3, 82, 70, 31, 110, 380))),
                row("Blue", "Omen", None, None, None, Load::Hidden),
                row("Blue", "Killjoy", Some("Nouveau#FR"), Some(23), Some(rank(0, 0, None)), Load::Ready(Aggregate::default())),
                row("Blue", "Sage", Some("Lent#EUW"), None, Some(rank(10, 5, Some(11))), Load::Pending),
                row("Red", "Raze", Some("Adversaire#EUW"), Some(301), Some(rank(21, 34, Some(22))), Load::Ready(agg(5, 3, 101, 64, 22, 160, 300))),
                row("Red", "Reyna", None, None, None, Load::Hidden),
                row("Red", "Cypher", Some("Fusée#EUW"), Some(18), Some(rank(11, 40, Some(11))), Load::Ready(agg(5, 5, 118, 52, 30, 150, 240))),
                row("Red", "Breach", Some("Erreur#EUW"), Some(140), Some(rank(17, 90, Some(18))), Load::Failed("historique : HTTP 503".to_string())),
                row("Red", "Viper", None, None, None, Load::Hidden),
            ],
        }),
        recap: Some(Recap {
            record: last,
            baseline,
        }),
        own: OwnView {
            loading: false,
            error: None,
            matches: Arc::new(matches),
            rank: Some(Rank {
                tier: current.tier_after,
                ranked_rating: current.rr_after,
                peak_tier: Some(current.tier_after + 1),
                peak_hidden: false,
            }),
            act: Some("demo-act".to_string()),
        },
        content: Arc::new(Content::demo()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracker() -> (Tracker, Shared) {
        let shared = Shared::default();
        let (_tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let tracker = Tracker::new(shared.clone(), Box::new(|| {}), rx, Settings::default()).unwrap();
        (tracker, shared)
    }

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    #[test]
    fn demo_snapshot_has_hidden_rows_without_data() {
        let snap = demo_snapshot();
        let game = snap.game.unwrap();
        for row in game.players.iter().filter(|r| r.hidden) {
            assert_eq!(row.name, Load::Hidden);
            assert_eq!(row.rank, Load::Hidden);
            assert_eq!(row.stats, Load::Hidden);
            assert_eq!(row.account_level, None);
        }
    }

    /// Un cycle contre le vrai Riot Client : `cargo test -- --ignored --nocapture`.
    /// N'affiche ni pseudos ni jetons, seulement l'état détecté.
    #[test]
    #[ignore]
    fn live_cycle() {
        let (mut tracker, shared) = tracker();
        let result = runtime().block_on(tracker.cycle());
        let s = shared.lock().unwrap();
        println!("cycle: {:?}", result.map_err(|e| format!("{e:#}")));
        println!("statut: {}", s.status);
        if let Some(env) = &tracker.env {
            println!(
                "région: {} / shard: {} / version: {}",
                env.deployment.region, env.deployment.shard, env.client_version
            );
        }
        println!(
            "historique: {} parties · erreur: {:?}",
            s.own.matches.len(),
            s.own.error
        );
    }

    /// Ton historique et ton rang, hors partie : vérifie les formats réels
    /// des serveurs (historique, détails, RR, MMR) et le cache disque.
    #[test]
    #[ignore]
    fn live_own_history() {
        runtime().block_on(async {
            let lock = Lockfile::read().unwrap().expect("Riot Client non lancé");
            let ent = LocalApi::new(&lock).unwrap().entitlements().await.unwrap();
            let log = local::read_shooter_log().expect("log VALORANT absent");
            let dep = Deployment::from_log(&log).expect("région absente du log");
            let version = local::client_version_from_log(&log).expect("version absente du log");
            let (mut tracker, shared) = tracker();
            let api = RemoteApi::new(tracker.http.clone(), &dep, &version, &ent).unwrap();
            tracker.ensure_account(&ent.subject);
            tracker.ensure_content().await;
            let started = Instant::now();
            tracker.refresh_own(&api, &ent.subject).await;
            let s = shared.lock().unwrap();
            let own = &s.own;
            println!("chargé en {:.1} s · erreur: {:?}", started.elapsed().as_secs_f32(), own.error);
            println!("{} parties en cache", own.matches.len());
            let with_rr = own.matches.iter().filter(|m| m.rr.is_some()).count();
            let competitive = own.matches.iter().filter(|m| m.is_competitive()).count();
            println!("{competitive} classées, dont {with_rr} avec RR");
            if let Some(r) = own.rank {
                println!(
                    "rang: {} · meilleur: {:?}",
                    content::tier_name(r.tier),
                    r.peak_tier.map(content::tier_name)
                );
            }
            let points = history::rr_curve(own.matches.iter(), own.act.as_deref());
            println!("courbe de RR: {} points sur l'acte", points.len());
            if let Some(m) = own.matches.first() {
                println!(
                    "dernière: {} · {} · {:?} {:?} · {} K",
                    s.content.map_name(&m.map_id),
                    s.content.agent_name(&m.agent_id),
                    m.outcome,
                    m.score,
                    m.line.kills
                );
            }
        });
    }
}
