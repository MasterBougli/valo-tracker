//! Mode `--watch` : un petit processus sans fenêtre, lancé à l'ouverture de
//! session, qui ouvre le tracker quand VALORANT démarre.
//!
//! Il ne fait rien d'autre que regarder la liste des processus toutes les
//! 5 secondes (quelques Mo de RAM, pas de réseau). Il s'arrête tout seul dès
//! que le lancement automatique est désactivé dans les paramètres, ou confié à
//! une autre version du tracker.

use crate::platform::{self, NamedMutex};
use std::time::Duration;

const POLL_INTERVAL: Duration = Duration::from_secs(5);

pub fn run() {
    let Some(_single_instance) = take_over() else {
        return;
    };
    // Si VALORANT tourne déjà quand on active l'option, on n'ouvre rien tout de suite.
    let mut was_running = platform::is_process_running(platform::VALORANT_PROCESS);
    loop {
        std::thread::sleep(POLL_INTERVAL);
        if !platform::autostart_is_ours() {
            return;
        }
        let running = platform::is_process_running(platform::VALORANT_PROCESS);
        if running && !was_running {
            open_tracker();
        }
        was_running = running;
    }
}

/// Celui d'une autre version met quelques secondes à voir qu'il est remplacé.
fn take_over() -> Option<NamedMutex> {
    (0..4).find_map(|attempt| {
        if attempt > 0 {
            std::thread::sleep(POLL_INTERVAL);
        }
        NamedMutex::acquire(platform::WATCHER_MUTEX)
    })
}

fn open_tracker() {
    // Déjà ouvert (peut-être caché dans la zone de notification) : on le réaffiche.
    if platform::request_show() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).spawn();
    }
}
