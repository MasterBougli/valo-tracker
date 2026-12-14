//! Onglet « Partie en cours » : le tableau des joueurs et les cartes de la sélection d'agent.

use super::*;

pub(super) fn full_columns() -> [&'static str; 10] {
    [
        t!("Agent", "Agent"),
        t!("Joueur", "Player"),
        t!("Rang", "Rank"),
        t!("Meilleur", "Peak"),
        "K / D / A",
        "K/D",
        "%HS",
        "ACS",
        t!("Victoires", "Wins"),
        t!("Sur l'agent", "On agent"),
    ]
}

pub(super) fn compact_columns() -> [&'static str; 5] {
    [t!("Agent", "Agent"), t!("Joueur", "Player"), t!("Rang", "Rank"), "K/D", "%HS"]
}

/// Taille des portraits d'agents et des insignes de rang dans le tableau.
const ICON: f32 = 22.0;

/// En haut de la partie : le bandeau de la carte, son nom, le mode, et les
/// rôles de chaque équipe.
fn map_header(ui: &mut Ui, game: &GameView, sections: &[(&str, Vec<&PlayerRow>)], content: &Content) {
    ui.horizontal(|ui| {
        map_banner(ui, content, &game.map_id, vec2(228.0, 50.0), 6);
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&game.map).strong().size(18.0));
                ui.label(RichText::new(&game.mode).weak());
                if game.phase == Phase::AgentSelect {
                    ui.label(RichText::new(t!("· Sélection d'agent", "· Agent select")).weak());
                }
            });
            for (title, rows) in sections {
                roles_line(ui, title, rows, content);
            }
        });
    });
    ui.add_space(8.0);
}

/// « Ton équipe : 2 duellistes, 1 sentinelle… », en icônes si les images sont là.
fn roles_line(ui: &mut Ui, title: &str, rows: &[&PlayerRow], content: &Content) {
    // Dans l'ordre habituel du jeu.
    const ORDER: [&str; 4] = ["Duelliste", "Initiateur", "Contrôleur", "Sentinelle"];
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for r in rows.iter().filter(|r| !r.agent_id.is_empty()) {
        if let Some(role) = content.agent_role(&r.agent_id) {
            match counts.iter_mut().find(|(name, _)| *name == role) {
                Some(entry) => entry.1 += 1,
                None => counts.push((role, 1)),
            }
        }
    }
    if counts.is_empty() {
        return;
    }
    counts.sort_by_key(|(role, _)| ORDER.iter().position(|o| o == role).unwrap_or(ORDER.len()));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(RichText::new(title).small().weak());
        for (role, n) in counts {
            ui.add_space(4.0);
            if role_icon(ui, role, 14.0) {
                ui.label(RichText::new(n.to_string()).small());
            } else {
                let plural = if n > 1 { "s" } else { "" };
                ui.label(RichText::new(format!("{n} {}{plural}", role_label(role))).small());
            }
        }
    });
}

