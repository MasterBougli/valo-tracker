//! Sous le pseudo d'un compte : son login (un clic le copie) et ta note (un clic
//! la modifie). Ce qui est retenu, et comment : voir [`crate::logins`].

use super::*;
use crate::accounts::Account;
use crate::logins::{Blocked, Entry, NOTE_MAX};

/// Au-delà, la note est coupée et se lit en entier au survol. Un login ne l'est
/// jamais : il doit pouvoir être recopié à la main.
const NOTE_WIDTH: f32 = 200.0;

/// Toujours la même longueur, qui ne dit rien de celle du vrai texte.
const DOTS: &str = "••••••••";

const COPIED_SECONDS: f64 = 2.0;

/// Note en cours d'écriture.
pub(super) struct NoteEdit {
    puuid: String,
    text: String,
    /// Le texte à l'ouverture du champ.
    opened_with: String,
    /// La note rangée à ce moment-là : Échap la remet.
    before: String,
    /// Faux avant sa première image, où le champ prend le clavier.
    shown: bool,
}

impl NoteEdit {
    /// La note à ranger. Si rien n'a été tapé, celle d'avant, même si elle répète
    /// le login et n'était donc pas affichée.
    fn note(&self) -> &str {
        if self.text == self.opened_with { &self.before } else { &self.text }
    }
}

/// Clic sur un login, il y a un instant.
pub(super) struct Copied {
    puuid: String,
    name: Option<String>,
    at: f64,
    /// Faux si un autre programme tenait le presse-papiers.
    done: bool,
}

/// Question posée avant d'effacer ce qui ne revient pas tout seul.
pub(super) enum Confirm {
    ForgetLogins,
    RemoveAccount { puuid: String, name: Option<String> },
}

/// Lié au compte et pas à la ligne : la liste peut être retriée pendant que tu écris.
fn note_id(puuid: &str) -> egui::Id {
    egui::Id::unique(("account_note", puuid))
}

/// La note à afficher. Un login écrit dans la note avant d'être lu n'y est pas deux fois.
fn shown_note(entry: &Entry) -> Option<&str> {
    let note = entry.note.as_deref()?;
    let repeats = entry.login.as_ref().is_some_and(|login| login.eq_ignore_ascii_case(note));
    (!repeats).then_some(note)
}

/// `false` si un autre programme tient le presse-papiers.
fn copy_login(ctx: &egui::Context, login: &str) -> bool {
    if cfg!(test) {
        // Les tests lisent ce qui serait copié, sans toucher à ton presse-papiers.
        ctx.copy_text(login.to_string());
        return true;
    }
    platform::copy_private(login).is_ok()
}

impl TrackerApp {
    /// À chaque image, même quand la fenêtre est cachée.
    pub(super) fn keep_logins(&mut self, ctx: &egui::Context) {
        // Tu peux changer de compte sans ouvrir l'onglet.
        let (read, removed) = match self.shared.lock() {
            Ok(s) => {
                // Pas encore dans la liste : aucun bouton « Retirer » ne l'effacerait.
                let listed = |id: &String| s.accounts.list.iter().any(|a| a.puuid == *id);
                let login = s.accounts.login.clone().filter(|(id, _)| listed(id));
                (login, s.accounts.removed.clone())
            }
            Err(_) => return,
        };
        if let Some((puuid, login)) = read {
            self.logins.set_login(&puuid, &login);
        }
        // Son login a pu être lu entre ton clic sur « Retirer » et le retrait.
        for puuid in &removed {
            self.logins.forget(puuid);
            self.note_edit.take_if(|edit| edit.puuid == *puuid);
        }
        // Tu es passé à un autre programme sans valider ta note. Son champ reste
        // ouvert, mais elle est déjà gardée : Windows peut s'éteindre sans prévenir.
        // (`raw` : le seul à jour quand la fenêtre est réduite.)
        if let Some(edit) = &self.note_edit
            && !ctx.input(|i| i.raw.focused)
        {
            self.logins.set_note(&edit.puuid, edit.note());
        }
    }

