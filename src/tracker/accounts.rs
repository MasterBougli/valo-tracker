//! Tes comptes : mise à jour de la liste (voir [`crate::accounts`]).
//!
//! Le niveau et les sanctions ne sont demandés que pour le compte connecté.
//! Pour tes autres comptes : le pseudo et le rang, comme pour n'importe quel
//! joueur visible d'une partie (badge d'acte caché respecté).
//!
//! Le login n'est lu que si l'option est cochée, et seulement pour le compte
//! connecté. Il reste en mémoire ici : c'est la fenêtre qui le range, chiffré,
//! avec tes notes (voir [`crate::logins`]).

use super::*;
use crate::accounts as store;

/// Tes autres comptes changent peu : une mise à jour toutes les 30 minutes suffit.
const ACCOUNTS_EVERY: Duration = Duration::from_secs(30 * 60);

/// Le Riot Client répond d'habitude en quelques millisecondes. S'il se tait, le
/// suivi de la partie n'attend pas plus.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(1);

impl Tracker {
    /// Au démarrage : la liste gardée sur le disque et les comptes trouvés sur
    /// ce PC, sans aucune requête.
    pub(super) fn load_accounts(&mut self) {
        self.load_saved_accounts();
        if store::merge_local(&mut self.accounts, &store::local_accounts()) {
            self.save_accounts();
        }
        self.publish_accounts(false, None);
    }

    /// La liste gardée sur le disque. Un compte retiré ne garde aucun fichier : la
    /// 0.5.0 les laissait en place, et un effacement a pu échouer.
    pub(super) fn load_saved_accounts(&mut self) {
        self.accounts = store::load();
        for account in self.accounts.iter().filter(|a| a.removed) {
            history::clear(&account.puuid);
            SeenLog::clear(&account.puuid);
        }
    }

    /// Un compte est connecté au Riot Client : il passe en tête de liste.
    pub(super) fn connect_account(&mut self, me: &str, shard: &str) {
        if self.accounts_connected.as_deref() == Some(me) {
            return;
        }
        self.accounts_connected = Some(me.to_string());
        store::connect(&mut self.accounts, me, shard);
        // Tout de suite : encore noté « retiré » au prochain lancement, il perdrait
        // son login et ta note.
        self.save_accounts();
        // Autre compte que la dernière fois : son niveau et ses sanctions sont à lire.
        if self.accounts_refreshed_for.as_deref() != Some(me) {
            self.want_accounts_refresh = true;
        }
        self.publish_accounts(false, None);
    }

    /// Riot Client fermé ou déconnecté.
    pub(super) fn disconnect_account(&mut self) {
        if self.accounts_connected.take().is_some() {
            self.publish_accounts(false, None);
        }
    }

    /// Lit le login du compte connecté, une fois par connexion.
    pub(super) async fn read_login(&mut self, local: &LocalApi, me: &str) {
        if !self.login_wanted(me) {
            return;
        }
        // Celui du compte d'avant ne sert plus.
        self.forget_login();
        let problem = match tokio::time::timeout(LOGIN_TIMEOUT, local.login_of(me)).await {
            Ok(Ok(Some(login))) => {
                self.login = Some((me.to_string(), login));
                self.update(|s| s.accounts.login = self.login.clone());
                return;
            }
            Ok(Ok(None)) => "réponse sans login pour ce compte".to_string(),
            // Sans ses causes (`{e:#}`), qui pourraient citer la réponse.
            Ok(Err(e)) => e.to_string(),
            Err(_) => "pas de réponse".to_string(),
        };
        // Pas grave : nouvel essai au prochain passage. Le journal ne note pas deux
        // fois de suite la même erreur.
        crate::journal::error(&format!("Login : {problem}"));
    }

    /// Pas celui d'un compte retiré de la liste, jusqu'à ce qu'il y revienne.
    pub(super) fn login_wanted(&self, me: &str) -> bool {
        self.remember_logins
            && self.login.as_ref().is_none_or(|(id, _)| id != me)
            && !self.accounts.iter().any(|a| a.removed && a.puuid == me)
    }

    /// Option décochée, compte déconnecté ou changé.
    pub(super) fn forget_login(&mut self) {
        if self.login.take().is_some() {
            self.update(|s| s.accounts.login = None);
        }
    }

    pub(super) fn accounts_due(&self) -> bool {
        self.want_accounts_refresh
            || self.accounts_refreshed.is_none_or(|t| t.elapsed() >= ACCOUNTS_EVERY)
    }

