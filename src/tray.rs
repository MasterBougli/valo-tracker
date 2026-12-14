//! Icône dans la zone de notification : clic gauche pour afficher ou cacher
//! la fenêtre, clic droit pour le menu (Afficher, Quitter).

use anyhow::Result;
use eframe::egui;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum TrayAction {
    Toggle,
    Show,
    Quit,
}

pub struct Tray {
    _icon: TrayIcon,
    show: MenuItem,
    quit: MenuItem,
    /// Langue des textes du menu actuellement affichés.
    english: bool,
    actions: Receiver<TrayAction>,
}

impl Tray {
    /// À créer sur le thread de la fenêtre (celui qui fait tourner la boucle d'événements).
    pub fn new(ctx: &egui::Context) -> Result<Self> {
        let show = MenuItem::with_id("show", t!("Afficher", "Show"), true, None);
        let quit = MenuItem::with_id("quit", t!("Quitter", "Quit"), true, None);
        let menu = Menu::with_items(&[&show, &quit])?;
        let size = 32;
        let icon = TrayIconBuilder::new()
            .with_icon(Icon::from_rgba(crate::icon::rgba(size), size, size)?)
            .with_tooltip("Valo Tracker")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()?;

        // Les événements arrivent sur un autre fil : on les transmet et on réveille la fenêtre,
        // même cachée (eframe appelle alors `App::logic`).
        let (tx, actions) = mpsc::channel();
        let (click_tx, click_ctx) = (tx.clone(), ctx.clone());
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = click_tx.send(TrayAction::Toggle);
                click_ctx.request_repaint();
            }
        }));
        let menu_ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let action = if event.id() == "quit" {
                TrayAction::Quit
            } else {
                TrayAction::Show
            };
            let _ = tx.send(action);
            menu_ctx.request_repaint();
        })));
        Ok(Self {
            _icon: icon,
            show,
            quit,
            english: crate::i18n::english(),
            actions,
        })
    }

    /// Met les textes du menu dans la langue courante (à appeler à chaque image).
    pub fn sync_language(&mut self) {
        let english = crate::i18n::english();
        if english != self.english {
            self.english = english;
            self.show.set_text(t!("Afficher", "Show"));
            self.quit.set_text(t!("Quitter", "Quit"));
        }
    }

    pub fn next_action(&self) -> Option<TrayAction> {
        self.actions.try_recv().ok()
    }
}
