//! Images du jeu : téléchargées une fois, en tâche de fond (voir [`crate::images`]).

use super::*;
use crate::images;

impl Tracker {
    /// Lance le téléchargement dès que la liste des images est connue, puis
    /// prévient la fenêtre quand il est fini. Ne bloque jamais le tableau.
    pub(super) fn ensure_images(&mut self) {
        if let Some(task) = &self.images_task {
            if task.is_finished() {
                self.images_task = None;
                self.update(|s| s.images_version += 1);
            }
            return;
        }
        if self.images_started || !self.settings.show_images || self.content.images().is_empty() {
            return;
        }
        let Some(dir) = images::dir() else { return };
        self.images_started = true;
        let (http, list) = (self.http.clone(), self.content.images().to_vec());
        self.images_task = Some(tokio::spawn(async move {
            let (_, failed) = images::download_missing(&http, &dir, &list).await;
            if failed > 0 {
                // Réessayé au prochain lancement.
                crate::journal::error(&format!("Images du jeu : {failed} téléchargement(s) en échec"));
            }
        }));
    }
}
