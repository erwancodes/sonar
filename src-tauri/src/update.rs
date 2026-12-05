//! Mise à jour automatique : `latest.json` des releases GitHub, installeur NSIS signé (minisign).
//!
//! Sur Windows, `download_and_install` lance l'installeur en mode passif puis ferme Sonar ;
//! l'installeur relance l'application une fois la copie terminée. Les réglages (localStorage
//! de la WebView) sont conservés.

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

pub const RELEASES_URL: &str = "https://github.com/erwancodes/sonar/releases/latest";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current: String,
    pub notes: Option<String>,
    /// Exe portable : l'installeur ne peut pas le remplacer, on renvoie vers la page de téléchargement.
    pub portable: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateProgress {
    downloaded: u64,
    total: Option<u64>,
}

/// Version installée par l'installeur NSIS : `uninstall.exe` est posé à côté de l'exécutable.
/// L'exe portable, lui, tourne seul (clé USB, Téléchargements).
pub fn is_portable() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| !dir.join("uninstall.exe").exists()))
        .unwrap_or(true)
}

/// `None` si Sonar est à jour.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| format!("Impossible de vérifier les mises à jour : {e}"))?;
    Ok(update.map(|u| UpdateInfo {
        version: u.version.clone(),
        current: u.current_version.clone(),
        notes: u.body.clone(),
        portable: is_portable(),
    }))
}

/// Télécharge, vérifie la signature et lance l'installeur. Émet `update-progress`.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    if is_portable() {
        return Err("La version portable ne se met pas à jour seule : téléchargez le nouvel exe.".into());
    }
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| format!("Impossible de vérifier les mises à jour : {e}"))?
        .ok_or_else(|| "Sonar est déjà à jour.".to_string())?;

    let emitter = app.clone();
    let mut downloaded = 0u64;
    update
        .download_and_install(
            move |chunk, total| {
                downloaded += chunk as u64;
                let _ = emitter.emit("update-progress", UpdateProgress { downloaded, total });
            },
            || {},
        )
        .await
        .map_err(|e| format!("La mise à jour a échoué : {e}"))?;

    // Sur Windows on n'arrive normalement pas ici : l'installeur a déjà fermé Sonar.
    app.restart();
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_binary_is_portable() {
        // Le binaire de test n'a pas d'uninstall.exe à côté de lui.
        assert!(super::is_portable());
    }
}
