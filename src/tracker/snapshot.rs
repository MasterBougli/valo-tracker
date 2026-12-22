//! Ce que le fil de fond publie pour la fenêtre : partie, joueurs, historique.

use super::*;

/// Demandes de l'interface au thread de fond.
pub enum Command {
    Settings(Settings),
    RefreshHistory,
    ClearHistoryCache,
    /// Tes manches d'une de tes parties.
    MatchDetail(String),
    /// Vérifier tout de suite s'il y a une nouvelle version.
    CheckUpdate,
    /// Mettre à jour la liste de tes comptes.
    RefreshAccounts,
    /// « Retenir mes logins » : faut-il demander celui du compte connecté ?
    RememberLogins(bool),
    /// Retirer un compte de la liste (son PUUID) et effacer ce qui en est gardé.
    RemoveAccount(String),
    /// Remettre dans la liste les comptes retirés.
    RestoreAccounts,
}

/// Tes comptes, pour l'onglet « Mes comptes ».
#[derive(Debug, Clone, Default)]
pub struct AccountsView {
    /// Le compte connecté d'abord, puis du plus récemment utilisé au plus ancien.
    pub list: Arc<Vec<Account>>,
    /// PUUID du compte connecté au Riot Client, s'il y en a un.
    pub connected: Option<String>,
    /// PUUID et login du compte connecté, seulement si tu as demandé de le retenir.
    /// La fenêtre le range avec tes notes (voir `logins`).
    pub login: Option<(String, Login)>,
    /// PUUID des comptes retirés de la liste : plus rien n'en est gardé.
    pub removed: Vec<String>,
    pub loading: bool,
    pub error: Option<String>,
    /// Dernière mise à jour réussie ou non (millisecondes depuis 1970).
    pub refreshed_at: Option<u64>,
}

/// Où en est la vérification des mises à jour.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum UpdateCheck {
    #[default]
    NotChecked,
    Checking,
    /// `at` : quand (millisecondes depuis 1970).
    UpToDate { at: u64 },
    Available { version: String, at: u64 },
    Failed { error: String, at: u64 },
}

impl UpdateCheck {
    /// La nouvelle version, s'il y en a une.
    pub fn available(&self) -> Option<&str> {
        match self {
            UpdateCheck::Available { version, .. } => Some(version),
            _ => None,
        }
    }
}

/// Le détail d'une de tes parties, manche par manche.
#[derive(Debug, Clone)]
pub struct DetailView {
    pub match_id: String,
    pub loading: bool,
    pub error: Option<String>,
    /// `None` une fois chargé : mode sans manches (combat à mort…).
    pub rounds: Option<Breakdown>,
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
    pub(super) fn initial(hidden: bool) -> Self {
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
    pub(super) fn new(puuid: &str, team: &str, is_me: bool, hidden: bool) -> Self {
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
    pub(super) fn is_complete(&self) -> bool {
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
    pub accounts: AccountsView,
    pub content: Arc<Content>,
    /// Dernière vérification d'une nouvelle version sur GitHub.
    pub update: UpdateCheck,
    pub detail: Option<DetailView>,
    /// Augmente quand de nouvelles images du jeu sont arrivées sur le disque.
    pub images_version: u32,
}

pub type Shared = Arc<Mutex<Snapshot>>;

pub type Notify = Box<dyn Fn() + Send>;
