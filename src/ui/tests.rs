//! La fenêtre sans Windows : on clique et on tape comme toi, puis on lit ce qui
//! est affiché, copié, gardé et demandé au fil de fond.

use super::*;
use crate::accounts::Account;
use crate::logins::Login;
use egui::{Event, Key, Modifiers, PointerButton, RawInput, Shape};
use std::sync::Mutex;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

struct Window {
    ctx: egui::Context,
    app: TrackerApp,
    commands: UnboundedReceiver<Command>,
    time: f64,
    focused: bool,
    /// Textes de la dernière image, dans l'ordre du dessin (le plus haut en dernier).
    texts: Vec<(String, Rect)>,
    clipboard: Option<String>,
    /// Prochain réveil demandé à eframe, qui ne redessine rien sans raison.
    wake: Arc<Mutex<Option<Duration>>>,
}

impl Window {
    /// L'onglet « Mes comptes » avec trois comptes ; le premier est connecté.
    fn open(logins: Logins) -> Self {
        let shared = Shared::default();
        {
            let account = |id: &str, name: &str| Account {
                puuid: id.to_string(),
                shard: "eu".to_string(),
                name: Some(name.to_string()),
                ..Account::default()
            };
            let mut s = shared.lock().unwrap();
            s.accounts.list = Arc::new(vec![account("a", "Un#EUW"), account("b", "Deux#EUW"), account("c", "Trois#EUW")]);
            s.accounts.connected = Some("a".to_string());
        }
        Self::with_shared(shared, logins)
    }

    fn with_shared(shared: Shared, logins: Logins) -> Self {
        let (sender, commands) = unbounded_channel();
        // Sans images : rien n'est lu dans le dossier des images du jeu.
        let settings = Settings { show_images: false, ..Settings::default() };
        let mut app = TrackerApp::with_state(shared, sender, settings, logins);
        app.tab = Tab::Accounts;
        let mut window = Self {
            ctx: egui::Context::default(),
            app,
            commands,
            time: 0.0,
            focused: true,
            texts: Vec::new(),
            clipboard: None,
            wake: Arc::default(),
        };
        let wake = window.wake.clone();
        window.ctx.set_request_repaint_callback(move |request| {
            let mut wake = wake.lock().unwrap();
            *wake = Some(wake.map_or(request.delay, |d| d.min(request.delay)));
        });
        window.settle();
        window
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = RawInput {
            time: Some(self.time),
            focused: self.focused,
            // La taille de la fenêtre au premier lancement.
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100.0, 600.0))),
            events,
            ..RawInput::default()
        };
        let app = &mut self.app;
        *self.wake.lock().unwrap() = None;
        let output = self.ctx.run_ui(input, |ui| {
            app.keep_logins(ui.ctx());
            app.window(ui);
        });
        self.texts.clear();
        for clipped in &output.shapes {
            collect_texts(&clipped.shape, &mut self.texts);
        }
        for command in &output.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = command {
                self.clipboard = Some(text.clone());
            }
        }
        output.drop_without_applying_deltas();
    }

    /// Quelques images sans rien faire : le tableau et les fenêtres prennent leur taille.
    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame(Vec::new());
        }
    }

    fn sees(&self, text: &str) -> bool {
        self.texts.iter().any(|(t, _)| t.contains(text))
    }

    /// Clique sur le n-ième texte égal à `text`, de haut en bas.
    fn click_nth(&mut self, text: &str, n: usize) {
        let found: Vec<Rect> = self.texts.iter().filter(|(t, _)| t == text).map(|(_, r)| *r).collect();
        let rect = found.get(n).unwrap_or_else(|| panic!("« {text} » n° {n} introuvable dans {:?}", self.texts));
        self.click_at(rect.center());
    }

    fn click(&mut self, text: &str) {
        self.click_nth(text, 0);
    }

    fn click_at(&mut self, pos: Pos2) {
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        self.settle();
    }

    fn type_text(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.to_string())]);
    }

    fn press(&mut self, key: Key) {
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        self.settle();
    }

    fn note(&self, puuid: &str) -> Option<String> {
        self.app.logins.get(puuid).note
    }

    fn login(&self, puuid: &str) -> Option<String> {
        self.app.logins.get(puuid).login
    }

    /// Ce qui a été demandé au fil de fond depuis la dernière fois.
    fn asked(&mut self) -> Vec<String> {
        std::iter::from_fn(|| self.commands.try_recv().ok())
            .map(|c| match c {
                Command::RemoveAccount(id) => format!("retirer {id}"),
                Command::RememberLogins(yes) => format!("lire les logins : {yes}"),
                _ => "autre".to_string(),
            })
            .collect()
    }
}