impl TrackerApp {
    pub(super) fn live_tab(&mut self, ui: &mut Ui, snap: &Snapshot) {
        let Some(game) = &snap.game else {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| ui.label(RichText::new(&snap.status).size(16.0)));
            if let Some(session) = history::session(&snap.own.matches, history::now_millis()) {
                ui.add_space(6.0);
                ui.vertical_centered(|ui| ui.label(RichText::new(session_text(&session)).weak()));
            }
            if let Some((goal, _)) = goal_lines(&snap.own) {
                ui.vertical_centered(|ui| ui.label(RichText::new(goal).weak()));
            }
            let recap = snap
                .recap
                .as_ref()
                .filter(|r| self.recap_hidden.as_deref() != Some(r.record.match_id.as_str()));
            if let Some(recap) = recap {
                ui.add_space(24.0);
                let hide = recap_card(ui, recap, &snap.content);
                if hide {
                    self.recap_hidden = Some(recap.record.match_id.clone());
                }
            }
            return;
        };
        // Le tableau complet défile aussi de côté si la fenêtre est étroite.
        egui::ScrollArea::both().show(ui, |ui| self.show_game(ui, game, snap));
    }

    pub(super) fn show_game(&self, ui: &mut Ui, game: &GameView, snap: &Snapshot) {
        let mut teams: Vec<&str> = game.players.iter().map(|p| p.team.as_str()).collect();
        teams.dedup();
        let all: Vec<&PlayerRow> = game.players.iter().collect();
        let sections: Vec<(&str, Vec<&PlayerRow>)> = if game.phase == Phase::AgentSelect {
            vec![(t!("Ton équipe", "Your team"), all)]
        } else if teams.len() > 2 {
            // Combat à mort : chacun pour soi.
            vec![(t!("Joueurs", "Players"), all)]
        } else {
            let (mine, others) = all.into_iter().partition(|p| p.team == game.my_team);
            vec![(t!("Ton équipe", "Your team"), mine), (t!("Adversaires", "Opponents"), others)]
        };
        let compact_cols = compact_columns();
        let full_cols = full_columns();
        let columns: &[&str] = if self.settings.compact {
            &compact_cols
        } else {
            &full_cols
        };

        map_header(ui, game, &sections, &snap.content);
        if game.phase == Phase::AgentSelect {
            map_card(ui, game, &snap.own.matches, &snap.content);
            ui.add_space(10.0);
        }
        // Une seule grille pour que les colonnes des deux équipes restent alignées.
        egui::Grid::new("players")
            .num_columns(columns.len())
            // Assez serré pour que les rangs longs (« Immortel 3 · 316 RR ») tiennent
            // dans la fenêtre par défaut.
            .spacing([12.0, 6.0])
            .min_col_width(32.0)
            .show(ui, |ui| {
                for (title, rows) in sections.iter().filter(|(_, rows)| !rows.is_empty()) {
                    ui.label(RichText::new(*title).strong().size(15.0));
                    ui.end_row();
                    for c in columns {
                        ui.label(RichText::new(*c).weak());
                    }
                    ui.end_row();
                    for row in rows {
                        self.player_row(ui, row, game, snap);
                        ui.end_row();
                    }
                }
            });
        if game.phase == Phase::AgentSelect {
            ui.add_space(10.0);
            ui.label(
                RichText::new(t!(
                    "Les adversaires s'afficheront au début de la partie.",
                    "Opponents will show up when the match starts."
                ))
                    .small()
                    .weak(),
            );
        }
    }

    pub(super) fn player_row(&self, ui: &mut Ui, r: &PlayerRow, game: &GameView, snap: &Snapshot) {
        let compact = self.settings.compact;
        if r.agent.is_empty() {
            ui.label(RichText::new("…").weak())
                .on_hover_text(t!("N'a pas encore choisi d'agent.", "Has not picked an agent yet."));
        } else if !r.agent_locked {
            ui.horizontal(|ui| {
                agent_icon(ui, &snap.content, &r.agent_id, ICON);
                ui.label(RichText::new(&r.agent).italics().weak());
            })
            .response
            .on_hover_text(t!("Agent survolé, pas encore verrouillé.", "Agent hovered, not locked in yet."));
        } else {
            ui.horizontal(|ui| {
                agent_icon(ui, &snap.content, &r.agent_id, ICON);
                ui.label(&r.agent);
            });
        }

        if r.hidden {
            ui.label(RichText::new(t!("Masqué", "Hidden")).italics().weak());
        } else {
            cell(ui, &r.name, |ui, name| {
                ui.horizontal(|ui| {
                    let text = RichText::new(name);
                    ui.label(if r.is_me { text.strong().color(ACCENT) } else { text });
                    if let Some(group) = r.group.filter(|_| !r.is_me) {
                        group_badge(ui, group, r, game);
                    }
                    if let Some(reasons) = self.smurf_reasons(r) {
                        smurf_badge(ui, &reasons);
                    }
                    if let Some(met) = r.met.as_ref().filter(|_| self.settings.show_encounters) {
                        met_badge(ui, met, &snap.own.matches, &snap.content);
                    }
                });
            });
        }

        cell(ui, &r.rank, |ui, rank| {
            ui.horizontal(|ui| {
                tier_icon(ui, rank.tier, ICON);
                ui.label(RichText::new(rank_label(rank)).color(tier_color(rank.tier)));
                if rank.tier < 3
                    && let Some(previous) = rank.previous_tier
                {
                    ui.label(RichText::new(tf!("(avant : {})", "(before: {})", tier_name(previous))).small().weak())
                        .on_hover_text(t!("Son rang à la fin de son dernier acte classé.", "Their rank at the end of their last ranked act."));
                }
            });
        });
        if !compact {
            cell(ui, &r.rank, peak_label);
            cell(ui, &r.stats, |ui, st| match st.overall.average_kda() {
                Some((k, d, a)) => {
                    ui.label(format!("{k:.1} / {d:.1} / {a:.1}"));
                }
                None => {
                    ui.label(RichText::new(t!("aucune partie", "no matches")).weak());
                }
            });
        }
        cell(ui, &r.stats, |ui, st| stat(ui, st.overall.kd().map(|kd| format!("{kd:.2}"))));
        cell(ui, &r.stats, |ui, st| {
            stat(ui, st.overall.headshot_percent().map(|hs| format!("{hs:.0} %")))
        });
        if !compact {
            cell(ui, &r.stats, |ui, st| stat(ui, st.overall.acs().map(|acs| format!("{acs:.0}"))));
            cell(ui, &r.stats, win_cell);
            cell(ui, &r.stats, |ui, st| agent_cell(ui, st, r));
        }
    }

    /// Jamais pour toi ni pour un joueur masqué ; pas avec « Tous les modes »
    /// (le combat à mort fausserait les stats).
    pub(super) fn smurf_reasons(&self, r: &PlayerRow) -> Option<Vec<String>> {
        if !self.settings.show_smurf
            || r.is_me
            || r.hidden
            || self.settings.live_queue == QueueFilter::All
        {
            return None;
        }
        let rank = r.rank.ready()?;
        let stats = r.stats.ready()?;
        smurf::assess(rank.tier, rank.previous_tier, r.account_level, &stats.overall)
    }
}