    /// Au-dessus du tableau : les deux options, ou ce qui ne va pas avec le fichier.
    pub(super) fn login_bar(&mut self, ui: &mut Ui) {
        match self.logins.blocked() {
            None => self.login_options(ui),
            Some(Blocked::Unreadable) => {
                ui.colored_label(ERROR, t!(
                    "Tes logins et tes notes sont illisibles : leur fichier est abîmé, ou il vient d'un \
                     autre PC ou d'une autre session Windows.",
                    "Your logins and notes cannot be read: their file is damaged, or it comes from \
                     another PC or another Windows account."
                ));
                let button = ui
                    .small_button(t!("Repartir de zéro", "Start over"))
                    .on_hover_text(t!(
                        "Le fichier illisible est mis de côté dans le même dossier, pas effacé.",
                        "The unreadable file is set aside in the same folder, not erased."
                    ));
                if button.clicked() {
                    self.logins.start_over();
                }
            }
            Some(Blocked::Newer) => {
                ui.colored_label(ERROR, t!(
                    "Tes logins et tes notes viennent d'une version plus récente du tracker : \
                     mets-le à jour pour les retrouver.",
                    "Your logins and notes come from a newer version of the tracker: \
                     update it to get them back."
                ));
            }
        }
        if let Some(e) = self.logins.error() {
            ui.colored_label(ERROR, e);
            // Fichier illisible : c'est « Repartir de zéro » qui réessaie.
            let retry = self.logins.blocked().is_none() && ui.small_button(t!("Réessayer", "Try again")).clicked();
            if retry {
                self.logins.save();
            }
        }
    }

