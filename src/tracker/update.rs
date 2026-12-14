//! Nouvelle version : une requête à GitHub au démarrage, puis toutes les
//! 6 heures tant que l'app tourne (si l'option est cochée), ou à la demande.

use super::*;

/// Délai entre deux vérifications automatiques.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);

impl Tracker {
    /// Vérifie si c'est demandé, ou si la dernière vérification est assez ancienne.
    pub(super) async fn maybe_check_update(&mut self) {
        let due = self.settings.check_updates
            && self.last_update_check.is_none_or(|t| t.elapsed() >= CHECK_EVERY);
        if self.want_update_check || due {
            self.want_update_check = false;
            self.check_update().await;
        }
    }

    /// Une requête à GitHub : y a-t-il une version plus récente ?
    async fn check_update(&mut self) {
        self.last_update_check = Some(Instant::now());
        self.update(|s| s.update = UpdateCheck::Checking);
        let at = history::now_millis();
        let state = match latest_release(&self.http).await {
            Ok(latest) if is_newer(&latest, env!("CARGO_PKG_VERSION")) => {
                UpdateCheck::Available { version: latest, at }
            }
            Ok(_) => UpdateCheck::UpToDate { at },
            Err(e) => {
                let error = format!("{e:#}");
                crate::journal::error(&format!("Vérification des mises à jour : {error}"));
                UpdateCheck::Failed { error, at }
            }
        };
        self.update(|s| s.update = state);
    }
}

const RELEASES_API: &str = "https://api.github.com/repos/MasterBougli/valo-tracker/releases/latest";

/// Numéro de la dernière release publiée (sans le « v »).
async fn latest_release(http: &reqwest::Client) -> Result<String> {
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
    }
    let resp = http
        .get(RELEASES_API)
        // GitHub exige un User-Agent : le nom de l'app, rien d'autre.
        .header(reqwest::header::USER_AGENT, "valo-tracker")
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        anyhow::bail!("{}", tf!("GitHub : HTTP {}", "GitHub: HTTP {}", status.as_u16()));
    }
    let release: Release = resp.json().await?;
    Ok(release.tag_name.trim_start_matches('v').to_string())
}

/// `1.10.0` est plus récent que `1.9.3` ; `0.3` vaut `0.3.0`.
pub(super) fn is_newer(candidate: &str, current: &str) -> bool {
    let parse = |v: &str| -> [u64; 3] {
        let mut out = [0; 3];
        // « 0.4.0-beta » : seuls les chiffres comptent.
        let core = v.trim().split(['-', '+']).next().unwrap_or_default();
        for (slot, part) in out.iter_mut().zip(core.split('.')) {
            *slot = part.parse().unwrap_or(0);
        }
        out
    };
    parse(candidate) > parse(current)
}