fn collect_texts(shape: &Shape, texts: &mut Vec<(String, Rect)>) {
    match shape {
        Shape::Text(t) => texts.push((t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2()))),
        Shape::Vec(shapes) => shapes.iter().for_each(|s| collect_texts(s, texts)),
        _ => {}
    }
}

fn login(text: &str) -> Login {
    Login::new(text).unwrap()
}

/// « a » a un login et une note, « b » une note, « c » rien.
fn some_logins() -> Logins {
    let mut logins = Logins::default();
    logins.set_remember(true);
    logins.set_login("a", &login("loginun"));
    logins.set_note("a", "compte principal");
    logins.set_note("b", "avec les potes");
    logins
}

const ADD: &str = "ajouter une note";

#[test]
fn a_note_is_written_then_edited_in_place() {
    let mut w = Window::open(Logins::default());
    w.click_nth(ADD, 1);
    w.type_text("avec les potes");
    assert_eq!(w.note("b"), None, "rien n'est gardé avant Entrée");
    w.press(Key::Enter);
    assert_eq!(w.note("b").as_deref(), Some("avec les potes"));
    assert!(w.sees("avec les potes"));

    // Un clic sur la note la rouvre, le curseur à la fin.
    w.click("avec les potes");
    w.type_text(" du lycée");
    w.press(Key::Enter);
    assert_eq!(w.note("b").as_deref(), Some("avec les potes du lycée"));
    assert_eq!((w.note("a"), w.note("c")), (None, None));

    // Vidée, elle est effacée.
    w.click("avec les potes du lycée");
    w.frame(vec![Event::Key {
        key: Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }]);
    w.press(Key::Backspace);
    w.press(Key::Enter);
    assert!(w.app.logins.is_empty());
}

