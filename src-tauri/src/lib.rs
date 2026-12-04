pub mod addp;
pub mod arp;
pub mod export;
pub mod interfaces;
pub mod model;
pub mod scanner;

use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, State};

use model::{Device, ScanDone, ScanProgress, Source};

#[derive(Default)]
struct AppState {
    /// Drapeau d'annulation du scan en cours.
    cancel: Mutex<Option<Arc<AtomicBool>>>,
}

#[tauri::command]
fn list_interfaces() -> Vec<interfaces::Interface> {
    interfaces::list()
}

/// Découverte ADDP. Émet `device-found` pour chaque appareil, puis `scan-done`.
#[tauri::command]
async fn discover_digi(app: AppHandle, timeout_ms: Option<u64>, interface_ip: Option<String>) -> Result<(), String> {
    let timeout = Duration::from_millis(timeout_ms.unwrap_or(2000).clamp(300, 30_000));
    let targets = interfaces::targets(interface_ip.as_deref().filter(|s| !s.is_empty()));
    if targets.is_empty() {
        return Err("Aucune interface réseau IPv4 active.".into());
    }
    let started = Instant::now();
    let count = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let (a2, c2) = (app.clone(), count.clone());
    let errors = addp::discover(targets, timeout, move |d| {
        c2.fetch_add(1, Ordering::Relaxed);
        let _ = a2.emit("device-found", d);
    })
    .await;
    let _ = app.emit(
        "scan-done",
        ScanDone {
            source: Source::Addp,
            count: count.load(Ordering::Relaxed),
            elapsed_ms: started.elapsed().as_millis() as u64,
            errors,
        },
    );
    Ok(())
}

/// Scan d'un préfixe /24. Émet `device-found`, `scan-progress`, puis `scan-done`.
#[tauri::command]
async fn scan_subnet(
    app: AppHandle,
    state: State<'_, AppState>,
    prefix: String,
    timeout_ms: Option<u64>,
) -> Result<(), String> {
    let prefix = scanner::parse_prefix(&prefix)?;
    let cancel = Arc::new(AtomicBool::new(false));
    if let Some(prev) = state.cancel.lock().unwrap().replace(cancel.clone()) {
        prev.store(true, Ordering::Relaxed);
    }
    let local_ips: Vec<Ipv4Addr> = interfaces::list().iter().filter_map(|i| i.ip.parse().ok()).collect();
    let timeout = Duration::from_millis(timeout_ms.unwrap_or(1000).clamp(200, 10_000));
    let started = Instant::now();
    let (a1, a2) = (app.clone(), app.clone());
    let count = scanner::scan(
        scanner::ScanOptions { prefix, timeout, local_ips },
        cancel.clone(),
        move |d| {
            let _ = a1.emit("device-found", d);
        },
        move |done, total| {
            let _ = a2.emit("scan-progress", ScanProgress { done, total });
        },
    )
    .await;
    let _ = app.emit(
        "scan-done",
        ScanDone {
            source: Source::Scan,
            count,
            elapsed_ms: started.elapsed().as_millis() as u64,
            errors: if cancel.load(Ordering::Relaxed) { vec!["Scan annulé.".into()] } else { vec![] },
        },
    );
    Ok(())
}

#[tauri::command]
fn cancel_scan(state: State<'_, AppState>) {
    if let Some(c) = state.cancel.lock().unwrap().take() {
        c.store(true, Ordering::Relaxed);
    }
}

#[tauri::command]
fn export_csv(devices: Vec<Device>, path: String) -> Result<(), String> {
    export::write(&devices, std::path::Path::new(&path))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            list_interfaces,
            discover_digi,
            scan_subnet,
            cancel_scan,
            export_csv
        ])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Sonar");
}
