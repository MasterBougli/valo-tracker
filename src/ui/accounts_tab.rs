//! Onglet « Mes comptes » : tes comptes vus sur ce PC, avec leur rang, leur
//! niveau et leurs sanctions. Le login et la note : voir `login_lines`.

use super::*;
use crate::accounts::{Account, Penalty, reason_label};

impl TrackerApp {
    pub(super) fn accounts_tab(&mut self, ui: &mut Ui, snap: &Snapshot) {
        let view = &snap.accounts;
        let now = history::now_millis();

        ui.horizontal(|ui| {
            let can_refresh = view.connected.is_some() && !view.loading;
            let button = ui
                .add_enabled(can_refresh, egui::Button::new(t!("Rafraîchir", "Refresh")))
                .on_disabled_hover_text(t!(
                    "Ouvre le Riot Client et connecte-toi pour mettre la liste à jour.",
                    "Open the Riot Client and sign in to update the list."
                ));
            if button.clicked() {
                let _ = self.commands.send(Command::RefreshAccounts);
            }
            if view.loading {
                ui.spinner();
            }
            let status = match (&view.connected, view.refreshed_at) {
                (None, _) => t!(
                    "Aucun compte connecté au Riot Client : dernières valeurs connues.",
                    "No account signed in to the Riot Client: last known values."
                )
                .to_string(),
                (Some(_), Some(at)) => tf!(
                    "Mis à jour {}.",
                    "Updated {}.",
                    history::relative_time(at, now)
                ),
                (Some(_), None) => String::new(),
            };
            ui.label(RichText::new(status).weak());
            if !view.removed.is_empty() {
                let restore = tf!(
                    "Réafficher les comptes retirés ({})",
                    "Show removed accounts again ({})",
                    view.removed.len()
                );
                if ui.small_button(restore).clicked() {
                    let _ = self.commands.send(Command::RestoreAccounts);
                }
            }
        });
        if let Some(err) = &view.error {
            ui.colored_label(ERROR, tf!("Mise à jour incomplète : {err}", "Update incomplete: {err}"));
        }
        // Même sans aucun compte : l'option doit pouvoir être décochée.
        self.login_bar(ui);
        self.confirm_window(ui.ctx());

        if view.list.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(t!(
                    "Aucun compte trouvé sur ce PC pour l'instant.",
                    "No account found on this PC yet."
                ));
                ui.label(
                    RichText::new(t!(
                        "Un compte apparaît ici dès qu'il a joué sur ce PC.",
                        "An account shows up here once it has played on this PC."
                    ))
                    .weak(),
                );
            });
            return;
        }
        ui.add_space(6.0);

        egui::ScrollArea::both().auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("accounts")
                .num_columns(8)
                .spacing([14.0, 7.0])
                .striped(true)
                .show(ui, |ui| {
                    let headers = [
                        (t!("Compte", "Account"), ""),
                        (
                            t!("Niveau", "Level"),
                            t!(
                                "Le jeu ne donne le niveau qu'au compte connecté.",
                                "The game only gives the level to the signed-in account."
                            ),
                        ),
                        (t!("Rang", "Rank"), ""),
                        (t!("Meilleur", "Peak"), ""),
                        (
                            t!("Sanctions", "Penalties"),
                            t!(
                                "Le jeu ne donne les sanctions qu'au compte connecté.",
                                "The game only gives penalties to the signed-in account."
                            ),
                        ),
                        (
                            t!("Vu connecté", "Last signed in"),
                            t!(
                                "La dernière fois que ce compte était connecté avec le tracker ouvert : \
                                 son niveau et ses sanctions datent de ce moment-là.",
                                "The last time this account was signed in with the tracker open: \
                                 its level and penalties date from then."
                            ),
                        ),
                        (
                            t!("Dernier jeu", "Last played"),
                            t!(
                                "La dernière fois que le jeu a tourné avec ce compte sur ce PC, \
                                 d'après le dossier de réglages qu'il garde pour ce compte.",
                                "The last time the game ran with this account on this PC, \
                                 from the settings folder it keeps for this account."
                            ),
                        ),
                        ("", ""),
                    ];
                    for (title, tip) in headers {
                        let label = ui.label(RichText::new(title).weak());
                        if !tip.is_empty() {
                            label.on_hover_text(tip);
                        }
                    }
                    ui.end_row();
                    for account in view.list.iter() {
                        let connected = view.connected.as_deref() == Some(account.puuid.as_str());
                        self.account_row(ui, account, connected, now);
                        ui.end_row();
                    }
                });
            ui.add_space(8.0);
            let how = if self.logins.remember() {
                t!(
                    "Pour lire le niveau, les sanctions et le login d'un compte, connecte-toi à ce \
                     compte dans le Riot Client avec le tracker ouvert, et attends qu'ils s'affichent.",
                    "To read an account's level, penalties and login, sign in to that account in the \
                     Riot Client with the tracker open, and wait for them to show up."
                )
            } else {
                t!(
                    "Pour lire le niveau et les sanctions d'un compte, connecte-toi à ce compte \
                     dans le Riot Client avec le tracker ouvert.",
                    "To read an account's level and penalties, sign in to that account in the \
                     Riot Client with the tracker open."
                )
            };
            ui.label(RichText::new(how).small().weak());
            if !self.logins.is_empty() && !self.logins.hidden() {
                let click = t!(
                    "Clique sur un login pour le copier, sur une note pour la modifier.",
                    "Click a login to copy it, a note to edit it."
                );
                ui.label(RichText::new(click).small().weak());
            }
        });
    }

    fn account_row(&mut self, ui: &mut Ui, a: &Account, connected: bool, now: u64) {
        let dash = |ui: &mut Ui| ui.label(RichText::new("—").weak());
        let never_read = t!(
            "Pas encore lu : connecte-toi à ce compte avec le tracker ouvert.",
            "Not read yet: sign in to this account with the tracker open."
        );

        ui.vertical(|ui| {
            // Lignes serrées : huit comptes avec login et note tiennent dans la fenêtre.
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.spacing_mut().interact_size.y = 15.0;
            ui.horizontal(|ui| {
                let name = match &a.name {
                    Some(name) if connected => RichText::new(name).strong().color(ACCENT),
                    Some(name) => RichText::new(name).strong(),
                    None => RichText::new(t!("pseudo pas encore lu", "name not read yet")).weak().italics(),
                };
                ui.label(name)
                    .on_hover_text(tf!("Région : {}", "Region: {}", a.shard.to_uppercase()));
                if connected {
                    ui.label(RichText::new(t!("connecté", "signed in")).small().color(WIN));
                }
            });
            self.login_lines(ui, a, connected);
        });

        match a.level {
            Some(level) => ui.label(level.to_string()),
            None => dash(ui).on_hover_text(never_read),
        };

        match &a.rank {
            Some(rank) => {
                ui.horizontal(|ui| {
                    tier_icon(ui, rank.tier, 22.0);
                    ui.label(RichText::new(rank_label(rank)).color(tier_color(rank.tier)));
                    if rank.tier < 3
                        && let Some(previous) = rank.previous_tier
                    {
                        ui.label(
                            RichText::new(tf!("(avant : {})", "(before: {})", tier_name(previous)))
                                .small()
                                .weak(),
                        )
                        .on_hover_text(t!(
                            "Son rang à la fin de son dernier acte classé.",
                            "Its rank at the end of its last ranked act."
                        ));
                    }
                });
                peak_label(ui, rank);
            }
            None => {
                dash(ui);
                dash(ui);
            }
        }

        penalties_cell(ui, a, now, never_read);

        match a.seen_at {
            Some(_) if connected => ui.label(t!("à l'instant", "just now")),
            Some(at) => ui.label(history::relative_time(at, now)),
            None => ui.label(RichText::new(t!("jamais", "never")).weak()).on_hover_text(never_read),
        };

        match a.last_played {
            Some(at) => ui.label(history::relative_time(at, now)),
            None => dash(ui),
        };

        if connected {
            ui.label("");
        } else {
            // Fichier inutilisable : le login et la note y resteraient.
            let usable = self.logins.blocked().is_none();
            let remove = ui
                .add_enabled(usable, egui::Button::new(t!("Retirer", "Remove")).small())
                .on_hover_text(t!(
                    "Retire ce compte de la liste et efface ce que le tracker en a gardé. \
                     Il reviendra si tu t'y connectes.",
                    "Removes this account from the list and erases what the tracker kept about it. \
                     It comes back if you sign in to it."
                ))
                .on_disabled_hover_text(t!(
                    "Impossible pour l'instant : le fichier de tes logins et de tes notes ne peut pas être modifié.",
                    "Not possible right now: the file with your logins and notes cannot be changed."
                ));
            if remove.clicked() {
                self.ask_remove(a);
            }
        }
    }
}