#[test]
fn a_double_click_opens_the_field_and_leaves_it_open() {
    // « a » a un login : le champ s'ouvre sous la ligne où est le lien, pas à sa place.
    let mut logins = some_logins();
    logins.set_note("a", "");
    let mut w = Window::open(logins);
    let link = w.texts.iter().find(|(t, _)| t == ADD).map(|(_, r)| r.center_top()).unwrap();
    let button = |pressed| Event::PointerButton {
        pos: link,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    w.frame(vec![Event::PointerMoved(link)]);
    for pressed in [true, false, true, false] {
        w.frame(vec![button(pressed)]);
    }
    w.settle();
    w.type_text("écrite");
    w.press(Key::Enter);
    assert_eq!(w.note("a").as_deref(), Some("écrite"));
}

#[test]
fn escape_cancels() {
    let mut w = Window::open(some_logins());
    w.click("avec les potes");
    w.type_text(" ???");
    w.press(Key::Escape);
    assert_eq!(w.note("b").as_deref(), Some("avec les potes"));
    assert!(w.app.note_edit.is_none());
}

#[test]
fn leaving_the_field_keeps_the_note() {
    type Leave = fn(&mut Window);
    let ways: [(&str, Leave); 5] = [
        ("clic dans le vide", |w| w.click_at(pos2(600.0, 500.0))),
        ("autre note", |w| w.click_nth(ADD, 0)),
        ("autre onglet", |w| w.click("Progression")),
        ("fenêtre cachée", |w| {
            let ctx = w.ctx.clone();
            w.app.hide_window(&ctx);
        }),
        ("Tab", |w| w.press(Key::Tab)),
    ];
    for (name, leave) in ways {
        let mut w = Window::open(Logins::default());
        w.click_nth(ADD, 1);
        w.type_text("gardée");
        leave(&mut w);
        assert_eq!(w.note("b").as_deref(), Some("gardée"), "{name}");
        assert!(w.app.note_edit.as_ref().is_none_or(|_| name == "autre note"), "{name}");
    }
}

#[test]
fn going_to_another_program_keeps_the_field_open() {
    // Pour aller copier un login ailleurs, puis le coller ici.
    let mut w = Window::open(Logins::default());
    w.click_nth(ADD, 2);
    w.type_text("login : ");
    let leave = |w: &mut Window| {
        w.focused = false;
        w.frame(vec![Event::WindowFocused(false)]);
        w.settle();
    };
    let come_back = |w: &mut Window| {
        w.focused = true;
        w.frame(vec![Event::WindowFocused(true)]);
    };
    leave(&mut w);
    assert_eq!(w.note("c").as_deref(), Some("login :"), "déjà gardée : Windows peut s'éteindre");
    come_back(&mut w);
    w.frame(vec![Event::Paste("logintrois".to_string())]);
    w.press(Key::Enter);
    assert_eq!(w.note("c").as_deref(), Some("login : logintrois"));

    // Échap remet la note d'avant, même après un aller-retour.
    w.click("login : logintrois");
    w.type_text(" ???");
    leave(&mut w);
    assert_eq!(w.note("c").as_deref(), Some("login : logintrois ???"));
    come_back(&mut w);
    w.press(Key::Escape);
    assert_eq!(w.note("c").as_deref(), Some("login : logintrois"));
}

#[test]
fn a_reordered_list_does_not_move_the_note() {
    let mut w = Window::open(Logins::default());
    w.click_nth(ADD, 1);
    w.type_text("pour ");
    {
        // « b » se connecte pendant que tu écris : il passe en tête.
        let mut s = w.app.shared.lock().unwrap();
        let mut list = s.accounts.list.to_vec();
        list.swap(0, 1);
        s.accounts.list = Arc::new(list);
        s.accounts.connected = Some("b".to_string());
    }
    w.settle();
    w.type_text("deux");
    w.press(Key::Enter);
    assert_eq!((w.note("a"), w.note("b").as_deref()), (None, Some("pour deux")));
}

#[test]
fn a_click_copies_the_login() {
    let mut w = Window::open(some_logins());
    w.click("loginun");
    assert_eq!(w.clipboard.as_deref(), Some("loginun"));
    assert!(w.sees("Login de Un#EUW copié."));
    // Souris immobile, la fenêtre se réveille toute seule pour effacer le message.
    let wake = w.wake.lock().unwrap().expect("aucun réveil demandé");
    assert!(wake > Duration::ZERO && wake <= Duration::from_secs(2), "{wake:?}");
    w.time += 3.0;
    w.settle();
    assert!(!w.sees("copié"));
}

#[test]
fn hidden_logins_and_notes_are_only_dots() {
    let mut w = Window::open(some_logins());
    w.click("Masquer");
    // Aussi au survol, avec le temps que les bulles s'affichent.
    let dots: Vec<Pos2> = w.texts.iter().filter(|(t, _)| t == "••••••••").map(|(_, r)| r.center()).collect();
    assert_eq!(dots.len(), 3);
    for pos in &dots {
        w.frame(vec![Event::PointerMoved(*pos)]);
        w.time += 2.0;
        w.settle();
        for text in ["loginun", "compte principal", "avec les potes", ADD] {
            assert!(!w.sees(text), "« {text} » est affiché");
        }
    }
    // Le login se copie quand même, sans s'afficher ; une note ne s'ouvre pas.
    w.click_at(dots[0]);
    assert_eq!(w.clipboard.as_deref(), Some("loginun"));
    assert!(!w.sees("loginun"));
    w.click_at(dots[1]);
    assert!(w.app.note_edit.is_none());
    w.click("Afficher");
    assert!(w.sees("loginun") && w.sees("avec les potes"));
}

#[test]
fn the_login_is_kept_only_if_you_asked() {
    let mut w = Window::open(Logins::default());
    w.app.shared.lock().unwrap().accounts.login = Some(("a".to_string(), login("loginun")));
    w.settle();
    assert!(w.app.logins.is_empty());
    assert!(!w.sees("login pas encore lu"));
    w.app.shared.lock().unwrap().accounts.login = Some(("inconnu".to_string(), login("autre")));
    assert_eq!(w.asked(), [""; 0], "le Riot Client n'est pas interrogé");
    // En stream, on masque avant de retenir le premier login.
    assert!(w.sees("Masquer"));

    w.click("Retenir mes logins");
    assert_eq!(w.asked(), ["lire les logins : true"]);
    assert_eq!(w.login("inconnu"), None, "aucune ligne ne permettrait de l'effacer");
    w.app.shared.lock().unwrap().accounts.login = Some(("a".to_string(), login("loginun")));
    w.settle();
    assert_eq!(w.login("a").as_deref(), Some("loginun"));
    assert!(w.sees("loginun") && w.sees("login pas encore lu"));
    assert_eq!((w.login("b"), w.login("c")), (None, None));
}

#[test]
fn unticking_asks_before_erasing_the_logins() {
    let mut w = Window::open(some_logins());
    assert_eq!(w.asked(), ["lire les logins : true"], "au lancement, si c'était coché");
    w.app.shared.lock().unwrap().accounts.login = Some(("a".to_string(), login("loginun")));
    w.settle();
    w.click("Retenir mes logins");
    assert!(w.sees("Effacer le login retenu ?"));
    for refuse in ["Annuler", "Échap"] {
        match refuse {
            "Échap" => w.press(Key::Escape),
            button => w.click(button),
        }
        assert!(w.app.logins.remember() && w.login("a").is_some(), "{refuse}");
        assert!(!w.sees("Effacer le login retenu ?"), "{refuse}");
        w.click("Retenir mes logins");
    }
    assert_eq!(w.asked(), [""; 0], "rien tant que tu n'as pas répondu");

    w.click("Effacer");
    assert_eq!(w.asked(), ["lire les logins : false"]);
    // Le fil de fond n'a pas encore vu la demande : son login ne revient pas.
    w.settle();
    assert!(!w.app.logins.remember() && w.login("a").is_none());
    assert_eq!(w.note("a").as_deref(), Some("compte principal"), "tes notes restent");

    // Tous les comptes retirés : l'option se décoche encore.
    w.click("Retenir mes logins");
    {
        let accounts = &mut w.app.shared.lock().unwrap().accounts;
        (accounts.login, accounts.list) = (None, Default::default());
        accounts.removed = vec!["a".to_string(), "b".to_string()];
    }
    w.settle();
    w.click("Retenir mes logins");
    assert_eq!(w.asked(), ["lire les logins : true", "lire les logins : false"]);
}

#[test]
fn removing_an_account_asks_first() {
    let mut w = Window::open(some_logins());
    w.asked();
    // « a » est connecté : pas de bouton. Le premier est donc celui de « b ».
    w.click_nth("Retirer", 0);
    assert!(w.sees("Retirer Deux#EUW de la liste ?"));
    w.click("Annuler");
    assert!(w.asked().is_empty() && w.note("b").is_some());

    w.click_nth("Retirer", 0);
    w.app.detail_open = Some("partie".to_string());
    w.click_nth("Retirer", 2); // celui de la question, dessiné par-dessus
    assert_eq!(w.asked(), ["retirer b"]);
    assert!(w.app.detail_open.is_none());
    assert_eq!(w.note("b"), None);
    assert!(w.note("a").is_some() && w.login("a").is_some());

    // Le fil de fond lisait son login à ce moment-là, puis il traite la demande.
    w.app.shared.lock().unwrap().accounts.login = Some(("b".to_string(), login("logindeux")));
    w.settle();
    assert!(w.login("b").is_some());
    w.click_nth(ADD, 0);
    w.type_text("trop tard");
    {
        let mut s = w.app.shared.lock().unwrap();
        s.accounts.login = None;
        s.accounts.removed = vec!["b".to_string()];
    }
    w.focused = false;
    w.settle();
    assert_eq!((w.login("b"), w.note("b")), (None, None));
    assert!(w.app.note_edit.is_none());
    assert!(w.note("a").is_some() && w.login("a").is_some());
}

#[test]
fn a_note_that_repeats_the_login_is_shown_once() {
    let mut logins = some_logins();
    logins.set_note("a", "LoginUn");
    let mut w = Window::open(logins);
    assert!(w.sees("loginun") && !w.sees("LoginUn"));
    // Ouvrir le champ sans rien écrire ne la perd pas (tu peux décocher l'option).
    w.click(ADD);
    w.press(Key::Enter);
    assert_eq!(w.note("a").as_deref(), Some("LoginUn"));
    // Le champ est vide : ce que tu tapes ne se colle pas au login.
    w.click(ADD);
    w.type_text("duo");
    w.press(Key::Enter);
    assert_eq!(w.note("a").as_deref(), Some("duo"));
}

#[test]
fn an_unreadable_file_can_be_set_aside() {
    let dir = std::env::temp_dir().join(format!("valo-tracker-test-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("logins.dat");
    std::fs::write(&file, b"abime").unwrap();
    let mut w = Window::open(Logins::load_from(&file));
    assert!(w.sees("illisibles") && !w.sees(ADD) && !w.sees("Retenir mes logins"));
    // Le login et la note resteraient dans le fichier : « Retirer » attend aussi.
    w.click_nth("Retirer", 0);
    assert!(w.app.confirm.is_none());
    w.click("Repartir de zéro");
    assert!(!w.sees("illisibles") && w.sees(ADD) && w.sees("Retenir mes logins"));
    w.click_nth("Retirer", 0);
    assert!(w.app.confirm.is_some());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "l'ancien fichier est gardé");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Le bouton « Retirer » était coupé dans une fenêtre à la taille de départ.
#[cfg(debug_assertions)]
#[test]
fn the_table_fits_in_the_first_window() {
    let shared = Shared::default();
    *shared.lock().unwrap() = crate::tracker::demo_snapshot();
    let mut w = Window::with_shared(shared, crate::tracker::demo_logins());
    // Hors de la fenêtre, un bouton n'est pas dessiné du tout : on compte aussi.
    let check = |w: &Window| {
        let edges: Vec<f32> = w.texts.iter().filter(|(t, _)| t == "Retirer").map(|(_, r)| r.right()).collect();
        assert!(edges.len() == 5 && edges.iter().all(|right| *right < 1085.0), "{edges:?}");
    };
    check(&w);
    // Aussi pendant qu'une note s'écrit.
    w.click(ADD);
    assert!(w.app.note_edit.is_some());
    check(&w);
}
