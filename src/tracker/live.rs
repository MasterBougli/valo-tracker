//! Sélection d'agent et partie en cours : joueurs, rangs, stats, groupes, croisés.

use super::*;

impl Tracker {
    /// Sélection d'agent : ton équipe seulement (le serveur ne donne pas les
    /// adversaires, et on ne les demande pas).
    pub(super) async fn agent_select(&mut self, api: &RemoteApi, me: &str, match_id: &str) -> Result<()> {
        let team = api
            .pregame_match(match_id)
            .await?
            .and_then(|pre| pre.ally_team.map(|team| (pre.map_id, pre.queue_id, pre.provisioning_flow, team)));
        let Some((map_id, queue_id, flow, team)) = team else {
            // Sélection terminée ou annulée entre deux requêtes.
            self.idle(t!("En attente d'une partie…", "Waiting for a match…"));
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
            s.status = t!("Sélection d'agent", "Agent select").to_string();
            s.error = None;
            s.game = Some(view);
        });
        self.fill_players(api, me, &visible).await;
        self.assign_groups(&party);
        Ok(())
    }

    pub(super) fn agent_label(&self, character_id: &str) -> String {
        if character_id.is_empty() {
            String::new()
        } else {
            self.content.agent_name(character_id)
        }
    }

    /// Met à jour les agents choisis, sans redessiner si rien n'a changé.
    pub(super) fn update_picks(&self, picks: &[Pick]) {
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

    pub(super) async fn load_match(&mut self, api: &RemoteApi, me: &str, match_id: &str) -> Result<()> {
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
                t!("Champ de tir", "Shooting range").to_string()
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
            s.status = t!("Partie en cours", "Live match").to_string();
            s.error = None;
            s.game = Some(view);
        });
        self.fill_players(api, me, &to_load).await;
        self.assign_groups(&party);
        Ok(())
    }

    /// Groupes probables parmi les joueurs visibles : ton groupe (connu
    /// exactement) et les joueurs qui étaient groupés dans leur dernière partie.
    pub(super) fn assign_groups(&self, party: &HashSet<String>) {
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
    pub(super) async fn party(&self, api: &RemoteApi, me: &str) -> HashSet<String> {
        api.party_members(me)
            .await
            .unwrap_or_default()
            .into_iter()
            .collect()
    }

    /// Ta partie d'avant : la plus récente de ton historique ou des parties
    /// vues en direct (le récap peut ne pas être encore arrivé).
    pub(super) fn previous_match_id(&self, current: &str) -> Option<String> {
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
    pub(super) fn met(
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
    pub(super) async fn fill_players(&mut self, api: &RemoteApi, me: &str, visible: &[String]) {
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
                        .unwrap_or_else(|| Load::Failed(t!("pseudo introuvable", "name not found").to_string()));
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

    pub(super) async fn player_stats(&mut self, api: &RemoteApi, puuid: &str) -> Result<PlayerStats> {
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
}

/// L'agent choisi par un joueur pendant la sélection.
pub(super) struct Pick {
    puuid: String,
    agent_id: String,
    agent: String,
    locked: bool,
}

/// Les joueurs dont on peut charger les infos : jamais les joueurs masqués.
pub(super) fn visible_puuids(players: &[PlayerRow]) -> Vec<String> {
    players
        .iter()
        .filter(|r| !r.hidden)
        .map(|r| r.puuid.clone())
        .collect()
}

pub(super) async fn fetch_details(api: &RemoteApi, ids: Vec<String>) -> Vec<(String, Result<MatchDetails>)> {
    futures::stream::iter(ids)
        .map(|id| async move {
            let details = api.match_details(&id).await;
            (id, details)
        })
        .buffer_unordered(PARALLEL_REQUESTS)
        .collect()
        .await
}