/// « aucune », ou la sanction en cours la plus grave avec le temps restant.
/// Au survol : toutes les sanctions connues, avec leurs dates et leur motif.
fn penalties_cell(ui: &mut Ui, a: &Account, now: u64, never_read: &str) {
    if a.seen_at.is_none() {
        ui.label(RichText::new("—").weak()).on_hover_text(never_read);
        return;
    }
    let active = a.active_penalties(now);
    let response = match active.first() {
        None => ui.label(RichText::new(t!("aucune", "none")).weak()),
        Some(first) => {
            let mut text = first.kind.short_label();
            if let Some(expiry) = first.expiry_millis {
                text = format!("{text} · {}", remaining(expiry, now));
            }
            if active.len() > 1 {
                text = format!("{text}  +{}", active.len() - 1);
            }
            let color = if first.kind.is_warning() { SMURF } else { ERROR };
            ui.label(RichText::new(text).color(color))
        }
    };
    if !a.penalties.is_empty() {
        response.on_hover_ui(|ui| {
            for p in &a.penalties {
                ui.label(penalty_line(p, now));
            }
        });
    }
}

/// Une sanction en une ligne : ce qu'elle fait, jusqu'à quand, et pourquoi.
fn penalty_line(p: &Penalty, now: u64) -> String {
    let mut text = p.kind.label();
    if let Some(detail) = p.kind.detail() {
        text = format!("{text} ({detail})");
    }
    match p.expiry_millis {
        Some(expiry) if expiry > now => {
            let left = remaining(expiry, now);
            text = match date_text(expiry) {
                Some(date) => tf!("{text} : jusqu'au {date} ({left})", "{text}: until {date} ({left})"),
                None => format!("{text} : {left}"),
            };
        }
        Some(expiry) => {
            text = match date_text(expiry) {
                Some(date) => tf!("{text} : terminée le {date}", "{text}: ended {date}"),
                None => tf!("{text} : terminée", "{text}: ended"),
            };
        }
        None => {}
    }
    if let Some(reason) = &p.reason {
        text = tf!("{text} · motif : {}", "{text} · reason: {}", reason_label(reason));
    }
    text
}

/// « encore 8 j », « encore 5 h », « encore 12 min ».
fn remaining(expiry_millis: u64, now_millis: u64) -> String {
    let minutes = expiry_millis.saturating_sub(now_millis) / 60_000;
    match minutes {
        0..=59 => tf!("encore {} min", "{} min left", minutes.max(1)),
        60..=2879 => tf!("encore {} h", "{} h left", minutes / 60),
        _ => tf!("encore {} j", "{} days left", minutes / 1440),
    }
}

/// Date et heure locales : « 24/12 à 22:51 ».
fn date_text(unix_millis: u64) -> Option<String> {
    let t = platform::local_time(unix_millis)?;
    Some(if crate::i18n::english() {
        format!("{}-{:02}-{:02} {:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute)
    } else {
        format!("{:02}/{:02} à {:02}:{:02}", t.day, t.month, t.hour, t.minute)
    })
}
