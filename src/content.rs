//! Noms lisibles : agents, cartes et armes (valorant-api.com), rangs et modes,
//! et la liste des images du jeu (voir [`crate::images`]).

use crate::images::{self, Kind};
use anyhow::Result;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Default, Clone)]
pub struct Content {
    agents: HashMap<String, String>,
    maps: HashMap<String, String>,
    /// UUID en minuscules : nom et catégorie.
    weapons: HashMap<String, (String, WeaponCategory)>,
    /// Rôle de chaque agent (UUID en minuscules), dans la langue de l'API.
    roles: HashMap<String, String>,
    /// Images à garder sur le disque : nom du fichier et adresse.
    images: Vec<(String, String)>,
}

/// Catégorie d'arme, pour classer tes manches par achat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponCategory {
    Sidearm,
    Smg,
    Shotgun,
    Rifle,
    Sniper,
    Heavy,
    Melee,
}

impl WeaponCategory {
    /// `EEquippableCategory::Rifle` -> `Rifle`.
    fn from_api(category: &str) -> Option<Self> {
        Some(match category.rsplit("::").next()? {
            "Sidearm" => Self::Sidearm,
            "SMG" => Self::Smg,
            "Shotgun" => Self::Shotgun,
            "Rifle" => Self::Rifle,
            "Sniper" => Self::Sniper,
            "Heavy" => Self::Heavy,
            "Melee" => Self::Melee,
            _ => return None,
        })
    }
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
    /// Petit portrait rond (64 px, quelques Ko) : les autres font 1024 px.
    #[serde(default)]
    minimap_portrait: Option<String>,
    #[serde(default)]
    role: Option<ApiRole>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiRole {
    display_name: String,
    #[serde(default)]
    display_icon: Option<String>,
}

#[derive(Deserialize)]
struct ApiTierSet {
    tiers: Vec<ApiTier>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiTier {
    tier: u32,
    #[serde(default)]
    small_icon: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiMap {
    display_name: String,
    #[serde(default)]
    map_url: Option<String>,
    #[serde(default)]
    list_view_icon: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiWeapon {
    uuid: String,
    display_name: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    kill_stream_icon: Option<String>,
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
        // Les noms d'armes sont les mêmes dans toutes les langues. Facultatif :
        // sans elles, seuls les noms d'armes manquent.
        let weapons = fetch_weapons(http).await.unwrap_or_default();
        // Facultatif aussi : sans eux, seuls les insignes de rang manquent.
        let tiers = fetch_tiers(http).await.unwrap_or_default();

        let mut images = Vec::new();
        let mut add = |kind: Kind, name: &str, url: Option<&String>| {
            if let Some(url) = url {
                images.push((images::file_name(kind, name), url.clone()));
            }
        };
        for a in &agents.data {
            add(Kind::Agent, &a.display_name, a.minimap_portrait.as_ref());
            if let Some(role) = &a.role {
                add(Kind::Role, &role.display_name, role.display_icon.as_ref());
            }
        }
        for m in &maps.data {
            add(Kind::Map, &m.display_name, m.list_view_icon.as_ref());
        }
        for w in &weapons {
            add(Kind::Weapon, &w.display_name, w.kill_stream_icon.as_ref());
        }
        for t in &tiers {
            add(Kind::Tier, &t.tier.to_string(), t.small_icon.as_ref());
        }
        images.sort();
        images.dedup_by(|a, b| a.0 == b.0);

        Ok(Self {
            images,
            roles: agents
                .data
                .iter()
                .filter_map(|a| Some((a.uuid.to_lowercase(), a.role.as_ref()?.display_name.clone())))
                .collect(),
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
            weapons: weapons
                .into_iter()
                .filter_map(|w| {
                    let category = WeaponCategory::from_api(&w.category)?;
                    Some((w.uuid.to_lowercase(), (w.display_name, category)))
                })
                .collect(),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.agents.is_empty()
    }

    /// Quelques noms pour la démo (version debug).
    #[cfg(debug_assertions)]
    pub fn demo() -> Self {
        let agents = [
            "Jett", "Sova", "Omen", "Killjoy", "Sage", "Raze", "Reyna", "Cypher", "Breach", "Viper",
        ];
        let maps = ["Ascent", "Bind", "Haven", "Lotus", "Sunset"];
        use WeaponCategory::*;
        let weapons = [
            ("classic", Sidearm), ("ghost", Sidearm), ("sheriff", Sidearm), ("spectre", Smg),
            ("judge", Shotgun), ("vandal", Rifle), ("phantom", Rifle), ("operator", Sniper),
            ("odin", Heavy),
        ];
        let role = |a: &str| match a {
            "Jett" | "Raze" | "Reyna" => "Duelliste",
            "Sova" | "Breach" => "Initiateur",
            "Omen" | "Viper" => "Contrôleur",
            _ => "Sentinelle",
        };
        Self {
            images: Vec::new(),
            roles: agents.iter().map(|a| (a.to_lowercase(), role(a).to_string())).collect(),
            weapons: weapons
                .iter()
                .map(|(w, c)| {
                    let mut name = w.to_string();
                    name[..1].make_ascii_uppercase();
                    (w.to_string(), (name, *c))
                })
                .collect(),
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

    /// Nom d'une arme ou d'une clé de [`crate::advanced`] (capacités, couteau…).
    pub fn weapon_name(&self, key: &str) -> String {
        use crate::advanced::{ABILITY, MELEE, SPIKE};
        match key {
            ABILITY => t!("Capacités", "Abilities").to_string(),
            MELEE => t!("Couteau", "Knife").to_string(),
            SPIKE => "Spike".to_string(),
            "" => t!("Aucune", "None").to_string(),
            _ => self
                .weapons
                .get(key)
                .map(|(name, _)| name.clone())
                .unwrap_or_else(|| t!("Autre", "Other").to_string()),
        }
    }

    /// Rôle de l'agent (« Duelliste »…), dans la langue de l'API.
    pub fn agent_role(&self, character_id: &str) -> Option<&str> {
        self.roles.get(&character_id.to_lowercase()).map(String::as_str)
    }

    /// Toutes les images du jeu : nom du fichier et adresse.
    pub fn images(&self) -> &[(String, String)] {
        &self.images
    }

    /// Nom d'arme, seulement pour une vraie arme (pas « Capacités », « Couteau »…).
    pub fn real_weapon_name(&self, key: &str) -> Option<&str> {
        self.weapons.get(key).map(|(name, _)| name.as_str())
    }

    pub fn weapon_category(&self, key: &str) -> Option<WeaponCategory> {
        self.weapons.get(key).map(|(_, c)| *c)
    }

    /// `MapID` ressemble à `/Game/Maps/Ascent/Ascent`.
    pub fn map_name(&self, map_id: &str) -> String {
        self.maps.get(map_id).cloned().unwrap_or_else(|| {
            map_id
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or(t!("Carte inconnue", "Unknown map"))
                .to_string()
        })
    }
}

/// Les rangs du dernier jeu de rangs publié (avec leurs insignes).
async fn fetch_tiers(http: &reqwest::Client) -> Result<Vec<ApiTier>> {
    let sets: ApiList<ApiTierSet> = http
        .get(format!("{API}/competitivetiers"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(sets.data.into_iter().next_back().map(|s| s.tiers).unwrap_or_default())
}

async fn fetch_weapons(http: &reqwest::Client) -> Result<Vec<ApiWeapon>> {
    let list: ApiList<ApiWeapon> = http
        .get(format!("{API}/weapons?language=en-US"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(list.data)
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
const TIER_GROUPS_EN: [&str; 8] = [
    "Iron", "Bronze", "Silver", "Gold", "Platinum", "Diamond", "Ascendant", "Immortal",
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
        None => t!("Non classé", "Unranked").to_string(),
        Some(8) => "Radiant".to_string(),
        Some(g) => {
            let group = t!(TIER_GROUPS[g], TIER_GROUPS_EN[g]);
            format!("{group} {}", (tier - 3) % 3 + 1)
        }
    }
}

pub fn queue_name(queue_id: &str, custom: bool) -> String {
    if custom {
        return t!("Partie personnalisée", "Custom game").to_string();
    }
    match queue_id {
        "competitive" => t!("Compétition", "Competitive").to_string(),
        "unrated" => t!("Non classée", "Unrated").to_string(),
        "deathmatch" => t!("Combat à mort", "Deathmatch").to_string(),
        "hurm" => t!("Combat à mort par équipe", "Team Deathmatch").to_string(),
        "ggteam" => t!("Escalade", "Escalation").to_string(),
        "spikerush" => "Spike Rush".to_string(),
        "premier" => "Premier".to_string(),
        "" => t!("Mode inconnu", "Unknown mode").to_string(),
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
mod tests;
