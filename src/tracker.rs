//! Boucle de fond : sélection d'agent, partie en cours, récap de fin de partie
//! et historique perso.
//!
//! Règles de confidentialité :
//! - pour un joueur qui a activé « Masquer mon nom », aucune requête n'est faite
//!   (ni pseudo, ni rang, ni historique) et il n'est jamais comparé aux joueurs
//!   déjà croisés. Son PUUID n'est envoyé nulle part ni enregistré ;
//! - pendant la sélection d'agent, seule ton équipe est lue ;
//! - sur le disque : ta propre ligne de chaque partie, et l'identifiant des
//!   joueurs visibles croisés (voir `encounters`).

use crate::content::{self, Content};
use crate::encounters::{self, Met, Seat, SeenLog};
use crate::history::{self, OwnMatch, RrChange};
use crate::riot::local::{self, Deployment, LocalApi, Lockfile};
use crate::riot::models::MatchDetails;
use crate::riot::remote::RemoteApi;
use crate::settings::Settings;
use crate::stats::{self, Acts, Aggregate, LiveLine, PlayerStats, Rank};
use anyhow::Result;
use futures::StreamExt;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedReceiver;

const POLL_INTERVAL: Duration = Duration::from_secs(5);
/// Pendant la sélection d'agent, les choix changent vite.
const PREGAME_POLL_INTERVAL: Duration = Duration::from_secs(2);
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
    /// Vide tant que le joueur n'a pas choisi (sélection d'agent).
    pub agent: String,
    /// Identifiant de l'agent, en minuscules (vide si pas choisi).
    pub agent_id: String,
    /// Agent verrouillé (toujours vrai une fois la partie commencée).
    pub agent_locked: bool,
    pub is_me: bool,
    pub hidden: bool,
    /// Seulement si le joueur ne cache pas son niveau.
    pub account_level: Option<u32>,
    /// Déjà croisé dans une de tes parties (jamais pour un joueur masqué).
    pub met: Option<Met>,
    /// Groupe probable : 0 = ton groupe, 1, 2… = autres joueurs groupés.
    /// Jamais pour un joueur masqué.
    pub group: Option<u8>,
    pub name: Load<String>,
    pub rank: Load<Rank>,
    pub stats: Load<PlayerStats>,
}

impl PlayerRow {
    fn new(puuid: &str, team: &str, is_me: bool, hidden: bool) -> Self {
        Self {
            puuid: puuid.to_string(),
            team: team.to_string(),
            agent: String::new(),
            agent_id: String::new(),
            agent_locked: true,
            is_me,
            hidden,
            account_level: None,
            met: None,
            group: None,
            name: Load::initial(hidden),
            rank: Load::initial(hidden),
            stats: Load::initial(hidden),
        }
    }

