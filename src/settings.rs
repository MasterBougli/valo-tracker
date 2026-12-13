//! Réglages de l'utilisateur, sauvegardés par eframe entre deux lancements.

use serde::{Deserialize, Serialize};

/// Mode de jeu utilisé pour filtrer les parties.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum QueueFilter {
    Competitive,
    Unrated,
    Swiftplay,
    All,
}

impl QueueFilter {
    pub const ALL: [QueueFilter; 4] = [
        QueueFilter::Competitive,
        QueueFilter::Unrated,
        QueueFilter::Swiftplay,
        QueueFilter::All,
    ];

    /// Valeur du paramètre `queue` côté serveur (`None` = tous les modes).
    pub fn api_value(self) -> Option<&'static str> {
        match self {
            QueueFilter::Competitive => Some("competitive"),
            QueueFilter::Unrated => Some("unrated"),
            QueueFilter::Swiftplay => Some("swiftplay"),
            QueueFilter::All => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            QueueFilter::Competitive => "Compétition",
            QueueFilter::Unrated => "Non classée",
            QueueFilter::Swiftplay => "Swiftplay",
            QueueFilter::All => "Tous les modes",
        }
    }

    pub fn accepts(self, queue_id: &str) -> bool {
        self.api_value().is_none_or(|q| q == queue_id)
    }
}

pub const LIVE_MATCH_CHOICES: [usize; 3] = [5, 10, 20];
pub const HISTORY_CHOICES: [usize; 3] = [20, 50, 100];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Parties utilisées pour les stats des joueurs de la partie en cours.
    pub live_matches: usize,
    /// Mode de ces parties.
    pub live_queue: QueueFilter,
    /// Nombre de tes dernières parties demandées au serveur à chaque mise à jour.
    pub history_size: usize,
    pub always_on_top: bool,
    /// Moins de colonnes dans le tableau de la partie en cours.
    pub compact: bool,
    /// Le bouton Fermer réduit dans la zone de notification au lieu de quitter.
    pub close_to_tray: bool,
    /// Badge « smurf ? » à côté des joueurs qui jouent nettement au-dessus de leur rang.
    pub show_smurf: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            live_matches: 5,
            live_queue: QueueFilter::Competitive,
            history_size: 20,
            always_on_top: false,
            compact: false,
            close_to_tray: false,
            show_smurf: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_take_defaults() {
        let s: Settings = serde_json::from_str(r#"{ "compact": true }"#).unwrap();
        assert!(s.compact);
        assert_eq!(s.live_matches, 5);
        assert_eq!(s.live_queue, QueueFilter::Competitive);
    }

    #[test]
    fn queue_filter() {
        assert!(QueueFilter::All.accepts("deathmatch"));
        assert!(QueueFilter::Competitive.accepts("competitive"));
        assert!(!QueueFilter::Competitive.accepts("unrated"));
        assert_eq!(QueueFilter::All.api_value(), None);
    }
}
