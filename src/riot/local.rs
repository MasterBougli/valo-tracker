//! Riot Client local : lockfile, API sur 127.0.0.1 et log de VALORANT.

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use regex::Regex;
use reqwest::header::AUTHORIZATION;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

fn local_app_data() -> Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| anyhow!("variable LOCALAPPDATA introuvable"))
}

/// Contenu du lockfile écrit par le Riot Client quand il tourne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lockfile {
    pub port: u16,
    pub password: String,
}

impl Lockfile {
    /// `None` si le Riot Client n'est pas lancé (pas de lockfile).
    pub fn read() -> Result<Option<Self>> {
        let path = local_app_data()?.join(r"Riot Games\Riot Client\Config\lockfile");
        match std::fs::read_to_string(&path) {
            Ok(s) => Self::parse(&s).map(Some),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("lecture de {}", path.display())),
        }
    }

    /// Format : `nom:pid:port:motdepasse:protocole`.
    pub fn parse(s: &str) -> Result<Self> {
        // On découpe par la droite : le nom du processus pourrait contenir des ':'.
        let mut parts = s.trim().rsplitn(4, ':');
        let _protocol = parts.next();
        let password = parts.next().ok_or_else(|| anyhow!("lockfile invalide"))?;
        let port = parts
            .next()
            .ok_or_else(|| anyhow!("lockfile invalide"))?
            .parse()
            .context("port du lockfile invalide")?;
        if parts.next().is_none() {
            bail!("lockfile invalide");
        }
        Ok(Self {
            port,
            password: password.to_string(),
        })
    }
}

/// Jetons de session du compte connecté au Riot Client.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entitlements {
    pub access_token: String,
    /// JWT d'entitlements, envoyé dans `X-Riot-Entitlements-JWT`.
    pub token: String,
    /// PUUID du joueur connecté.
    pub subject: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExternalSession {
    #[serde(default)]
    product_id: String,
    #[serde(default)]
    launch_configuration: Option<LaunchConfiguration>,
}

#[derive(Debug, Deserialize)]
struct LaunchConfiguration {
    #[serde(default)]
    arguments: Vec<String>,
}

/// API HTTPS du Riot Client sur 127.0.0.1.
pub struct LocalApi {
    http: reqwest::Client,
    base: String,
    auth: String,
}

impl LocalApi {
    pub fn new(lock: &Lockfile) -> Result<Self> {
        let http = reqwest::Client::builder()
            // Le Riot Client sert un certificat auto-signé. Ce client-là ne parle
            // qu'à 127.0.0.1 ; les serveurs Riot passent par un client normal.
            .tls_danger_accept_invalid_certs(true)
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()?;
        Ok(Self {
            http,
            base: format!("https://127.0.0.1:{}", lock.port),
            auth: format!("Basic {}", B64.encode(format!("riot:{}", lock.password))),
        })
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let resp = self
            .http
            .get(format!("{}{}", self.base, path))
            .header(AUTHORIZATION, &self.auth)
            .send()
            .await
            .context("Riot Client injoignable")?;
        let status = resp.status();
        if !status.is_success() {
            bail!("Riot Client {path} : HTTP {status}");
        }
        Ok(resp.json().await?)
    }

    pub async fn entitlements(&self) -> Result<Entitlements> {
        self.get("/entitlements/v1/token").await
    }

    /// Arguments de lancement de VALORANT, ou `None` si le jeu n'est pas lancé.
    pub async fn valorant_launch_args(&self) -> Result<Option<Vec<String>>> {
        let sessions: HashMap<String, ExternalSession> =
            self.get("/product-session/v1/external-sessions").await?;
        Ok(sessions
            .into_values()
            .find(|s| s.product_id == "valorant")
            .map(|s| {
                s.launch_configuration
                    .map(|c| c.arguments)
                    .unwrap_or_default()
            }))
    }
}

/// Région (pour les serveurs GLZ) et shard (pour PD et shared).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deployment {
    pub region: String,
    pub shard: String,
}

impl Deployment {
    pub fn from_region(region: &str) -> Self {
        let (region, shard) = match region {
            "latam" | "br" | "na" => (region, "na"),
            "pbe" => ("na", "pbe"),
            other => (other, other),
        };
        Self {
            region: region.to_string(),
            shard: shard.to_string(),
        }
    }

    /// Ex. `-ares-deployment=eu` et `-config-endpoint=https://shared.eu.a.pvp.net`.
    pub fn from_launch_args(args: &[String]) -> Option<Self> {
        let region = args
            .iter()
            .find_map(|a| a.strip_prefix("-ares-deployment="))?;
        let mut dep = Self::from_region(region);
        let shard = args
            .iter()
            .find_map(|a| a.strip_prefix("-config-endpoint="))
            .and_then(|url| url.strip_prefix("https://shared."))
            .and_then(|rest| rest.split('.').next())
            .filter(|s| !s.is_empty());
        if let Some(shard) = shard {
            dep.shard = shard.to_string();
        }
        Some(dep)
    }

    /// Dernière adresse `https://glz-{region}-1.{shard}.a.pvp.net` du log.
    pub fn from_log(log: &str) -> Option<Self> {
        let re = Regex::new(r"https://glz-([a-z0-9]+)-1\.([a-z0-9]+)\.a\.pvp\.net").ok()?;
        let caps = re.captures_iter(log).last()?;
        Some(Self {
            region: caps[1].to_string(),
            shard: caps[2].to_string(),
        })
    }
}

/// Contenu de `ShooterGame.log`, s'il existe.
pub fn read_shooter_log() -> Option<String> {
    let path = local_app_data()
        .ok()?
        .join(r"VALORANT\Saved\Logs\ShooterGame.log");
    std::fs::read(path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Ex. `release-13.11-shipping-8-6022148`.
pub fn client_version_from_log(log: &str) -> Option<String> {
    log.lines()
        .find_map(|l| l.split_once("CI server version: "))
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_lockfile() {
        let lock = Lockfile::parse("Riot Client:12345:54321:s3cr3t:https\n").unwrap();
        assert_eq!(lock.port, 54321);
        assert_eq!(lock.password, "s3cr3t");
        assert!(Lockfile::parse("garbage").is_err());
    }

    #[test]
    fn deployment_from_args() {
        let args = vec![
            "-ares-deployment=br".to_string(),
            "-config-endpoint=https://shared.na.a.pvp.net".to_string(),
        ];
        let dep = Deployment::from_launch_args(&args).unwrap();
        assert_eq!(dep.region, "br");
        assert_eq!(dep.shard, "na");
        assert_eq!(Deployment::from_launch_args(&[]), None);
    }

    #[test]
    fn deployment_from_region_maps_shards() {
        assert_eq!(Deployment::from_region("latam").shard, "na");
        assert_eq!(Deployment::from_region("eu").shard, "eu");
    }

    #[test]
    fn env_from_log() {
        let log = "[2026.12.13] LogShooter: CI server version: release-13.11-shipping-8-6022148\n\
                   foo https://glz-eu-1.eu.a.pvp.net/session bar\n";
        assert_eq!(
            client_version_from_log(log).as_deref(),
            Some("release-13.11-shipping-8-6022148")
        );
        let dep = Deployment::from_log(log).unwrap();
        assert_eq!((dep.region.as_str(), dep.shard.as_str()), ("eu", "eu"));
    }
}
