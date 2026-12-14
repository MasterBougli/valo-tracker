//! Images du jeu : agents, rangs, cartes, armes et rôles.
//!
//! Elles viennent de `media.valorant-api.com` (données statiques : rien sur toi
//! ni sur les joueurs) et sont gardées dans `%LOCALAPPDATA%\valo-tracker\images`.
//! Toute la liste est téléchargée d'un coup, une seule fois : les requêtes ne
//! disent donc rien de tes parties ni des agents qui y jouent.

use futures::StreamExt;
use std::path::{Path, PathBuf};

/// Seul hôte accepté pour une image (les adresses viennent d'une réponse externe).
const HOST: &str = "https://media.valorant-api.com/";
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
/// Aucune de ces images ne dépasse quelques centaines de Ko.
const MAX_SIZE: usize = 2 * 1024 * 1024;
const PARALLEL: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Agent,
    Tier,
    Map,
    Weapon,
    Role,
}

/// Nom du fichier d'une image : `agent-jett.png`, `tier-12.png`, `map-ascent.png`…
/// Il est tiré du nom affiché, pour que la démo et la vraie app partagent les mêmes fichiers.
pub fn file_name(kind: Kind, name: &str) -> String {
    let prefix = match kind {
        Kind::Agent => "agent",
        Kind::Tier => "tier",
        Kind::Map => "map",
        Kind::Weapon => "weapon",
        Kind::Role => "role",
    };
    format!("{prefix}-{}.png", slug(name))
}

/// `KAY/O` -> `kay-o` : seulement des lettres ASCII, des chiffres et des tirets.
fn slug(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-');
    if out.is_empty() { "x".to_string() } else { out.to_string() }
}

/// Dossier des images (celui de la démo en mode démo).
pub fn dir() -> Option<PathBuf> {
    if crate::demo_mode() {
        return Some(std::env::temp_dir().join("valo-tracker-demo").join("images"));
    }
    crate::history::cache_dir().map(|d| d.join("images"))
}

/// Télécharge les images absentes du dossier. Renvoie (téléchargées, en échec).
pub async fn download_missing(http: &reqwest::Client, dir: &Path, list: &[(String, String)]) -> (usize, usize) {
    if std::fs::create_dir_all(dir).is_err() {
        return (0, list.len());
    }
    let missing: Vec<(String, PathBuf)> = list
        .iter()
        .map(|(file, url)| (url.clone(), dir.join(file)))
        .filter(|(url, path)| url.starts_with(HOST) && !path.exists())
        .collect();
    let results: Vec<bool> = futures::stream::iter(missing)
        .map(|(url, path)| {
            let http = http.clone();
            async move { download(&http, &url, &path).await.is_some() }
        })
        .buffer_unordered(PARALLEL)
        .collect()
        .await;
    let ok = results.iter().filter(|r| **r).count();
    (ok, results.len() - ok)
}

async fn download(http: &reqwest::Client, url: &str, path: &Path) -> Option<()> {
    let resp = http.get(url).send().await.ok()?.error_for_status().ok()?;
    let bytes = resp.bytes().await.ok()?;
    if bytes.len() > MAX_SIZE || !bytes.starts_with(&PNG_SIGNATURE) {
        return None;
    }
    // Fichier temporaire puis renommage : jamais d'image à moitié écrite.
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, &bytes).ok()?;
    std::fs::rename(&tmp, path).ok()
}

#[cfg(test)]
mod tests;