    pub(super) async fn refresh_accounts(&mut self, api: &RemoteApi, me: &str, shard: &str) {
        self.want_accounts_refresh = false;
        self.accounts_refreshed = Some(Instant::now());
        self.accounts_refreshed_for = Some(me.to_string());
        store::merge_local(&mut self.accounts, &store::local_accounts());
        store::connect(&mut self.accounts, me, shard);
        self.publish_accounts(true, None);

        let now = history::now_millis();
        let mut first_error: Option<anyhow::Error> = None;

        // Le compte connecté : niveau et sanctions, que lui seul peut lire.
        let level = api.account_level(me).await;
        let penalties = api.penalties().await;
        let account = store::connect(&mut self.accounts, me, shard);
        match level {
            Ok(level) => account.level = level.or(account.level),
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
        match penalties {
            Ok(resp) => {
                account.penalties = store::penalties_from(&resp);
                account.seen_at = Some(now);
            }
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }

        // Pseudos et rangs des comptes de cette région : une requête pour tous
        // les pseudos, puis une par rang.
        let ids: Vec<String> = self
            .accounts
            .iter()
            .filter(|a| !a.removed && a.shard == shard)
            .map(|a| a.puuid.clone())
            .collect();
        match api.names(&ids).await {
            Ok(names) => {
                for n in names.iter().filter(|n| !n.game_name.is_empty()) {
                    if let Some(a) = self.accounts.iter_mut().find(|a| a.puuid == n.subject) {
                        a.name = Some(format!("{}#{}", n.game_name, n.tag_line));
                    }
                }
            }
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
        let acts = self.acts(api).await;
        for id in &ids {
            match api.mmr(id).await {
                Ok(mmr) => {
                    let rank = stats::rank_info(&mmr, &acts, id == me);
                    if let Some(a) = self.accounts.iter_mut().find(|a| &a.puuid == id) {
                        a.rank = Some(rank);
                        a.rank_at = Some(now);
                    }
                }
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }

        self.accounts_refreshed_at = Some(now);
        self.save_accounts();
        self.publish_accounts(false, first_error.map(|e| format!("{e:#}")));
    }

    /// Retire un compte de la liste et efface tout ce qui en est gardé ici. Son login
    /// et ta note, c'est la fenêtre qui les efface.
    pub(super) fn remove_account(&mut self, puuid: &str) {
        store::remove(&mut self.accounts, puuid);
        self.save_accounts();
        history::clear(puuid);
        SeenLog::clear(puuid);
        self.login.take_if(|(id, _)| id == puuid);
        // Connecté pendant que la question était posée : il reviendra au prochain passage.
        self.accounts_connected.take_if(|id| id == puuid);
        if self.accounts_refreshed_for.as_deref() == Some(puuid) {
            // S'il se reconnecte, tout est à relire.
            self.accounts_refreshed_for = None;
        }
        if self.own_puuid.as_deref() == Some(puuid) {
            // Le dernier connecté : ses parties sont encore affichées, et seraient réécrites.
            self.own_puuid = None;
            self.own.clear();
            self.own_rank = None;
            self.seen = SeenLog::default();
            self.publish_own(None, false);
        }
        self.update(|s| {
            // Le résumé de sa dernière partie.
            s.recap.take_if(|r| !self.own.contains_key(&r.record.match_id));
        });
        self.publish_accounts(false, None);
    }

    pub(super) fn restore_accounts(&mut self) {
        store::restore_all(&mut self.accounts);
        self.want_accounts_refresh = true;
        self.save_accounts();
        self.publish_accounts(false, None);
    }

    fn save_accounts(&self) {
        if let Err(e) = store::save(&self.accounts) {
            crate::journal::error(&format!("Comptes : {e:#}"));
        }
    }

    fn publish_accounts(&self, loading: bool, error: Option<String>) {
        if let Some(e) = &error {
            crate::journal::error(&format!("Comptes : {e}"));
        }
        let connected = self.accounts_connected.clone();
        let view = AccountsView {
            list: Arc::new(store::visible(&self.accounts, connected.as_deref())),
            login: self.login.clone(),
            connected,
            removed: self.accounts.iter().filter(|a| a.removed).map(|a| a.puuid.clone()).collect(),
            loading,
            error,
            refreshed_at: self.accounts_refreshed_at,
        };
        self.update(|s| s.accounts = view);
    }
}
