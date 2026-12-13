//! Serveurs VALORANT (GLZ, PD, shared), authentifiés avec les jetons du Riot Client.

use super::local::{Deployment, Entitlements};
use super::models::*;
use anyhow::{Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue, RETRY_AFTER};
use reqwest::{Client, Method, StatusCode};
use serde::de::DeserializeOwned;
use std::time::Duration;

const CLIENT_PLATFORM: &str = r#"{"platformType":"PC","platformOS":"Windows","platformOSVersion":"10.0.19042.1.256.64bit","platformChipset":"Unknown"}"#;
const MAX_ATTEMPTS: u32 = 5;

pub struct RemoteApi {
    http: Client,
    headers: HeaderMap,
    pd: String,
    glz: String,
    shared: String,
}

impl RemoteApi {
    pub fn new(
        http: Client,
        dep: &Deployment,
        client_version: &str,
        ent: &Entitlements,
    ) -> Result<Self> {
        let mut headers = HeaderMap::new();
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {}", ent.access_token))?,
        );
        headers.insert("X-Riot-Entitlements-JWT", HeaderValue::from_str(&ent.token)?);
        headers.insert("X-Riot-ClientVersion", HeaderValue::from_str(client_version)?);
        headers.insert(
            "X-Riot-ClientPlatform",
            HeaderValue::from_str(&B64.encode(CLIENT_PLATFORM))?,
        );
        Ok(Self {
            http,
            headers,
            pd: format!("https://pd.{}.a.pvp.net", dep.shard),
            glz: format!("https://glz-{}-1.{}.a.pvp.net", dep.region, dep.shard),
            shared: format!("https://shared.{}.a.pvp.net", dep.shard),
        })
    }

    /// `Ok(None)` sur un 404. Réessaie après un 429 (limite de requêtes).
    async fn request<T: DeserializeOwned>(
        &self,
        method: Method,
        url: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<Option<T>> {
        let endpoint = describe(url);
        let mut backoff = Duration::from_secs(2);
        for _ in 0..MAX_ATTEMPTS {
            let mut req = self
                .http
                .request(method.clone(), url)
                .headers(self.headers.clone());
            if let Some(body) = body {
                req = req.json(body);
            }
            let resp = req.send().await?;
            match resp.status() {
                StatusCode::NOT_FOUND => return Ok(None),
                StatusCode::TOO_MANY_REQUESTS => {
                    let wait = resp
                        .headers()
                        .get(RETRY_AFTER)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|s| s.trim().parse::<u64>().ok())
                        .map(Duration::from_secs)
                        .unwrap_or(backoff);
                    tokio::time::sleep(wait.min(Duration::from_secs(30))).await;
                    backoff *= 2;
                }
                s if s.is_success() => return Ok(Some(resp.json().await?)),
                s => bail!("{endpoint} : HTTP {s}"),
            }
        }
        bail!("{endpoint} : trop de requêtes, réessaie plus tard")
    }

    async fn get<T: DeserializeOwned>(&self, url: &str) -> Result<Option<T>> {
        self.request(Method::GET, url, None).await
    }

    /// ID de la partie en cours (phase de jeu), ou `None` hors partie.
    pub async fn current_match_id(&self, puuid: &str) -> Result<Option<String>> {
        let url = format!("{}/core-game/v1/players/{puuid}", self.glz);
        Ok(self
            .get::<CoreGamePlayer>(&url)
            .await?
            .map(|p| p.match_id))
    }

    /// Le joueur est en sélection d'agent.
    pub async fn in_agent_select(&self, puuid: &str) -> Result<bool> {
        let url = format!("{}/pregame/v1/players/{puuid}", self.glz);
        Ok(self.get::<serde_json::Value>(&url).await?.is_some())
    }

    pub async fn current_match(&self, match_id: &str) -> Result<CoreGameMatch> {
        let url = format!("{}/core-game/v1/matches/{match_id}", self.glz);
        self.get(&url)
            .await?
            .ok_or_else(|| anyhow!("la partie en cours est introuvable"))
    }

    /// Pseudos `GameName#TagLine`. N'appeler qu'avec des joueurs non masqués.
    pub async fn names(&self, puuids: &[String]) -> Result<Vec<NameEntry>> {
        if puuids.is_empty() {
            return Ok(Vec::new());
        }
        let url = format!("{}/name-service/v2/players", self.pd);
        let body = serde_json::to_value(puuids)?;
        Ok(self
            .request(Method::PUT, &url, Some(&body))
            .await?
            .unwrap_or_default())
    }

    pub async fn mmr(&self, puuid: &str) -> Result<Mmr> {
        let url = format!("{}/mmr/v1/players/{puuid}", self.pd);
        Ok(self.get(&url).await?.unwrap_or_default())
    }

    /// IDs des `count` dernières parties classées.
    pub async fn competitive_history(&self, puuid: &str, count: usize) -> Result<Vec<String>> {
        let url = format!(
            "{}/match-history/v1/history/{puuid}?startIndex=0&endIndex={count}&queue=competitive",
            self.pd
        );
        Ok(self
            .get::<MatchHistory>(&url)
            .await?
            .map(|h| h.history.into_iter().map(|e| e.match_id).collect())
            .unwrap_or_default())
    }

    pub async fn match_details(&self, match_id: &str) -> Result<MatchDetails> {
        let url = format!("{}/match-details/v1/matches/{match_id}", self.pd);
        self.get(&url)
            .await?
            .ok_or_else(|| anyhow!("détails de partie introuvables"))
    }

    /// ID de l'acte classé en cours.
    pub async fn active_act(&self) -> Result<Option<String>> {
        let url = format!("{}/content-service/v3/content", self.shared);
        let content: Option<Content> = self.get(&url).await?;
        Ok(content.and_then(|c| {
            c.seasons
                .into_iter()
                .find(|s| s.is_active && s.kind.eq_ignore_ascii_case("act"))
                .map(|s| s.id)
        }))
    }
}

/// Nom court d'un endpoint pour les messages d'erreur (sans PUUID ni jeton).
fn describe(url: &str) -> &'static str {
    const KNOWN: [(&str, &str); 7] = [
        ("/core-game/v1/players/", "partie en cours"),
        ("/core-game/v1/matches/", "détails de la partie en cours"),
        ("/pregame/", "sélection d'agent"),
        ("/name-service/", "pseudos"),
        ("/mmr/", "rang"),
        ("/match-history/", "historique"),
        ("/match-details/", "détails de partie"),
    ];
    KNOWN
        .iter()
        .find(|(path, _)| url.contains(path))
        .map(|(_, name)| *name)
        .unwrap_or("serveurs VALORANT")
}