    /// Pseudo, rang et stats déjà chargés.
    fn is_complete(&self) -> bool {
        self.name.ready().is_some() && self.rank.ready().is_some() && self.stats.ready().is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Seule ton équipe est connue.
    AgentSelect,
    InGame,
}

#[derive(Debug, Clone)]
pub struct GameView {
    pub phase: Phase,
    pub match_id: String,
    pub map_id: String,
    /// Vide pour une partie personnalisée.
    pub queue_id: String,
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
    /// Version plus récente publiée sur GitHub.
    pub update: Option<String>,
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
    /// Sélection d'agent dont le tableau est chargé.
    current_pregame: Option<String>,
    /// Joueurs visibles de tes parties précédentes.
    seen: SeenLog,
    /// Partie jouée en ce moment, pour le récap quand elle se termine.
    last_live_match: Option<String>,
    pending_recap: Option<(String, Instant)>,
    acts: Option<Acts>,
    /// Lignes des parties déjà téléchargées pour le tableau (en mémoire seulement).
    summaries: HashMap<String, HashMap<String, LiveLine>>,
    /// Dernière partie connue de chaque joueur affiché (pour les groupes).
    last_match_of: HashMap<String, String>,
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
            current_pregame: None,
            seen: SeenLog::default(),
            last_live_match: None,
            pending_recap: None,
            acts: None,
            summaries: HashMap::new(),
            last_match_of: HashMap::new(),
            own_puuid: None,
            own: HashMap::new(),
            own_rank: None,
            want_own_refresh: true,
        })
    }

    pub async fn run(mut self) {
        if self.settings.check_updates {
            self.check_update().await;
        }
        loop {
            if let Err(e) = self.cycle().await {
                // La version du jeu a peut-être changé (patch) : on la redétectera.
                self.env = None;
                let msg = format!("{e:#}");
                self.update(|s| s.error = Some(msg));
            }
            let wait = if self.current_pregame.is_some() {
                PREGAME_POLL_INTERVAL
            } else {
                POLL_INTERVAL
            };
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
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
                    || s.show_encounters != self.settings.show_encounters
                {
                    // Recharge le tableau.
                    self.current_match = None;
                    self.current_pregame = None;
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
                    SeenLog::clear(me);
                }
                self.own.clear();
                self.seen = SeenLog::default();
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
            self.acts = None;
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
            let pregame = if running {
                // Une erreur passagère ici ne doit pas bloquer le reste.
                api.pregame_match_id(&me).await.unwrap_or(None)
            } else {
                None
            };
            if let Some(id) = pregame {
                self.current_match = None;
                return self.agent_select(&api, &me, &id).await;
            }
            // Hors partie : c'est le bon moment pour mettre l'historique à jour.
            if self.want_own_refresh {
                self.refresh_own(&api, &me).await;
            }
            self.idle(if running {
                "En attente d'une partie…"
            } else {
                "VALORANT n'est pas lancé."
            });
            return Ok(());
        };
        self.current_pregame = None;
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
        self.seen = SeenLog::load(me);
        self.own_rank = None;
        self.want_own_refresh = true;
        self.publish_own(None, true);
    }

    /// Sélection d'agent : ton équipe seulement (le serveur ne donne pas les
    /// adversaires, et on ne les demande pas).
    async fn agent_select(&mut self, api: &RemoteApi, me: &str, match_id: &str) -> Result<()> {
        let team = api
            .pregame_match(match_id)
            .await?
            .and_then(|pre| pre.ally_team.map(|team| (pre.map_id, pre.queue_id, pre.provisioning_flow, team)));
        let Some((map_id, queue_id, flow, team)) = team else {
            // Sélection terminée ou annulée entre deux requêtes.
            self.idle("En attente d'une partie…");
            return Ok(());
        };
        let picks: Vec<Pick> = team
            .players
            .iter()
            .map(|p| Pick {
                puuid: p.subject.clone(),
                agent_id: p.character_id.to_lowercase(),
                agent: self.agent_label(&p.character_id),
                locked: p.is_locked(),
            })
            .collect();
        if self.current_pregame.as_deref() == Some(match_id) {
            // Déjà chargé : seuls les agents choisis changent.
            self.update_picks(&picks);
            return Ok(());
        }
        self.current_pregame = Some(match_id.to_string());

        let party = self.party(api, me).await;
        let previous = self.previous_match_id(match_id);
        let mut players: Vec<PlayerRow> = team
            .players
            .iter()
            .zip(picks)
            .map(|(p, pick)| {
                let is_me = p.subject == me;
                let hidden = !is_me && p.is_incognito();
                let mut row = PlayerRow::new(&p.subject, &team.team_id, is_me, hidden);
                row.agent = pick.agent;
                row.agent_id = pick.agent_id;
                row.agent_locked = pick.locked;
                if !hidden {
                    row.account_level = p.visible_account_level();
                    if !is_me {
                        row.met = self.met(&p.subject, match_id, &party, previous.as_deref());
                    }
                }
                row
            })
            .collect();
        players.sort_by_key(|r| !r.is_me);
        let visible = visible_puuids(&players);
        let custom = flow == "CustomGame";
        let view = GameView {
            phase: Phase::AgentSelect,
            match_id: match_id.to_string(),
            map: self.content.map_name(&map_id),
            mode: content::queue_name(&queue_id, custom),
            map_id,
            queue_id: if custom { String::new() } else { queue_id },
            my_team: team.team_id.clone(),
            players,
        };
        self.update(|s| {
            s.status = "Sélection d'agent".to_string();
            s.error = None;
            s.game = Some(view);
        });
        self.fill_players(api, me, &visible).await;
        self.assign_groups(&party);
        Ok(())
    }

    fn agent_label(&self, character_id: &str) -> String {
        if character_id.is_empty() {
            String::new()
        } else {
            self.content.agent_name(character_id)
        }
    }

    /// Met à jour les agents choisis, sans redessiner si rien n'a changé.
    fn update_picks(&self, picks: &[Pick]) {
        let apply = |row: &mut PlayerRow| -> bool {
            match picks.iter().find(|p| p.puuid == row.puuid) {
                Some(p) if row.agent_id != p.agent_id || row.agent_locked != p.locked => {
                    row.agent = p.agent.clone();
                    row.agent_id = p.agent_id.clone();
                    row.agent_locked = p.locked;
                    true
                }
                _ => false,
            }
        };
        let changed = {
            let mut s = self.lock();
            let mut changed = false;
            if let Some(g) = s.game.as_mut() {
                for row in &mut g.players {
                    changed |= apply(row);
                }
            }
            changed
        };
        if changed {
            (self.notify)();
        }
    }

    async fn load_match(&mut self, api: &RemoteApi, me: &str, match_id: &str) -> Result<()> {
        let game = api.current_match(match_id).await?;
        let my_team = game
            .players
            .iter()
            .find(|p| p.subject == me)
            .map(|p| p.team_id.clone())
            .unwrap_or_default();
        let party = self.party(api, me).await;
        let previous = self.previous_match_id(match_id);
        // Ce qui a été chargé pendant la sélection d'agent sert encore.
        let known: HashMap<String, PlayerRow> = {
            let s = self.lock();
            s.game
                .iter()
                .filter(|g| g.phase == Phase::AgentSelect)
                .flat_map(|g| g.players.iter())
                .filter(|r| !r.hidden && r.is_complete())
                .map(|r| (r.puuid.clone(), r.clone()))
                .collect()
        };

        let mut players: Vec<PlayerRow> = game
            .players
            .iter()
            .filter(|p| !p.is_coach)
            .map(|p| {
                let is_me = p.subject == me;
                let hidden = !is_me && p.is_incognito();
                let mut row = PlayerRow::new(&p.subject, &p.team_id, is_me, hidden);
                row.agent = self.content.agent_name(&p.character_id);
                row.agent_id = p.character_id.to_lowercase();
                if !hidden {
                    row.account_level = p.visible_account_level();
                    if !is_me {
                        row.met = self.met(&p.subject, match_id, &party, previous.as_deref());
                    }
                    if let Some(old) = known.get(&p.subject) {
                        row.name = old.name.clone();
                        row.rank = old.rank.clone();
                        row.stats = old.stats.clone();
                    }
                }
                row
            })
            .collect();
        // Mon équipe d'abord, moi en tête ; le reste garde l'ordre du serveur.
        players.sort_by_key(|r| (r.team != my_team, !r.is_me));

        let to_load: Vec<String> = visible_puuids(&players)
            .into_iter()
            .filter(|p| !known.contains_key(p))
            .collect();
        let custom = game.provisioning_flow == "CustomGame";
        let range = game.provisioning_flow == "ShootingRange";
        let queue = game
            .matchmaking
            .as_ref()
            .map(|m| m.queue_id.as_str())
            .unwrap_or_default();

        // Retenir les joueurs visibles, pour les reconnaître dans tes prochaines
        // parties (seulement les parties à deux équipes, hors parties perso).
        let teams: HashSet<&str> = players.iter().map(|r| r.team.as_str()).collect();
        if self.settings.show_encounters && !custom && !range && teams.len() == 2 {
            let seats = players.iter().map(|r| Seat {
                puuid: &r.puuid,
                team: &r.team,
                hidden: r.hidden,
            });
            let seen = encounters::seen_match(
                match_id,
                &game.map_id,
                history::now_millis(),
                me,
                &my_team,
                seats,
                &party,
            );
            self.seen.record(seen);
            // Un fichier qui ne s'écrit pas n'empêche pas l'app de marcher.
            let _ = self.seen.save(me);
        }

        let view = GameView {
            phase: Phase::InGame,
            match_id: match_id.to_string(),
            map_id: game.map_id.clone(),
            queue_id: if custom { String::new() } else { queue.to_string() },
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
        self.fill_players(api, me, &to_load).await;
        self.assign_groups(&party);
        Ok(())
    }

    /// Groupes probables parmi les joueurs visibles : ton groupe (connu
    /// exactement) et les joueurs qui étaient groupés dans leur dernière partie.
    fn assign_groups(&self, party: &HashSet<String>) {
        let players: Vec<(String, String)> = {
            let s = self.lock();
            let Some(g) = &s.game else { return };
            g.players
                .iter()
                .filter(|r| !r.hidden)
                .map(|r| (r.puuid.clone(), r.team.clone()))
                .collect()
        };
        let mut groups = stats::premades(&players, &self.last_match_of, &self.summaries);
        let mine: Vec<&String> = players
            .iter()
            .map(|(p, _)| p)
            .filter(|p| party.contains(*p))
            .collect();
        if mine.len() >= 2 {
            for p in &mine {
                groups.insert((*p).clone(), 0);
            }
        }
        if groups.is_empty() {
            return;
        }
        self.update(|s| {
            if let Some(g) = s.game.as_mut() {
                for row in g.players.iter_mut().filter(|r| !r.hidden) {
                    row.group = groups.get(&row.puuid).copied();
                }
            }
        });
    }

    /// Les membres de ton groupe (toi compris) : badge « ton groupe », et pas de
    /// badge « déjà croisé » pour eux. En cas d'erreur, ces badges peuvent
    /// manquer ou tes amis être signalés : pas grave.
    async fn party(&self, api: &RemoteApi, me: &str) -> HashSet<String> {
        api.party_members(me)
            .await
            .unwrap_or_default()
            .into_iter()
            .collect()
    }

    /// Ta partie d'avant : la plus récente de ton historique ou des parties
    /// vues en direct (le récap peut ne pas être encore arrivé).
    fn previous_match_id(&self, current: &str) -> Option<String> {
        let own = self
            .own
            .values()
            .filter(|m| m.match_id != current)
            .map(|m| (m.start_millis, m.match_id.as_str()))
            .max();
        let seen = self
            .seen
            .latest(current)
            .map(|m| (m.seen_millis, m.match_id.as_str()));
        own.into_iter().chain(seen).max().map(|(_, id)| id.to_string())
    }

    /// Déjà croisé ? Appelé seulement pour un joueur visible qui n'est pas toi.
    fn met(
        &self,
        puuid: &str,
        current: &str,
        party: &HashSet<String>,
        previous: Option<&str>,
    ) -> Option<Met> {
        if !self.settings.show_encounters || party.contains(puuid) {
            return None;
        }
        let mut met = self.seen.met(puuid, current)?;
        met.previous_game = previous == Some(met.last_match_id.as_str());
        Some(met)
    }

    /// Pseudo, rang et stats des joueurs donnés (jamais des joueurs masqués).
    async fn fill_players(&mut self, api: &RemoteApi, me: &str, visible: &[String]) {
        if visible.is_empty() {
            return;
        }
        // 1. Pseudos des joueurs visibles uniquement.
        match api.names(visible).await {
            Ok(entries) => {
                let names: HashMap<String, String> = entries
                    .into_iter()
                    .filter(|n| !n.game_name.is_empty())
                    .map(|n| (n.subject, format!("{}#{}", n.game_name, n.tag_line)))
                    .collect();
                for puuid in visible {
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
                for puuid in visible {
                    let load = Load::Failed(msg.clone());
                    self.update_player(puuid, |r| r.name = load);
                }
            }
        }

        // 2. Rang actuel, meilleur rang, rangs passés.
        let acts = self.acts(api).await;
        let acts = &acts;
        let mut ranks = futures::stream::iter(visible.iter().cloned())
            .map(|puuid| async move {
                let mmr = api.mmr(&puuid).await;
                (puuid, mmr)
            })
            .buffer_unordered(PARALLEL_REQUESTS);
        while let Some((puuid, mmr)) = ranks.next().await {
            let load = match mmr {
                Ok(mmr) => Load::Ready(stats::rank_info(&mmr, acts, puuid == me)),
                Err(e) => Load::Failed(format!("{e:#}")),
            };
            self.update_player(&puuid, |r| r.rank = load);
        }
        drop(ranks);

        // 3. Stats sur les dernières parties (nombre et mode réglables).
        for puuid in visible {
            let load = match self.player_stats(api, puuid).await {
                Ok(agg) => Load::Ready(agg),
                Err(e) => Load::Failed(format!("{e:#}")),
            };
            self.update_player(puuid, |r| r.stats = load);
        }
    }

    async fn player_stats(&mut self, api: &RemoteApi, puuid: &str) -> Result<PlayerStats> {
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
            self.last_match_of.clear();
        }
        let mut first_error = None;
        for (id, details) in fetched {
            match details {
                Ok(md) => {
                    self.summaries.insert(id, stats::live_lines(&md));
                }
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }

        match ids.first() {
            Some(id) => self.last_match_of.insert(puuid.to_string(), id.clone()),
            None => self.last_match_of.remove(puuid),
        };
        let recent: Vec<(String, stats::MatchLine)> = ids
            .iter()
            .filter_map(|id| self.summaries.get(id).and_then(|s| s.get(puuid)))
            .map(|l| (l.agent_id.clone(), l.line))
            .collect();
        let player = PlayerStats::new(recent);
        match first_error {
            Some(e) if player.overall.matches == 0 => Err(e),
            _ => Ok(player),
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
        // Parties inconnues, ou lues par une version qui en tirait moins d'infos.
        let missing: Vec<String> = ids
            .iter()
            .filter(|id| {
                self.own
                    .get(*id)
                    .is_none_or(|m| m.details_version < history::DETAILS_VERSION)
            })
            .cloned()
            .collect();
        let mut first_error = None;
        for (id, details) in fetch_details(api, missing).await {
            match details {
                Ok(md) => {
                    if let Some(mut m) = history::own_match(&md, me).map(|m| m.with_id(&id)) {
                        m.rr = self.own.get(&id).and_then(|old| old.rr);
                        self.own.insert(id.clone(), m);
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
        let acts = self.acts(api).await;
        match api.mmr(me).await {
            Ok(mmr) => self.own_rank = Some(stats::rank_info(&mmr, &acts, true)),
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
            let acts = self.acts(api).await;
            if let Ok(mmr) = api.mmr(me).await {
                self.own_rank = Some(stats::rank_info(&mmr, &acts, true));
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
            act: self.acts.as_ref().and_then(|a| a.active.clone()),
        };
        self.update(|s| s.own = own);
    }

    /// Les actes classés (gardés jusqu'au prochain redémarrage du jeu).
    async fn acts(&mut self, api: &RemoteApi) -> Acts {
        if let Some(acts) = &self.acts {
            return acts.clone();
        }
        match api.acts().await {
            Ok(acts) => {
                self.acts = Some(acts.clone());
                acts
            }
            Err(_) => Acts::default(),
        }
    }

    /// Une requête à GitHub : y a-t-il une version plus récente ?
    async fn check_update(&mut self) {
        if let Ok(Some(latest)) = latest_release(&self.http).await
            && is_newer(&latest, env!("CARGO_PKG_VERSION"))
        {
            self.update(|s| s.update = Some(latest));
        }
    }

    // ---------- État partagé avec l'interface ----------

    /// Hors partie : on vide le tableau (sans redessiner si rien ne change).
    fn idle(&mut self, status: &str) {
        self.current_match = None;
        self.current_pregame = None;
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

/// L'agent choisi par un joueur pendant la sélection.
struct Pick {
    puuid: String,
    agent_id: String,
    agent: String,
    locked: bool,
}

const RELEASES_API: &str = "https://api.github.com/repos/MasterBougli/valo-tracker/releases/latest";

/// Numéro de la dernière release publiée (sans le « v »).
async fn latest_release(http: &reqwest::Client) -> Result<Option<String>> {
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
    }
    let resp = http
        .get(RELEASES_API)
        // GitHub exige un User-Agent : le nom de l'app, rien d'autre.
        .header(reqwest::header::USER_AGENT, "valo-tracker")
        .send()
        .await?;
    if !resp.status().is_success() {
        return Ok(None);
    }
    let release: Release = resp.json().await?;
    Ok(Some(release.tag_name.trim_start_matches('v').to_string()))
}

/// `1.10.0` est plus récent que `1.9.3` ; `0.3` vaut `0.3.0`.
fn is_newer(candidate: &str, current: &str) -> bool {
    let parse = |v: &str| -> [u64; 3] {
        let mut out = [0; 3];
        // « 0.4.0-beta » : seuls les chiffres comptent.
        let core = v.trim().split(['-', '+']).next().unwrap_or_default();
        for (slot, part) in out.iter_mut().zip(core.split('.')) {
            *slot = part.parse().unwrap_or(0);
        }
        out
    };
    parse(candidate) > parse(current)
}

/// Les joueurs dont on peut charger les infos : jamais les joueurs masqués.
fn visible_puuids(players: &[PlayerRow]) -> Vec<String> {
    players
        .iter()
        .filter(|r| !r.hidden)
        .map(|r| r.puuid.clone())
        .collect()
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
    use crate::advanced::AdvancedLine;
    use crate::history::Outcome;
    use crate::stats::MatchLine;

    // `results` : V/D de la plus récente à la plus ancienne ; une partie sur
    // trois sur Omen, le reste sur l'agent du joueur.
    let stats = |agent: &str, results: &str, kills: u32, deaths: u32, assists: u32, hs: u32, body: u32| {
        let n = results.len() as u32;
        if n == 0 {
            return Load::Ready(PlayerStats::default());
        }
        let recent = results
            .chars()
            .enumerate()
            .map(|(i, r)| {
                let off_agent = i % 3 == 2;
                let agent_id = if off_agent { "omen".to_string() } else { agent.to_lowercase() };
                // Moins bon hors de son agent, pour que la colonne « Sur l'agent » varie.
                let line = MatchLine {
                    kills: if off_agent { kills / n * 2 / 3 } else { kills / n },
                    deaths: deaths / n,
                    assists: assists / n,
                    score: kills / n * 230 + assists / n * 50,
                    rounds: 21,
                    damage: f64::from(kills / n) * 140.0,
                    headshots: hs / n,
                    bodyshots: body / n,
                    legshots: body / n / 10,
                    won: r == 'V',
                };
                (agent_id, line)
            })
            .collect();
        Load::Ready(PlayerStats::new(recent))
    };
    let rank = |tier: u32, rr: i64, peak: Option<u32>, previous: Option<u32>, career: Option<u32>| {
        let peak_hidden = peak.is_none() && tier > 0;
        Rank {
            tier,
            ranked_rating: rr,
            peak_tier: peak,
            peak_hidden,
            previous_tier: if peak_hidden { None } else { previous },
            career_peak: if peak_hidden { None } else { career },
        }
    };
    let row = |team: &str, agent: &str, name: Option<&str>, level: Option<u32>, r: Option<Rank>, stats| {
        let hidden = name.is_none();
        PlayerRow {
            puuid: format!("{agent}-{team}"),
            team: team.to_string(),
            agent: agent.to_string(),
            agent_id: agent.to_lowercase(),
            agent_locked: true,
            is_me: name == Some("Moi#EUW"),
            hidden,
            account_level: level,
            met: None,
            group: None,
            name: name.map_or(Load::Hidden, |n| Load::Ready(n.to_string())),
            rank: r.map_or(Load::Hidden, Load::Ready),
            stats: if hidden { Load::Hidden } else { stats },
        }
    };

    // 40 parties perso pseudo-aléatoires mais reproductibles : 5 ce soir
    // (la session en cours), les autres espacées sur plusieurs jours.
    let maps = ["Ascent", "Bind", "Haven", "Lotus", "Sunset"];
    let agents = ["jett", "sova", "omen", "killjoy", "raze"];
    let now = history::now_millis();
    let mut seed = 7u64;
    let mut next = |max: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % max.max(1)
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
        let ago = if i < 5 { 1_200_000 + i * 2_700_000 } else { i * 18_000_000 };
        let clutches = next(4) as u32;
        let advanced = AdvancedLine {
            rounds: mine + theirs,
            first_kills: next(5) as u32,
            first_deaths: next(4) as u32,
            kast_rounds: (mine + theirs) * (60 + next(25) as u32) / 100,
            triple_kills: next(3) as u32,
            quadra_kills: u32::from(next(6) == 0),
            aces: u32::from(next(15) == 0),
            clutches,
            clutches_won: next(u64::from(clutches) + 1) as u32,
            plants: next(4) as u32,
            defuses: next(2) as u32,
        };
        matches.push(OwnMatch {
            match_id: format!("demo-{i}"),
            start_millis: now - ago - next(600_000),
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
            advanced: Some(advanced),
            details_version: history::DETAILS_VERSION,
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
    // Croisés : un coéquipier de ta partie d'avant, un adversaire d'il y a quelques jours.
    let met = |m: &OwnMatch, with: u32, against: u32, ally: bool, previous_game: bool| Met {
        with,
        against,
        last_ally: ally,
        last_millis: m.start_millis,
        last_match_id: m.match_id.clone(),
        last_map_id: m.map_id.clone(),
        previous_game,
    };
    let mut players = vec![
        row("Blue", "Jett", Some("Moi#EUW"), Some(87), Some(rank(9, 78, Some(10), Some(9), Some(11))), stats("jett", "VDDVD", 59, 67, 27, 34, 520)),
        row("Blue", "Sova", Some("Coéquipier#1234"), Some(212), Some(rank(14, 52, None, None, None)), stats("sova", "VVVDD", 82, 70, 31, 110, 380)),
        row("Blue", "Omen", None, None, None, Load::Hidden),
        row("Blue", "Killjoy", Some("Nouveau#FR"), Some(23), Some(rank(0, 0, None, Some(12), Some(13))), stats("killjoy", "", 0, 0, 0, 0, 0)),
        row("Blue", "Sage", Some("Lent#EUW"), None, Some(rank(10, 5, Some(11), Some(10), Some(12))), Load::Pending),
        row("Red", "Raze", Some("Adversaire#EUW"), Some(301), Some(rank(21, 34, Some(22), Some(20), Some(22))), stats("raze", "DDDVV", 101, 64, 22, 160, 300)),
        row("Red", "Reyna", None, None, None, Load::Hidden),
        row("Red", "Cypher", Some("Fusée#EUW"), Some(18), Some(rank(11, 40, Some(11), None, Some(11))), stats("cypher", "VVVVV", 118, 52, 30, 150, 240)),
        row("Red", "Breach", Some("Erreur#EUW"), Some(140), Some(rank(17, 90, Some(18), Some(17), Some(19))), Load::Failed("historique : HTTP 503".to_string())),
        row("Red", "Viper", None, None, None, Load::Hidden),
    ];
    players[1].met = Some(met(&matches[0], 1, 0, true, true));
    players[5].met = Some(met(&matches[23], 1, 2, false, false));
    // Toi et Lent dans le même groupe ; deux adversaires groupés.
    players[0].group = Some(0);
    players[4].group = Some(0);
    players[5].group = Some(1);
    players[8].group = Some(1);

    Snapshot {
        status: "Partie en cours".to_string(),
        error: None,
        game: Some(GameView {
            phase: Phase::InGame,
            match_id: "demo-live".to_string(),
            map_id: "/Game/Maps/Ascent/Ascent".to_string(),
            queue_id: "competitive".to_string(),
            map: "Ascent".to_string(),
            mode: "Compétition".to_string(),
            my_team: "Blue".to_string(),
            players,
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
                previous_tier: Some(current.tier_after.saturating_sub(1)),
                career_peak: Some(current.tier_after + 2),
            }),
            act: Some("demo-act".to_string()),
        },
        content: Arc::new(Content::demo()),
        update: None,
    }
}

/// La démo pendant la sélection d'agent : ton équipe seulement, agents en cours de choix.
#[cfg(debug_assertions)]
pub fn demo_agent_select(snap: &mut Snapshot) {
    snap.status = "Sélection d'agent".to_string();
    if let Some(game) = snap.game.as_mut() {
        game.phase = Phase::AgentSelect;
        game.match_id = "demo-pregame".to_string();
        let my_team = game.my_team.clone();
        game.players.retain(|r| r.team == my_team);
        for (i, row) in game.players.iter_mut().enumerate() {
            match i {
                3 => row.agent_locked = false, // survole un agent
                4 => {
                    // N'a encore rien choisi.
                    row.agent.clear();
                    row.agent_id.clear();
                    row.agent_locked = false;
                }
                _ => {}
            }
        }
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
            assert_eq!(row.met, None);
        }
    }

    #[test]
    fn demo_agent_select_shows_only_my_team() {
        let mut snap = demo_snapshot();
        demo_agent_select(&mut snap);
        let game = snap.game.unwrap();
        assert_eq!(game.phase, Phase::AgentSelect);
        assert!(game.players.iter().all(|r| r.team == game.my_team));
    }

    #[test]
    fn newer_versions() {
        assert!(is_newer("0.3.0", "0.2.0"));
        assert!(is_newer("1.10.0", "1.9.3"));
        assert!(!is_newer("0.3", "0.3.0"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
        assert!(!is_newer("0.3.0-beta", "0.3.0"));
    }

    #[test]
    fn previous_match_prefers_the_most_recent_source() {
        let (mut tracker, _) = tracker();
        let mut own = demo_snapshot().own.matches.as_ref().clone();
        own.truncate(2);
        let latest_own = own[0].clone();
        tracker.own = own.into_iter().map(|m| (m.match_id.clone(), m)).collect();
        assert_eq!(tracker.previous_match_id("now").as_deref(), Some(latest_own.match_id.as_str()));
        // Une partie vue en direct après, dont le récap n'est pas encore arrivé.
        tracker.seen.record(encounters::SeenMatch {
            match_id: "just-played".to_string(),
            seen_millis: latest_own.start_millis + 3_600_000,
            map_id: String::new(),
            allies: vec!["p".to_string()],
            opponents: Vec::new(),
        });
        assert_eq!(tracker.previous_match_id("now").as_deref(), Some("just-played"));
        let met = tracker.met("p", "now", &HashSet::new(), Some("just-played")).unwrap();
        assert!(met.previous_game && met.last_ally);
        // Ton groupe n'est jamais signalé.
        let party: HashSet<String> = ["p".to_string()].into();
        assert_eq!(tracker.met("p", "now", &party, None), None);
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

    /// Ton groupe et la sélection d'agent : n'affiche que des nombres.
    #[test]
    #[ignore]
    fn live_party_and_pregame() {
        runtime().block_on(async {
            let lock = Lockfile::read().unwrap().expect("Riot Client non lancé");
            let ent = LocalApi::new(&lock).unwrap().entitlements().await.unwrap();
            let log = local::read_shooter_log().expect("log VALORANT absent");
            let dep = Deployment::from_log(&log).expect("région absente du log");
            let version = local::client_version_from_log(&log).expect("version absente du log");
            let (tracker, _) = tracker();
            let api = RemoteApi::new(tracker.http.clone(), &dep, &version, &ent).unwrap();
            match api.party_members(&ent.subject).await {
                Ok(members) => println!(
                    "groupe : {} membre(s), toi compris : {}",
                    members.len(),
                    members.contains(&ent.subject)
                ),
                Err(e) => println!("groupe : erreur {e:#}"),
            }
            match api.pregame_match_id(&ent.subject).await {
                Ok(Some(id)) => match api.pregame_match(&id).await {
                    Ok(Some(pre)) => {
                        let team = pre.ally_team.as_ref();
                        println!(
                            "sélection d'agent : {} joueur(s) dans ton équipe, {} masqué(s), {} verrouillé(s)",
                            team.map_or(0, |t| t.players.len()),
                            team.map_or(0, |t| t.players.iter().filter(|p| p.is_incognito()).count()),
                            team.map_or(0, |t| t.players.iter().filter(|p| p.is_locked()).count()),
                        );
                    }
                    other => println!("sélection d'agent : {:?}", other.map(|p| p.is_some()).map_err(|e| format!("{e:#}"))),
                },
                Ok(None) => println!("sélection d'agent : aucune en cours"),
                Err(e) => println!("sélection d'agent : erreur {e:#}"),
            }
        });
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
                    "rang: {} · meilleur: {:?} · acte précédent: {:?} · depuis 2022: {:?}",
                    content::tier_name(r.tier),
                    r.peak_tier.map(content::tier_name),
                    r.previous_tier.map(content::tier_name),
                    r.career_peak.map(content::tier_name)
                );
            }
            if let Some(acts) = &tracker.acts {
                println!("actes depuis 2022: {} · acte en cours connu: {}", acts.history.len(), acts.active.is_some());
            }
            let mut adv = crate::advanced::AdvancedLine::default();
            let with_adv: Vec<_> = own.matches.iter().filter_map(|m| m.advanced).collect();
            for a in &with_adv {
                adv.add(a);
            }
            println!(
                "stats avancées: {} parties · {} manches · FK {} / FD {} · KAST {:?} · clutchs {}/{} · 3K {} · spikes {}/{}",
                with_adv.len(), adv.rounds, adv.first_kills, adv.first_deaths,
                adv.kast_percent().map(|k| k.round()), adv.clutches_won, adv.clutches,
                adv.triple_kills, adv.plants, adv.defuses
            );
            if let Some(session) = history::session(&own.matches, history::now_millis()) {
                println!("session: {} parties", session.games);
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
