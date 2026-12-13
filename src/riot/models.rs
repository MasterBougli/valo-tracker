//! Réponses des serveurs VALORANT (seuls les champs utilisés sont lus).

use serde::Deserialize;
use std::collections::HashMap;

/// `GET core-game/v1/players/{puuid}`
#[derive(Debug, Deserialize)]
pub struct CoreGamePlayer {
    #[serde(rename = "MatchID")]
    pub match_id: String,
}

/// `GET core-game/v1/matches/{matchId}`
#[derive(Debug, Deserialize)]
pub struct CoreGameMatch {
    #[serde(rename = "MapID", default)]
    pub map_id: String,
    #[serde(rename = "ProvisioningFlow", default)]
    pub provisioning_flow: String,
    #[serde(rename = "MatchmakingData", default)]
    pub matchmaking: Option<MatchmakingData>,
    #[serde(rename = "Players", default)]
    pub players: Vec<CoreGameMatchPlayer>,
}

#[derive(Debug, Deserialize)]
pub struct MatchmakingData {
    #[serde(rename = "QueueID", default)]
    pub queue_id: String,
}

#[derive(Debug, Deserialize)]
pub struct CoreGameMatchPlayer {
    #[serde(rename = "Subject")]
    pub subject: String,
    #[serde(rename = "TeamID", default)]
    pub team_id: String,
    #[serde(rename = "CharacterID", default)]
    pub character_id: String,
    #[serde(rename = "PlayerIdentity", default)]
    pub identity: Option<PlayerIdentity>,
    #[serde(rename = "IsCoach", default)]
    pub is_coach: bool,
}

impl CoreGameMatchPlayer {
    /// Le joueur a activé « Masquer mon nom ».
    ///
    /// Si l'info manque (format de réponse changé, champ absent), on considère
    /// le joueur comme masqué : en cas de doute, on ne récupère rien sur lui.
    pub fn is_incognito(&self) -> bool {
        self.identity
            .as_ref()
            .and_then(|i| i.incognito)
            .unwrap_or(true)
    }
}

#[derive(Debug, Deserialize)]
pub struct PlayerIdentity {
    #[serde(rename = "Incognito", default)]
    pub incognito: Option<bool>,
}

/// `PUT name-service/v2/players`
#[derive(Debug, Deserialize)]
pub struct NameEntry {
    #[serde(rename = "Subject")]
    pub subject: String,
    #[serde(rename = "GameName", default)]
    pub game_name: String,
    #[serde(rename = "TagLine", default)]
    pub tag_line: String,
}

/// `GET mmr/v1/players/{puuid}`
#[derive(Debug, Default, Deserialize)]
pub struct Mmr {
    #[serde(rename = "QueueSkills", default)]
    pub queue_skills: HashMap<String, QueueSkill>,
    #[serde(rename = "LatestCompetitiveUpdate", default)]
    pub latest_competitive_update: Option<CompetitiveUpdate>,
}

#[derive(Debug, Default, Deserialize)]
pub struct QueueSkill {
    #[serde(rename = "SeasonalInfoBySeasonID", default)]
    pub seasonal_info: Option<HashMap<String, SeasonalInfo>>,
}

#[derive(Debug, Default, Deserialize)]
pub struct SeasonalInfo {
    #[serde(rename = "CompetitiveTier", default)]
    pub competitive_tier: u32,
    #[serde(rename = "RankedRating", default)]
    pub ranked_rating: i64,
}

#[derive(Debug, Default, Deserialize)]
pub struct CompetitiveUpdate {
    #[serde(rename = "TierAfterUpdate", default)]
    pub tier_after_update: u32,
    #[serde(rename = "RankedRatingAfterUpdate", default)]
    pub ranked_rating_after_update: i64,
}

/// `GET match-history/v1/history/{puuid}`
#[derive(Debug, Deserialize)]
pub struct MatchHistory {
    #[serde(rename = "History", default)]
    pub history: Vec<MatchHistoryEntry>,
}

#[derive(Debug, Deserialize)]
pub struct MatchHistoryEntry {
    #[serde(rename = "MatchID")]
    pub match_id: String,
}

/// `GET match-details/v1/matches/{matchId}`
///
/// Volontairement, on ne lit ni `gameName` ni `tagLine` : seules les stats
/// comptent, et uniquement pour les joueurs déjà visibles dans la partie.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchDetails {
    #[serde(default)]
    pub players: Vec<MatchDetailsPlayer>,
    #[serde(default)]
    pub round_results: Option<Vec<RoundResult>>,
}

#[derive(Debug, Deserialize)]
pub struct MatchDetailsPlayer {
    pub subject: String,
    #[serde(default)]
    pub stats: Option<PlayerMatchStats>,
}

#[derive(Debug, Default, Deserialize)]
pub struct PlayerMatchStats {
    #[serde(default)]
    pub kills: u32,
    #[serde(default)]
    pub deaths: u32,
    #[serde(default)]
    pub assists: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoundResult {
    #[serde(default)]
    pub player_stats: Option<Vec<RoundPlayerStats>>,
}

#[derive(Debug, Deserialize)]
pub struct RoundPlayerStats {
    pub subject: String,
    #[serde(default)]
    pub damage: Option<Vec<DamageEntry>>,
}

#[derive(Debug, Default, Deserialize)]
pub struct DamageEntry {
    #[serde(default)]
    pub headshots: u32,
    #[serde(default)]
    pub bodyshots: u32,
    #[serde(default)]
    pub legshots: u32,
}

/// `GET content-service/v3/content`
#[derive(Debug, Deserialize)]
pub struct Content {
    #[serde(rename = "Seasons", default)]
    pub seasons: Vec<Season>,
}

#[derive(Debug, Deserialize)]
pub struct Season {
    #[serde(rename = "ID")]
    pub id: String,
    #[serde(rename = "Type", default)]
    pub kind: String,
    #[serde(rename = "IsActive", default)]
    pub is_active: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incognito_is_read_and_fails_closed() {
        let json = r#"{
            "MapID": "/Game/Maps/Ascent/Ascent",
            "ProvisioningFlow": "Matchmaking",
            "MatchmakingData": { "QueueID": "competitive", "IsRanked": true },
            "Players": [
                { "Subject": "a", "TeamID": "Blue", "CharacterID": "x",
                  "PlayerIdentity": { "Subject": "a", "Incognito": false, "HideAccountLevel": false },
                  "IsCoach": false },
                { "Subject": "b", "TeamID": "Red", "CharacterID": "y",
                  "PlayerIdentity": { "Subject": "b", "Incognito": true, "HideAccountLevel": true },
                  "IsCoach": false },
                { "Subject": "c", "TeamID": "Red", "CharacterID": "z" },
                { "Subject": "d", "TeamID": "Red", "CharacterID": "w",
                  "PlayerIdentity": { "Subject": "d" } }
            ]
        }"#;
        let m: CoreGameMatch = serde_json::from_str(json).unwrap();
        let hidden: Vec<bool> = m.players.iter().map(|p| p.is_incognito()).collect();
        // a : visible ; b : masqué ; c et d : info absente -> traités comme masqués.
        assert_eq!(hidden, vec![false, true, true, true]);
        assert_eq!(m.matchmaking.unwrap().queue_id, "competitive");
    }
}