/// « 60 % », et la série en cours (« 3 V », « 4 D ») à partir de 3.
pub(super) fn win_cell(ui: &mut Ui, st: &PlayerStats) {
    ui.horizontal(|ui| {
        let o = &st.overall;
        match o.win_rate() {
            Some(wr) => ui.label(format!("{wr:.0} %")).on_hover_text(tf!(
                "{0} victoire{1} sur ses {2} dernière{3} partie{3}",
                "{0} win{1} in their last {2} game{3}",
                o.wins,
                if o.wins > 1 { "s" } else { "" },
                o.matches,
                if o.matches > 1 { "s" } else { "" },
            )),
            None => ui.label(RichText::new("—").weak()),
        };
        if let Some((won, n)) = st.streak() {
            let (text, color, tip) = if won {
                (tf!("{n} V", "{n} W"), WIN, tf!("{n} victoires d'affilée", "{n} wins in a row"))
            } else {
                (tf!("{n} D", "{n} L"), LOSS, tf!("{n} défaites d'affilée", "{n} losses in a row"))
            };
            ui.label(RichText::new(text).small().color(color)).on_hover_text(tip);
        }
    });
}

/// K/D du joueur avec l'agent qu'il joue, sur ses dernières parties.
pub(super) fn agent_cell(ui: &mut Ui, st: &PlayerStats, r: &PlayerRow) {
    if r.agent_id.is_empty() || st.overall.matches == 0 {
        ui.label(RichText::new("—").weak());
        return;
    }
    let on_agent = st.on_agent(&r.agent_id);
    match on_agent.kd() {
        Some(kd) => {
            let detail = tf!(
                "Avec {} : {} de ses {} dernières parties, {:.0} % de victoires, ACS {:.0}.",
                "With {}: {} of their last {} matches, {:.0} % win rate, ACS {:.0}.",
                r.agent,
                on_agent.matches,
                st.overall.matches,
                on_agent.win_rate().unwrap_or_default(),
                on_agent.acs().unwrap_or_default(),
            );
            ui.label(tf!("{kd:.2} ({} p.)", "{kd:.2} ({} m.)", on_agent.matches))
                .on_hover_text(detail);
        }
        None => {
            ui.label(RichText::new(t!("jamais", "never")).weak()).on_hover_text(tf!(
                "Aucune de ses {} dernières parties avec {}.",
                "None of their last {} matches with {}.",
                st.overall.matches, r.agent
            ));
        }
    }
}