    fn login_options(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let mut remember = self.logins.remember();
            let checkbox = ui
                .checkbox(&mut remember, t!("Retenir mes logins", "Remember my logins"))
                .on_hover_text(t!(
                    "Demande au Riot Client le login (nom d'utilisateur) du compte connecté et le garde \
                     chiffré sur ce PC. Jamais le mot de passe.\n\n\
                     Connecte-toi une fois à chaque compte avec le tracker ouvert, et attends que son \
                     login s'affiche avant de passer au suivant.\n\n\
                     Si quelqu'un d'autre se connecte sur ce PC, son login est retenu aussi : \
                     « Retirer » l'efface.",
                    "Asks the Riot Client for the login (username) of the signed-in account and keeps it \
                     encrypted on this PC. Never the password.\n\n\
                     Sign in to each account once with the tracker open, and wait for its login to show \
                     up before moving on to the next one.\n\n\
                     If someone else signs in on this PC, their login is kept too: \"Remove\" erases it."
                ));
            if checkbox.changed() {
                if !remember && self.logins.count() > 0 {
                    self.confirm = Some(Confirm::ForgetLogins);
                } else {
                    self.logins.set_remember(remember);
                }
            }
            // Toujours là : en stream, on masque avant de retenir le premier login.
            let hidden = self.logins.hidden();
            let button = if hidden {
                ui.small_button(t!("Afficher", "Show")).on_hover_text(t!(
                    "Réaffiche les logins et les notes. Tant qu'ils sont masqués, un clic sur les points \
                     copie quand même le login, mais les notes ne se modifient pas.",
                    "Shows logins and notes again. While they are hidden, clicking the dots still copies \
                     the login, but notes cannot be edited."
                ))
            } else {
                ui.small_button(t!("Masquer", "Hide")).on_hover_text(t!(
                    "Remplace les logins et les notes par des points, pour un stream ou un partage d'écran.",
                    "Replaces logins and notes with dots, for a stream or a shared screen."
                ))
            };
            if button.clicked() {
                self.logins.set_hidden(!hidden);
            }
            if let Some(copied) = self.just_copied(ui) {
                let (text, color) = match &copied.name {
                    _ if !copied.done => (
                        t!(
                            "Copie impossible : le presse-papiers est occupé, réessaie.",
                            "Could not copy: the clipboard is busy, try again."
                        )
                        .to_string(),
                        ERROR,
                    ),
                    Some(name) => (tf!("Login de {name} copié.", "Login of {name} copied."), WIN),
                    None => (t!("Login copié.", "Login copied.").to_string(), WIN),
                };
                ui.label(RichText::new(text).color(color));
                // Demandé à chaque image : egui oublie un rendez-vous pris pendant un clic.
                let left = copied.at + COPIED_SECONDS - ui.input(|i| i.time);
                ui.ctx().request_repaint_after(Duration::from_secs_f64(left.max(0.0)));
            }
        });
    }

    /// Les lignes sous le pseudo d'un compte.
    pub(super) fn login_lines(&mut self, ui: &mut Ui, a: &Account, connected: bool) {
        if self.logins.blocked().is_some() {
            return;
        }
        let entry = self.logins.get(&a.puuid);
        let (login, note) = (entry.login.as_deref(), shown_note(&entry));
        let editing = self.note_edit.as_ref().is_some_and(|e| e.puuid == a.puuid);
        let not_read = login.is_none() && note.is_none() && self.logins.remember();
        // Masqué, rien ne s'écrit : le texte tapé serait à l'écran.
        let can_add = note.is_none() && !editing && !self.logins.hidden();

        if login.is_some() || not_read || can_add {
            ui.horizontal(|ui| {
                if let Some(login) = login {
                    self.login_label(ui, a, login);
                } else if not_read {
                    let how = if connected {
                        t!(
                            "Le tracker le demande au Riot Client. S'il n'arrive pas, écris-le dans la note.",
                            "The tracker is asking the Riot Client for it. If it does not show up, write \
                             it in the note."
                        )
                    } else {
                        t!(
                            "Connecte-toi une fois à ce compte avec le tracker ouvert, ou écris son login \
                             dans la note.",
                            "Sign in to this account once with the tracker open, or write its login in \
                             the note."
                        )
                    };
                    ui.label(RichText::new(t!("login pas encore lu", "login not read yet")).small().weak())
                        .on_hover_text(how);
                }
                if can_add {
                    let text = RichText::new(t!("ajouter une note", "add a note")).small().weak().underline();
                    if ui.add(egui::Link::new(text)).clicked() {
                        self.start_note(ui.ctx(), &a.puuid);
                    }
                }
            });
        }
        if editing {
            self.note_field(ui);
        } else if let Some(note) = note {
            self.note_label(ui, a, note);
        }
    }

    fn login_label(&mut self, ui: &mut Ui, a: &Account, login: &str) {
        // Chasse fixe : « l », « I », « 1 », « O » et « 0 » s'y distinguent bien.
        let mut text = if self.logins.hidden() {
            RichText::new(DOTS)
        } else {
            RichText::new(login).monospace()
        };
        if self.just_copied(ui).is_some_and(|c| c.done && c.puuid == a.puuid) {
            text = text.color(WIN);
        }
        let label = ui
            .add(egui::Label::new(text).selectable(false).sense(Sense::click()))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("Clique pour copier ce login.", "Click to copy this login."));
        if label.clicked() {
            self.copied = Some(Copied {
                puuid: a.puuid.clone(),
                name: a.name.clone(),
                at: ui.input(|i| i.time),
                done: copy_login(ui.ctx(), login),
            });
        }
    }

    fn just_copied(&self, ui: &Ui) -> Option<&Copied> {
        let now = ui.input(|i| i.time);
        self.copied.as_ref().filter(|c| now - c.at < COPIED_SECONDS)
    }

    fn note_label(&mut self, ui: &mut Ui, a: &Account, note: &str) {
        let hidden = self.logins.hidden();
        let text = RichText::new(if hidden { DOTS } else { note }).weak();
        let mut label = egui::Label::new(text)
            .selectable(false)
            .truncate()
            .show_tooltip_when_elided(false);
        if !hidden {
            label = label.sense(Sense::click());
        }
        // Largeur imposée : une case du tableau ne propose que la largeur d'avant.
        let size = vec2(NOTE_WIDTH, ui.spacing().interact_size.y);
        let left = Layout::left_to_right(Align::Center);
        let response = ui.allocate_ui_with_layout(size, left, |ui| ui.add(label)).inner;
        if hidden {
            return;
        }
        let response = response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{note}\n\n{}", t!("Clique pour modifier.", "Click to edit.")));
        if response.clicked() {
            self.start_note(ui.ctx(), &a.puuid);
        }
    }

    fn start_note(&mut self, ctx: &egui::Context, puuid: &str) {
        // Une autre note était peut-être ouverte.
        self.finish_note(ctx, true);
        let entry = self.logins.get(puuid);
        let text = shown_note(&entry).unwrap_or_default().to_string();
        self.note_edit = Some(NoteEdit {
            puuid: puuid.to_string(),
            text: text.clone(),
            opened_with: text,
            before: entry.note.unwrap_or_default(),
            shown: false,
        });
        ctx.request_repaint();
    }

    /// Entrée ou un clic ailleurs enregistre, Échap annule.
    fn note_field(&mut self, ui: &mut Ui) {
        let Some(edit) = &mut self.note_edit else { return };
        let id = note_id(&edit.puuid);
        if !std::mem::replace(&mut edit.shown, true) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        ui.add(
            egui::TextEdit::singleline(&mut edit.text)
                .id(id)
                .hint_text(t!("jamais un mot de passe", "never a password"))
                .char_limit(NOTE_MAX)
                .desired_width(NOTE_WIDTH)
                // Sans minimum, la largeur est limitée à celle de la colonne juste avant.
                .min_size(vec2(NOTE_WIDTH, 0.0)),
        );
        // Pas `Response::has_focus` : elle est aussi fausse quand la fenêtre passe
        // derrière une autre, par exemple pour aller copier un login.
        if ui.memory(|m| m.has_focus(id)) {
            return;
        }
        let double_click = ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary));
        if double_click && edit.text == edit.opened_with {
            // Le deuxième clic sur « ajouter une note » tombe à côté du champ qui vient
            // de s'ouvrir : il ne doit pas le refermer.
            ui.memory_mut(|m| m.request_focus(id));
            return;
        }
        let cancelled = ui.input(|i| i.key_pressed(egui::Key::Escape));
        self.finish_note(ui.ctx(), !cancelled);
    }

    /// Ferme la note en cours d'écriture. À appeler aussi quand le champ disparaît
    /// (autre onglet, fenêtre cachée ou fermée) : il ne peut alors plus le faire.
    pub(super) fn finish_note(&mut self, ctx: &egui::Context, save: bool) {
        let Some(edit) = self.note_edit.take() else { return };
        // Le curseur et l'historique d'annulation ne servent plus.
        ctx.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(note_id(&edit.puuid)));
        let note = if save { edit.note() } else { &edit.before };
        self.logins.set_note(&edit.puuid, note);
    }

    /// Avant que la fenêtre disparaisse : la note en cours d'écriture, et un nouvel
    /// essai si la dernière écriture avait échoué.
    pub(super) fn keep_notes(&mut self, ctx: &egui::Context) {
        self.finish_note(ctx, true);
        if self.logins.error().is_some() {
            self.logins.save();
        }
    }

    /// Bouton « Retirer ».
    pub(super) fn ask_remove(&mut self, a: &Account) {
        self.confirm = Some(Confirm::RemoveAccount {
            puuid: a.puuid.clone(),
            name: a.name.clone(),
        });
    }

    /// La question en attente, s'il y en a une. Échap ou un clic à côté : rien n'est effacé.
    pub(super) fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(confirm) = &self.confirm else { return };
        let (question, detail, yes) = match confirm {
            Confirm::ForgetLogins => (
                match self.logins.count() {
                    1 => t!("Effacer le login retenu ?", "Erase the remembered login?").to_string(),
                    n => tf!("Effacer les {n} logins retenus ?", "Erase the {n} remembered logins?"),
                },
                t!(
                    "Le tracker ne lira plus tes logins. Tes notes restent.",
                    "The tracker will stop reading your logins. Your notes stay."
                ),
                t!("Effacer", "Erase"),
            ),
            Confirm::RemoveAccount { name, .. } => (
                match name {
                    Some(name) => tf!("Retirer {name} de la liste ?", "Remove {name} from the list?"),
                    None => t!("Retirer ce compte de la liste ?", "Remove this account from the list?").to_string(),
                },
                t!(
                    "Tout ce que le tracker a gardé de ce compte sera effacé : son rang, ses parties, les \
                     joueurs croisés, son login et ta note.",
                    "Everything the tracker kept about this account will be erased: its rank, its matches, \
                     the players it met, its login and your note."
                ),
                t!("Retirer", "Remove"),
            ),
        };
        let modal = egui::Modal::new(egui::Id::unique("accounts_confirm")).show(ctx, |ui| {
            ui.set_max_width(380.0);
            ui.label(RichText::new(question).strong());
            ui.label(detail);
            ui.add_space(8.0);
            ui.horizontal(|ui| (ui.button(yes).clicked(), ui.button(t!("Annuler", "Cancel")).clicked())).inner
        });
        let (accepted, refused) = modal.inner;
        if !accepted && !refused && !modal.should_close() {
            return;
        }
        match self.confirm.take() {
            Some(Confirm::ForgetLogins) if accepted => self.logins.set_remember(false),
            Some(Confirm::RemoveAccount { puuid, .. }) if accepted => {
                self.logins.forget(&puuid);
                // Peut-être le détail d'une de ses parties.
                self.detail_open = None;
                let _ = self.commands.send(Command::RemoveAccount(puuid));
            }
            _ => {}
        }
    }
}
