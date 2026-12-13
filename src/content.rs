//! Noms lisibles : agents et cartes (valorant-api.com), rangs et modes.

use anyhow::Result;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Default, Clone)]
pub struct Content {
    agents: HashMap<String, String>,
    maps: HashMap<String, String>,
}

#[derive(Deserialize)]
struct ApiList<T> {
    data: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiAgent {
    uuid: String,
    display_name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiMap {
    display_name: String,
    #[serde(default)]
    map_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiVersion {
    riot_client_version: String,
}

const API: &str = "https://valorant-api.com/v1";

impl Content {
    /// Données statiques du jeu (aucune donnée de joueur n'est envoyée).
    pub async fn fetch(http: &reqwest::Client) -> Result<Self> {
        let agents: ApiList<ApiAgent> = http
            .get(format!("{API}/agents?isPlayableCharacter=true&language=fr-FR"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let maps: ApiList<ApiMap> = http
            .get(format!("{API}/maps?language=fr-FR"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(Self {
            agents: agents
                .data
                .into_iter()
                .map(|a| (a.uuid.to_lowercase(), a.display_name))
                .collect(),
            maps: maps
                .data
                .into_iter()
                .filter_map(|m| Some((m.map_url?, m.display_name)))
                .collect(),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.agents.is_empty()
    }

    /// Quelques noms pour la démo (version debug).
    #[cfg(debug_assertions)]
    pub fn demo() -> Self {
        let agents = ["Jett", "Sova", "Omen", "Killjoy", "Sage", "Raze", "Reyna", "Cypher"];
        let maps = ["Ascent", "Bind", "Haven", "Lotus", "Sunset"];
        Self {
            agents: agents
                .iter()
                .map(|a| (a.to_lowercase(), a.to_string()))
                .collect(),
            maps: maps
                .iter()
                .map(|m| (format!("/Game/Maps/{m}/{m}"), m.to_string()))
                .collect(),
        }
    }

    pub fn agent_name(&self, character_id: &str) -> String {
        self.agents
            .get(&character_id.to_lowercase())
            .cloned()
            .unwrap_or_else(|| "?".to_string())
    }

    /// `MapID` ressemble à `/Game/Maps/Ascent/Ascent`.
    pub fn map_name(&self, map_id: &str) -> String {
        self.maps.get(map_id).cloned().unwrap_or_else(|| {
            map_id
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("Carte inconnue")
                .to_string()
        })
    }
}

/// Version du client, si elle n'est pas dans le log du jeu.
pub async fn fetch_client_version(http: &reqwest::Client) -> Result<String> {
    let v: ApiListOne<ApiVersion> = http
        .get(format!("{API}/version"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(v.data.riot_client_version)
}

#[derive(Deserialize)]
struct ApiListOne<T> {
    data: T,
}

const TIER_GROUPS: [&str; 8] = [
    "Fer", "Bronze", "Argent", "Or", "Platine", "Diamant", "Ascendant", "Immortel",
];

/// Indice du palier : 0 = Fer … 7 = Immortel, 8 = Radiant. `None` si non classé.
pub fn tier_group(tier: u32) -> Option<usize> {
    match tier {
        3..=26 => Some(((tier - 3) / 3) as usize),
        27 => Some(8),
        _ => None,
    }
}

pub fn tier_name(tier: u32) -> String {
    match tier_group(tier) {
        None => "Non classé".to_string(),
        Some(8) => "Radiant".to_string(),
        Some(g) => format!("{} {}", TIER_GROUPS[g], (tier - 3) % 3 + 1),
    }
}

pub fn queue_name(queue_id: &str, custom: bool) -> String {
    if custom {
        return "Partie personnalisée".to_string();
    }
    match queue_id {
        "competitive" => "Compétition".to_string(),
        "unrated" => "Non classée".to_string(),
        "deathmatch" => "Combat à mort".to_string(),
        "premier" => "Premier".to_string(),
        "" => "Mode inconnu".to_string(),
        other => {
            let mut chars = other.chars();
            chars
                .next()
                .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tier_names() {
        assert_eq!(tier_name(0), "Non classé");
        assert_eq!(tier_name(3), "Fer 1");
        assert_eq!(tier_name(14), "Or 3");
        assert_eq!(tier_name(21), "Ascendant 1");
        assert_eq!(tier_name(26), "Immortel 3");
        assert_eq!(tier_name(27), "Radiant");
    }

    #[test]
    fn map_name_fallback() {
        let c = Content::default();
        assert_eq!(c.map_name("/Game/Maps/Ascent/Ascent"), "Ascent");
        assert_eq!(c.agent_name("ABC"), "?");
    }

    #[test]
    fn queue_names() {
        assert_eq!(queue_name("competitive", false), "Compétition");
        assert_eq!(queue_name("swiftplay", false), "Swiftplay");
        assert_eq!(queue_name("competitive", true), "Partie personnalisée");
    }
}