/// Pendant la sélection d'agent : tes stats sur la carte, avec ton agent, et
/// tes meilleurs agents sur cette carte.
pub(super) fn map_card(ui: &mut Ui, game: &GameView, own: &[OwnMatch], content: &Content) {
    // Même mode que la partie (tous les modes pour une partie perso).
    let same_mode = |m: &&OwnMatch| !m.custom && (game.queue_id.is_empty() || m.queue_id == game.queue_id);
    let line = |ui: &mut Ui, title: String, agg: Aggregate| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).strong());
            if agg.matches == 0 {
                ui.label(RichText::new(t!("aucune partie dans ton historique", "no match in your history")).weak());
            } else {
                ui.label(summary_line(&agg));
            }
        });
    };
    let on_map: Vec<&OwnMatch> = own
        .iter()
        .filter(same_mode)
        .filter(|m| m.map_id == game.map_id)
        .collect();
    let map = &game.map;
    line(ui, tf!("Toi sur {map}", "You on {map}"), Aggregate::of(on_map.iter().map(|m| &m.line)));
    if let Some(me) = game.players.iter().find(|r| r.is_me && !r.agent_id.is_empty()) {
        let with_agent = Aggregate::of(
            own.iter()
                .filter(same_mode)
                .filter(|m| m.agent_id.eq_ignore_ascii_case(&me.agent_id))
                .map(|m| &m.line),
        );
        let agent = &me.agent;
        line(ui, tf!("Toi avec {agent}", "You with {agent}"), with_agent);
    }
    // Tes agents sur la carte : au moins 2 parties, les plus gagnants d'abord.
    let mut agents: Vec<(String, Aggregate)> = history::group_by(on_map.iter().copied(), |m| &m.agent_id)
        .into_iter()
        .filter(|(_, a)| a.matches >= 2)
        .collect();
    agents.sort_by(|a, b| {
        b.1.win_rate()
            .partial_cmp(&a.1.win_rate())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.1.matches.cmp(&a.1.matches))
    });
    if !agents.is_empty() {
        let list: Vec<String> = agents
            .iter()
            .take(3)
            .map(|(id, a)| {
                let wr = a.win_rate().unwrap_or(0.0);
                let n = a.matches;
                tf!("{} {wr:.0} % ({n} p.)", "{} {wr:.0} % ({n} m.)", content.agent_name(id))
            })
            .collect();
        ui.horizontal(|ui| {
            ui.label(RichText::new(tf!("Tes agents sur {map}", "Your agents on {map}")).strong());
            ui.label(list.join(" · "));
        })
        .response
        .on_hover_text(t!(
            "Part de victoires sur cette carte, dans ce mode. Seuls les agents joués au moins 2 fois.",
            "Win rate on this map, in this mode. Only agents played at least twice."
        ));
    }
}
