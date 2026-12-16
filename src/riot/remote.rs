//! Serveurs VALORANT (GLZ, PD, shared), authentifiés avec les jetons du Riot Client.

use super::local::{Deployment, Entitlements};
use super::models::*;
use crate::stats::Acts;
use anyhow::{Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue, RETRY_AFTER};
use reqwest::{Client, Method, StatusCode};
use serde::de::DeserializeOwned;
use std::time::Duration;

const CLIENT_PLATFORM: &str = r#"{"platformType":"PC","platformOS":"Windows","platformOSVersion":"10.0.19042.1.256.64bit","platformChipset":"Unknown"}"#;
const MAX_ATTEMPTS: u32 = 5;
/// Taille des pages d'historique demandées au serveur.
const PAGE_SIZE: usize = 20;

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
                s => bail!("{}", tf!("{endpoint} : HTTP {s}", "{endpoint}: HTTP {s}")),
            }
        }
        bail!(
            "{}",
            tf!(
                "{endpoint} : trop de requêtes, réessaie plus tard",
                "{endpoint}: too many requests, try again later"
            )
        )
    }

    async fn get<T: DeserializeOwned>(&self, url: &str) -> Result<Option<T>> {
        self.request(Method::GET, url, None).await
    }

    /// ID de la partie en cours (phase de jeu), ou `None` hors partie.
    pub async fn current_match_id(&self, puuid: &str) -> Result<Option<String>> {
        let url = format!("{}/core-game/v1/players/{puuid}", self.glz);
        Ok(self.get::<MatchRef>(&url).await?.map(|p| p.match_id))
    }

    /// ID de la sélection d'agent en cours, ou `None`.
    pub async fn pregame_match_id(&self, puuid: &str) -> Result<Option<String>> {
        let url = format!("{}/pregame/v1/players/{puuid}", self.glz);
        Ok(self.get::<MatchRef>(&url).await?.map(|p| p.match_id))
    }

    /// `None` si la sélection d'agent vient de se terminer (ou d'être annulée).
    pub async fn pregame_match(&self, match_id: &str) -> Result<Option<PregameMatch>> {
        let url = format!("{}/pregame/v1/matches/{match_id}", self.glz);
        self.get(&url).await
    }

    /// Les membres de ton groupe, toi compris.
    pub async fn party_members(&self, puuid: &str) -> Result<Vec<String>> {
        let url = format!("{}/parties/v1/players/{puuid}", self.glz);
        let Some(party) = self.get::<PartyRef>(&url).await? else {
            return Ok(Vec::new());
        };
        if party.party_id.is_empty() {
            return Ok(Vec::new());
        }
        let url = format!("{}/parties/v1/parties/{}", self.glz, party.party_id);
        Ok(self
            .get::<Party>(&url)
            .await?
            .map(|p| p.members.into_iter().map(|m| m.subject).collect())
            .unwrap_or_default())
    }

    pub async fn current_match(&self, match_id: &str) -> Result<CoreGameMatch> {
        let url = format!("{}/core-game/v1/matches/{match_id}", self.glz);
        self.get(&url)
            .await?
            .ok_or_else(|| anyhow!(t!("la partie en cours est introuvable", "the current match was not found")))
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

    /// Sanctions du compte connecté (le jeton dit de quel compte il s'agit).
    pub async fn penalties(&self) -> Result<PenaltiesResponse> {
        let url = format!("{}/restrictions/v3/penalties", self.pd);
        Ok(self.get(&url).await?.unwrap_or_default())
    }

    /// Niveau du compte connecté. Refusé par le jeu pour tout autre compte.
    pub async fn account_level(&self, puuid: &str) -> Result<Option<u32>> {
        let url = format!("{}/account-xp/v1/players/{puuid}", self.pd);
        let xp: Option<AccountXp> = self.get(&url).await?;
        Ok(xp.and_then(|x| x.progress).map(|p| p.level))
    }

    pub async fn mmr(&self, puuid: &str) -> Result<Mmr> {
        let url = format!("{}/mmr/v1/players/{puuid}", self.pd);
        Ok(self.get(&url).await?.unwrap_or_default())
    }

    /// IDs des `count` dernières parties (`queue` : `competitive`, `unrated`… ou toutes).
    pub async fn match_history(
        &self,
        puuid: &str,
        count: usize,
        queue: Option<&str>,
    ) -> Result<Vec<String>> {
        let mut ids = Vec::new();
        while ids.len() < count {
            let start = ids.len();
            let end = (start + PAGE_SIZE).min(count);
            let mut url = format!(
                "{}/match-history/v1/history/{puuid}?startIndex={start}&endIndex={end}",
                self.pd
            );
            if let Some(queue) = queue {
                url.push_str(&format!("&queue={queue}"));
            }
            let page: Vec<String> = self
                .get::<MatchHistory>(&url)
                .await?
                .map(|h| h.history.into_iter().map(|e| e.match_id).collect())
                .unwrap_or_default();
            let complete = page.len() == end - start;
            ids.extend(page);
            if !complete {
                break;
            }
        }
        Ok(ids)
    }

    /// Évolution du rang sur les `count` dernières parties classées.
    pub async fn competitive_updates(
        &self,
        puuid: &str,
        count: usize,
    ) -> Result<Vec<CompetitiveUpdate>> {
        let mut updates = Vec::new();
        while updates.len() < count {
            let start = updates.len();
            let end = (start + PAGE_SIZE).min(count);
            // endIndex vaut 10 par défaut : on donne toujours la plage.
            let url = format!(
                "{}/mmr/v1/players/{puuid}/competitiveupdates?startIndex={start}&endIndex={end}&queue=competitive",
                self.pd
            );
            let page = self
                .get::<CompetitiveUpdates>(&url)
                .await?
                .map(|u| u.matches)
                .unwrap_or_default();
            let complete = page.len() == end - start;
            updates.extend(page);
            if !complete {
                break;
            }
        }
        Ok(updates)
    }

    pub async fn match_details(&self, match_id: &str) -> Result<MatchDetails> {
        self.match_details_opt(match_id)
            .await?
            .ok_or_else(|| anyhow!(t!("détails de partie introuvables", "match details not found")))
    }

    /// `None` tant que la partie n'est pas encore disponible (juste après sa fin).
    pub async fn match_details_opt(&self, match_id: &str) -> Result<Option<MatchDetails>> {
        let url = format!("{}/match-details/v1/matches/{match_id}", self.pd);
        self.get(&url).await
    }

    /// L'acte classé en cours et les actes précédents.
    pub async fn acts(&self) -> Result<Acts> {
        let url = format!("{}/content-service/v3/content", self.shared);
        let content: Option<Content> = self.get(&url).await?;
        let seasons = content
            .map(|c| c.seasons)
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s.kind.eq_ignore_ascii_case("act"))
            .map(|s| (s.id, s.start_time, s.is_active))
            .collect();
        Ok(Acts::new(seasons))
    }
}

/// Nom court d'un endpoint pour les messages d'erreur (sans PUUID ni jeton).
fn describe(url: &str) -> &'static str {
    let known: [(&str, &str); 11] = [
        ("/core-game/v1/players/", t!("partie en cours", "current match")),
        ("/core-game/v1/matches/", t!("détails de la partie en cours", "current match details")),
        ("/pregame/", t!("sélection d'agent", "agent select")),
        ("/parties/", t!("groupe", "party")),
        ("/name-service/", t!("pseudos", "player names")),
        ("/competitiveupdates", t!("évolution des RR", "RR changes")),
        ("/mmr/", t!("rang", "rank")),
        ("/restrictions/", t!("sanctions", "penalties")),
        ("/account-xp/", t!("niveau", "level")),
        ("/match-history/", t!("historique", "history")),
        ("/match-details/", t!("détails de partie", "match details")),
    ];
    known
        .iter()
        .find(|(path, _)| url.contains(path))
        .map(|(_, name)| *name)
        .unwrap_or(t!("serveurs VALORANT", "VALORANT servers"))
}
