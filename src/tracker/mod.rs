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

use crate::accounts::Account;
use crate::advanced::{self, Breakdown};
use crate::content::{self, Content};
use crate::encounters::{self, Met, Seat, SeenLog};
use crate::history::{self, OwnMatch, RrChange};
use crate::logins::Login;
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

mod accounts;
mod assets;
#[cfg(debug_assertions)]
mod demo;
mod live;
mod own;
mod snapshot;
mod update;

#[cfg(debug_assertions)]
pub use demo::{demo_agent_select, demo_detail, demo_logins, demo_snapshot};
use live::*;
pub use snapshot::*;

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
    /// Partie dont le détail est demandé, et détails déjà lus (en mémoire seulement).
    want_detail: Option<String>,
    details: HashMap<String, Option<Breakdown>>,
    last_update_check: Option<Instant>,
    want_update_check: bool,
    images_started: bool,
    images_task: Option<tokio::task::JoinHandle<()>>,
    /// Tes comptes vus sur ce PC (voir `accounts`).
    accounts: Vec<Account>,
    accounts_connected: Option<String>,
    accounts_refreshed: Option<Instant>,
    accounts_refreshed_at: Option<u64>,
    /// Compte connecté lors de la dernière mise à jour.
    accounts_refreshed_for: Option<String>,
    want_accounts_refresh: bool,
    /// « Retenir mes logins » est cochée : c'est la fenêtre qui le dit.
    remember_logins: bool,
    /// PUUID et login du compte connecté (en mémoire seulement).
    login: Option<(String, Login)>,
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
            want_detail: None,
            details: HashMap::new(),
            last_update_check: None,
            want_update_check: false,
            images_started: false,
            images_task: None,
            accounts: Vec::new(),
            accounts_connected: None,
            accounts_refreshed: None,
            accounts_refreshed_at: None,
            accounts_refreshed_for: None,
            want_accounts_refresh: false,
            remember_logins: false,
            login: None,
        })
    }

    pub async fn run(mut self) {
        self.load_accounts();
        loop {
            while let Ok(cmd) = self.commands.try_recv() {
                self.handle(cmd);
            }
            self.maybe_check_update().await;
            self.ensure_images();
            if let Err(e) = self.cycle().await {
                // La version du jeu a peut-être changé (patch) : on la redétectera.
                self.env = None;
                let msg = format!("{e:#}");
                crate::journal::error(&msg);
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
            Command::CheckUpdate => self.want_update_check = true,
            Command::RefreshAccounts => self.want_accounts_refresh = true,
            Command::RememberLogins(remember) => {
                self.remember_logins = remember;
                if !remember {
                    self.forget_login();
                }
            }
            Command::RemoveAccount(puuid) => self.remove_account(&puuid),
            Command::RestoreAccounts => self.restore_accounts(),
            Command::MatchDetail(id) => {
                let cached = self.details.get(&id).cloned();
                let loading = cached.is_none();
                if loading {
                    self.want_detail = Some(id.clone());
                }
                self.update(|s| {
                    s.detail = Some(DetailView {
                        match_id: id,
                        loading,
                        error: None,
                        rounds: cached.flatten(),
                    })
                });
            }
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
            self.forget_login();
            self.disconnect_account();
            self.idle(t!("Riot Client non lancé.", "Riot Client is not running."));
            return Ok(());
        };
        let local = LocalApi::new(&lock)?;
        let Ok(ent) = local.entitlements().await else {
            self.forget_login();
            self.disconnect_account();
            self.idle(t!("Connecte-toi au Riot Client.", "Sign in to the Riot Client."));
            return Ok(());
        };
        // En premier : ni la région ni le jeu ne sont nécessaires, et tu passes
        // peut-être vite d'un compte à l'autre pour lire tous leurs logins.
        self.read_login(&local, &ent.subject).await;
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
            // Sans région, rien ne peut être lu : aucun compte n'est donné comme connecté.
            self.disconnect_account();
            self.idle(if running {
                t!("Détection de la région…", "Detecting the region…")
            } else {
                t!("VALORANT n'est pas lancé.", "VALORANT is not running.")
            });
            return Ok(());
        };
        let api = RemoteApi::new(self.http.clone(), &env.deployment, &env.client_version, &ent)?;
        let shard = env.deployment.shard.clone();
        let me = ent.subject.clone();
        self.ensure_account(&me);
        self.connect_account(&me, &shard);
        self.ensure_content().await;
        if let Some(id) = self.want_detail.take() {
            self.load_detail(&api, &me, &id).await;
        }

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
            if self.accounts_due() {
                self.refresh_accounts(&api, &me, &shard).await;
            }
            self.idle(if running {
                t!("En attente d'une partie…", "Waiting for a match…")
            } else {
                t!("VALORANT n'est pas lancé.", "VALORANT is not running.")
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

    fn idle(&mut self, status: &str) {
        self.current_match = None;
        self.current_pregame = None;
        if let Some(id) = self.want_detail.take() {
            // Pas de Riot Client : impossible de lire la partie.
            self.update(|s| {
                s.detail = Some(DetailView {
                    match_id: id,
                    loading: false,
                    error: Some(
                        t!(
                            "Lance le Riot Client pour voir le détail d'une partie.",
                            "Start the Riot Client to see a match's rounds."
                        )
                        .to_string(),
                    ),
                    rounds: None,
                })
            });
        }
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

#[cfg(test)]
mod tests;
