//! Onglet « Paramètres ».

use super::*;

impl TrackerApp {
    pub(super) fn settings_tab(&mut self, ui: &mut Ui, snap: &Snapshot) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Langue / Language");
                let before = self.settings.language;
                egui::ComboBox::from_id_salt("language")
                    .selected_text(self.settings.language.label())
                    .show_ui(ui, |ui| {
                        for l in crate::i18n::Language::ALL {
                            ui.selectable_value(&mut self.settings.language, l, l.label());
                        }
                    });
                if self.settings.language != before {
                    crate::i18n::set(self.settings.language);
                }
            });
            ui.checkbox(
                &mut self.settings.show_images,
                t!(
                    "Afficher les images du jeu (agents, rangs, cartes, armes)",
                    "Show game images (agents, ranks, maps, weapons)"
                ),
            )
            .on_hover_text(t!(
                "Environ 2 Mo téléchargés une seule fois depuis valorant-api.com, puis gardés sur ce PC. \
                 Toute la liste d'un coup : rien sur toi ni sur tes parties.",
                "About 2 MB downloaded once from valorant-api.com, then kept on this PC. \
                 The whole list at once: nothing about you or your matches."
            ));
            ui.add_space(12.0);

            let s = &mut self.settings;
            ui.label(RichText::new(t!("Partie en cours", "Live match")).strong());
            ui.horizontal(|ui| {
                ui.label(t!("Stats des joueurs sur leurs", "Player stats over their"));
                egui::ComboBox::from_id_salt("live_matches")
                    .width(50.0)
                    .selected_text(s.live_matches.to_string())
                    .show_ui(ui, |ui| {
                        for n in LIVE_MATCH_CHOICES {
                            ui.selectable_value(&mut s.live_matches, n, n.to_string());
                        }
                    });
                ui.label(t!("dernières parties en", "last matches in"));
                egui::ComboBox::from_id_salt("live_queue")
                    .selected_text(s.live_queue.label())
                    .show_ui(ui, |ui| {
                        for q in QueueFilter::ALL {
                            ui.selectable_value(&mut s.live_queue, q, q.label());
                        }
                    });
            });
            ui.label(
                RichText::new(t!(
                    "Plus de parties = stats plus fiables, mais chargement plus long.",
                    "More matches = more reliable stats, but longer loading."
                ))
                    .small()
                    .weak(),
            );
            ui.checkbox(&mut s.compact, t!("Tableau compact (Agent, Joueur, Rang, K/D, %HS)", "Compact table (Agent, Player, Rank, K/D, %HS)"));
            ui.checkbox(&mut s.show_smurf, t!("Signaler les « smurfs » probables", "Flag probable smurfs"))
                .on_hover_text(t!(
                    "Badge « smurf ? » quand un joueur joue nettement au-dessus de son rang \
                     (K/D, ACS, %HS, victoires, niveau du compte s'il est visible). \
                     C'est une estimation, pas une preuve.",
                    "\"smurf?\" badge when a player performs well above their rank \
                     (K/D, ACS, %HS, wins, account level if visible). \
                     It is an estimate, not proof."
                ));
            ui.checkbox(&mut s.alert_agent_select, t!("Son au début de la sélection d'agent", "Sound when agent select starts"))
                .on_hover_text(t!(
                    "Joue le son « information » de Windows et fait clignoter Valo Tracker \
                     dans la barre des tâches. La fenêtre ne passe pas devant le jeu.",
                    "Plays the Windows \"information\" sound and flashes Valo Tracker \
                     in the taskbar. The window does not come in front of the game."
                ));
            ui.checkbox(&mut s.show_encounters, t!("Signaler les joueurs déjà croisés", "Flag players met before"))
                .on_hover_text(t!(
                    "Badge « était avec toi » ou « était contre toi » quand un joueur était \
                     dans une de tes parties précédentes. Seuls les joueurs qui ne masquent \
                     pas leur nom sont retenus (leur identifiant, rien d'autre), et ton \
                     groupe est ignoré. Décocher arrête d'en retenir.",
                    "\"was with you\" or \"was against you\" badge when a player was \
                     in one of your previous matches. Only players who do not hide \
                     their name are remembered (their ID, nothing else), and your \
                     party is ignored. Unchecking stops remembering them."
                ));
            ui.add_space(12.0);

            ui.label(RichText::new(t!("Mes parties", "My matches")).strong());
            ui.horizontal(|ui| {
                ui.label(t!("Récupérer mes", "Fetch my"));
                egui::ComboBox::from_id_salt("history_size")
                    .width(50.0)
                    .selected_text(s.history_size.to_string())
                    .show_ui(ui, |ui| {
                        for n in HISTORY_CHOICES {
                            ui.selectable_value(&mut s.history_size, n, n.to_string());
                        }
                    });
                ui.label(t!("dernières parties à chaque mise à jour", "last matches at each update"));
            });
            ui.horizontal(|ui| {
                if ui.button(t!("Vider le cache", "Clear cache")).clicked() {
                    let _ = self.commands.send(Command::ClearHistoryCache);
                }
                ui.label(
                    RichText::new(t!(
                        "Efface les parties et les joueurs croisés gardés sur ce PC \
                         (tes parties seront retéléchargées).",
                        "Erases the matches and met players kept on this PC \
                         (your matches will be downloaded again)."
                    ))
                        .small()
                        .weak(),
                );
            });
            ui.add_space(12.0);

            ui.label(RichText::new(t!("Fenêtre", "Window")).strong());
            ui.checkbox(&mut s.always_on_top, t!("Toujours au premier plan", "Always on top"));
            let tray_ok = self.tray.is_some();
            ui.add_enabled(
                tray_ok,
                egui::Checkbox::new(
                    &mut s.close_to_tray,
                    t!(
                        "Fermer la fenêtre la réduit dans la zone de notification",
                        "Closing the window minimizes it to the notification area"
                    ),
                ),
            )
            .on_disabled_hover_text(t!("Zone de notification indisponible.", "Notification area unavailable."));
            let mut autostart = self.autostart;
            if ui
                .checkbox(&mut autostart, t!("Ouvrir automatiquement quand VALORANT démarre", "Open automatically when VALORANT starts"))
                .on_hover_text(t!(
                    "Un petit programme sans fenêtre se lance avec Windows et ouvre le tracker \
                     au démarrage de VALORANT. Il s'arrête dès que tu décoches.",
                    "A small windowless program starts with Windows and opens the tracker \
                     when VALORANT starts. It stops as soon as you uncheck this."
                ))
                .changed()
            {
                self.set_autostart(autostart);
            }
            if let Some(err) = &self.autostart_error {
                ui.colored_label(ERROR, err);
            }
            ui.horizontal(|ui| {
                ui.label(t!("Raccourci pour afficher ou cacher la fenêtre :", "Shortcut to show or hide the window:"));
                egui::ComboBox::from_id_salt("toggle_key")
                    .selected_text(self.settings.toggle_key.label())
                    .show_ui(ui, |ui| {
                        for k in ToggleKey::ALL {
                            ui.selectable_value(&mut self.settings.toggle_key, k, k.label());
                        }
                    });
            })
            .response
            .on_hover_text(t!(
                "Marche aussi en jeu (VALORANT en plein écran fenêtré). Tant que l'app tourne, \
                 la combinaison n'arrive plus aux autres logiciels : Ctrl + Alt + V \
                 remplace par exemple le collage spécial d'Office.",
                "Also works in game (VALORANT in borderless fullscreen). While the app runs, \
                 the key combination no longer reaches other software: Ctrl + Alt + V \
                 replaces Office's paste special, for example."
            ));
            if let Some(err) = &self.hotkey_error {
                ui.colored_label(ERROR, err);
            }
            ui.add_space(12.0);

            ui.label(RichText::new(t!("À propos", "About")).strong());
            ui.horizontal(|ui| {
                ui.label(format!("Valo Tracker {} ·", env!("CARGO_PKG_VERSION")));
                ui.hyperlink_to(t!("code source", "source code"), "https://github.com/MasterBougli/valo-tracker");
            });
            ui.checkbox(
                &mut self.settings.check_updates,
                t!("Vérifier les mises à jour automatiquement", "Check for updates automatically"),
            )
            .on_hover_text(t!(
                "Au lancement, puis toutes les 6 heures tant que l'app est ouverte : une requête à \
                 GitHub pour connaître la dernière version. Rien d'autre n'est envoyé.",
                "At launch, then every 6 hours while the app is open: one request to GitHub to \
                 get the latest version. Nothing else is sent."
            ));
            self.update_status(ui, &snap.update);
            ui.horizontal(|ui| {
                let dir = crate::journal::dir();
                let button = ui
                    .add_enabled(dir.is_some(), egui::Button::new(t!("Ouvrir le journal d'erreurs", "Open the error log")))
                    .on_hover_text(t!(
                        "Le dossier du fichier valo-tracker.log. Il reste sur ce PC : rien n'est envoyé, \
                         et les identifiants y sont masqués. Utile si tu signales un problème.",
                        "The folder of valo-tracker.log. It stays on this PC: nothing is sent, and IDs \
                         are masked. Useful if you report a problem."
                    ));
                if button.clicked()
                    && let Some(dir) = dir
                {
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                }
            });
            ui.label(
                RichText::new(t!(
                    "Les joueurs qui masquent leur nom restent masqués. \
                     Pendant la sélection d'agent, seule ton équipe est affichée.",
                    "Players who hide their name stay hidden. \
                     During agent select, only your team is shown."
                ))
                .small()
                .weak(),
            );
        });
    }

    pub(super) fn set_autostart(&mut self, enabled: bool) {
        let result = platform::set_autostart(enabled).and_then(|()| {
            if enabled {
                platform::spawn_watcher()?;
            }
            Ok(())
        });
        self.autostart = platform::autostart_enabled();
        self.autostart_error = result.err().map(|e| format!("{e:#}"));
    }
}

