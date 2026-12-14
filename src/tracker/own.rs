//! Ton historique : tes parties, ton rang, le récap et le détail d'une partie.

use super::*;

impl Tracker {
    // ---------- Historique perso ----------

    pub(super) async fn refresh_own(&mut self, api: &RemoteApi, me: &str) {
        self.want_own_refresh = false;
        self.update(|s| {
            s.own.loading = true;
            s.own.error = None;
        });
        let result = self.load_own(api, me).await;
        self.publish_own(result.err().map(|e| format!("{e:#}")), false);
    }

    pub(super) async fn load_own(&mut self, api: &RemoteApi, me: &str) -> Result<()> {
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
    pub(super) async fn try_recap(&mut self, api: &RemoteApi, me: &str) {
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

    pub(super) fn save_own(&mut self, me: &str) {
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

    pub(super) fn publish_own(&mut self, error: Option<String>, loading: bool) {
        if let Some(e) = &error {
            crate::journal::error(&format!("Historique : {e}"));
        }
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
    pub(super) async fn acts(&mut self, api: &RemoteApi) -> Acts {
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

    // ---------- État partagé avec l'interface ----------

    /// Hors partie : on vide le tableau (sans redessiner si rien ne change).
    /// Une seule requête : les détails de la partie, dont on ne garde que tes manches.
    pub(super) async fn load_detail(&mut self, api: &RemoteApi, me: &str, match_id: &str) {
        let result = api.match_details(match_id).await;
        let (rounds, error) = match result {
            Ok(md) => {
                let rounds = advanced::breakdown(&md, me);
                self.details.insert(match_id.to_string(), rounds.clone());
                (rounds, None)
            }
            Err(e) => {
                let msg = format!("{e:#}");
                crate::journal::error(&format!("Détail d'une partie : {msg}"));
                (None, Some(msg))
            }
        };
        let id = match_id.to_string();
        self.update(|s| {
            // Pas si une autre partie a été demandée entre-temps.
            if s.detail.as_ref().is_some_and(|d| d.match_id == id) {
                s.detail = Some(DetailView {
                    match_id: id,
                    loading: false,
                    error,
                    rounds,
                });
            }
        });
    }
}
