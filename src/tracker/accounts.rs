//! Tes comptes : mise à jour de la liste (voir [`crate::accounts`]).
//!
//! Le niveau et les sanctions ne sont demandés que pour le compte connecté.
//! Pour tes autres comptes : le pseudo et le rang, comme pour n'importe quel
//! joueur visible d'une partie (badge d'acte caché respecté).

use super::*;
use crate::accounts as store;

/// Tes autres comptes changent peu : une mise à jour toutes les 30 minutes suffit.
const ACCOUNTS_EVERY: Duration = Duration::from_secs(30 * 60);

impl Tracker {
    /// Au démarrage : la liste gardée sur le disque et les comptes trouvés sur
    /// ce PC, sans aucune requête.
    pub(super) fn load_accounts(&mut self) {
        self.accounts = store::load();
        if store::merge_local(&mut self.accounts, &store::local_accounts()) {
            self.save_accounts();
        }
        self.publish_accounts(false, None);
    }

    /// Un compte est connecté au Riot Client : il passe en tête de liste.
    pub(super) fn connect_account(&mut self, me: &str, shard: &str) {
        if self.accounts_connected.as_deref() == Some(me) {
            return;
        }
        self.accounts_connected = Some(me.to_string());
        store::connect(&mut self.accounts, me, shard);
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

    pub(super) fn remove_account(&mut self, puuid: &str) {
        store::remove(&mut self.accounts, puuid);
        self.save_accounts();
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
            connected,
            removed: self.accounts.iter().filter(|a| a.removed).count(),
            loading,
            error,
            refreshed_at: self.accounts_refreshed_at,
        };
        self.update(|s| s.accounts = view);
    }
}