impl TrackerApp {
    /// « À jour · vérifié il y a 10 min [Vérifier maintenant] ».
    fn update_status(&self, ui: &mut Ui, state: &UpdateCheck) {
        let now = history::now_millis();
        let current = env!("CARGO_PKG_VERSION");
        ui.horizontal(|ui| {
            match state {
                UpdateCheck::NotChecked => {
                    ui.label(RichText::new(t!("Pas encore vérifié.", "Not checked yet.")).weak());
                }
                UpdateCheck::Checking => {
                    ui.spinner();
                    ui.label(t!("Vérification sur GitHub…", "Checking GitHub…"));
                }
                UpdateCheck::UpToDate { at } => {
                    ui.label(RichText::new(tf!("À jour ({current})", "Up to date ({current})")).color(WIN));
                    let when = history::relative_time(*at, now);
                    ui.label(RichText::new(tf!("vérifié {when}", "checked {when}")).weak());
                }
                UpdateCheck::Available { version, at } => {
                    ui.label(
                        RichText::new(tf!(
                            "Version {version} disponible (tu as la {current})",
                            "Version {version} available (you have {current})"
                        ))
                        .color(ACCENT),
                    );
                    ui.hyperlink_to(t!("télécharger", "download"), RELEASES_URL);
                    let when = history::relative_time(*at, now);
                    ui.label(RichText::new(tf!("vérifié {when}", "checked {when}")).weak());
                }
                UpdateCheck::Failed { error, at } => {
                    let when = history::relative_time(*at, now);
                    ui.label(RichText::new(tf!("Vérification impossible {when}", "Check failed {when}")).color(ERROR))
                        .on_hover_text(error);
                }
            }
            let checking = *state == UpdateCheck::Checking;
            let button = ui
                .add_enabled(!checking, egui::Button::new(t!("Vérifier maintenant", "Check now")).small())
                .on_hover_text(t!(
                    "Une requête à GitHub, même si la vérification automatique est décochée.",
                    "One request to GitHub, even if automatic checks are off."
                ));
            if button.clicked() {
                let _ = self.commands.send(Command::CheckUpdate);
            }
        });
    }
}
