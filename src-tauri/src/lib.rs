pub mod addp;
pub mod arp;
pub mod arpsweep;
pub mod export;
pub mod interfaces;
pub mod model;
pub mod moxa;
pub mod scanner;
pub mod update;

use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, State};

use model::{format_mac, is_digi_mac, parse_mac, vendor_of_mac, Device, ScanDone, ScanProgress, Source};

#[derive(Default)]
struct AppState {
    /// Drapeau d'annulation du scan en cours.
    cancel: Mutex<Option<Arc<AtomicBool>>>,
}

#[tauri::command]
fn list_interfaces() -> Vec<interfaces::Interface> {
    interfaces::list()
}

/// Découverte par broadcast : ADDP (Digi) et recherche Moxa (UDP 4800) en parallèle.
/// Émet `device-found` pour chaque appareil, puis `scan-done`.
#[tauri::command]
async fn discover_digi(app: AppHandle, timeout_ms: Option<u64>, interface_ip: Option<String>) -> Result<(), String> {
    let timeout = Duration::from_millis(timeout_ms.unwrap_or(2000).clamp(300, 30_000));
    let targets = interfaces::targets(interface_ip.as_deref().filter(|s| !s.is_empty()));
    if targets.is_empty() {
        return Err("Aucune interface réseau IPv4 active.".into());
    }
    let started = Instant::now();
    let count = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let emitter = |app: &AppHandle, count: &Arc<std::sync::atomic::AtomicU32>| {
        let (a, c) = (app.clone(), count.clone());
        move |d: Device| {
            c.fetch_add(1, Ordering::Relaxed);
            let _ = a.emit("device-found", d);
        }
    };
    let (mut errors, moxa_errors) = tokio::join!(
        addp::discover(targets.clone(), timeout, emitter(&app, &count)),
        moxa::discover(targets, timeout, emitter(&app, &count)),
    );
    // Le port Moxa n'est qu'un complément : on ne signale son échec que si l'ADDP a marché.
    if errors.is_empty() {
        errors.extend(moxa_errors);
    }
    let _ = app.emit(
        "scan-done",
        ScanDone {
            source: Source::Addp,
            count: count.load(Ordering::Relaxed),
            elapsed_ms: started.elapsed().as_millis() as u64,
            errors,
            found: None,
        },
    );
    Ok(())
}

/// Npcap est-il installé ? Retourne le message d'aide sinon.
#[tauri::command]
fn npcap_status() -> Result<(), String> {
    arpsweep::npcap_available()
}

/// Recherche hors plage : balayage ARP via Npcap des plages données (ou des plages
/// privées courantes). Émet `device-found`, `scan-progress`, puis `scan-done`.
/// Avec `target_mac`, le balayage s'arrête dès que cet appareil répond.
#[tauri::command]
async fn deep_scan(
    app: AppHandle,
    state: State<'_, AppState>,
    ranges: Option<Vec<String>>,
    pps: Option<u32>,
    interface_ip: Option<String>,
    target_mac: Option<String>,
) -> Result<(), String> {
    let target = match target_mac.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => Some(parse_mac(s).ok_or_else(|| format!("Adresse MAC invalide : {s}"))?),
        None => None,
    };
    let list = ranges
        .filter(|r| r.iter().any(|s| !s.trim().is_empty()))
        .unwrap_or_else(|| arpsweep::DEFAULT_RANGES.iter().map(|s| s.to_string()).collect());
    let parsed = arpsweep::parse_ranges(&list)?;
    arpsweep::npcap_available()?;

    let all = arpsweep::adapters();
    let only: Option<Ipv4Addr> = interface_ip.as_deref().and_then(|s| s.parse().ok());
    let mut chosen: Vec<_> = match only {
        Some(ip) => all.iter().filter(|a| a.ipv4.iter().any(|x| x.0 == ip)).cloned().collect(),
        // Par défaut, les cartes physiques reliées à un réseau (avec passerelle) ;
        // les cartes virtuelles (VMware, Hyper-V) n'ont en général pas de passerelle.
        None => all.iter().filter(|a| a.has_gateway).cloned().collect(),
    };
    if chosen.is_empty() {
        chosen = all.clone();
    }
    if chosen.is_empty() {
        return Err("Aucune carte Ethernet ou Wi-Fi active pour le balayage.".into());
    }

    let cancel = Arc::new(AtomicBool::new(false));
    if let Some(prev) = state.cancel.lock().unwrap().replace(cancel.clone()) {
        prev.store(true, Ordering::Relaxed);
    }
    let targets = Arc::new(arpsweep::Targets::new(&parsed));
    let pps = pps.unwrap_or(3000);
    let started = Instant::now();
    let count = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let n_adapters = chosen.len() as u32;
    let found = Arc::new(AtomicBool::new(false));
    let progress: Arc<Vec<std::sync::atomic::AtomicU32>> =
        Arc::new((0..chosen.len()).map(|_| std::sync::atomic::AtomicU32::new(0)).collect());

    let mut jobs = Vec::new();
    for (idx, adapter) in chosen.into_iter().enumerate() {
        let (app, cancel, targets, count, progress) = (app.clone(), cancel.clone(), targets.clone(), count.clone(), progress.clone());
        let (stop, found) = (cancel.clone(), found.clone());
        jobs.push(tokio::task::spawn_blocking(move || {
            let (a_dev, a_prog) = (app.clone(), app.clone());
            let name = adapter.name.clone();
            let home = adapter.clone();
            let total = (targets.len() * n_adapters as u64).min(u32::MAX as u64) as u32;
            arpsweep::sweep(
                &adapter,
                &targets,
                pps,
                cancel,
                move |ip, mac| {
                    if target == Some(mac) {
                        found.store(true, Ordering::Relaxed);
                        stop.store(true, Ordering::Relaxed);
                    }
                    let mac = format_mac(&mac);
                    count.fetch_add(1, Ordering::Relaxed);
                    let d = Device {
                        ip: ip.to_string(),
                        is_digi: is_digi_mac(&mac),
                        vendor: vendor_of_mac(Some(&mac)),
                        mac: Some(mac),
                        via: Some(name.clone()),
                        source: Source::Arp,
                        off_subnet: Some(!home.on_link(ip)),
                        ..Default::default()
                    };
                    let _ = a_dev.emit("device-found", d);
                },
                move |done, _| {
                    progress[idx].store(done, Ordering::Relaxed);
                    let sum: u32 = progress.iter().map(|p| p.load(Ordering::Relaxed)).sum();
                    let _ = a_prog.emit("scan-progress", ScanProgress { done: sum, total });
                },
            )
        }));
    }
    let mut errors: Vec<String> = futures::future::join_all(jobs)
        .await
        .into_iter()
        .filter_map(|r| match r {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(e),
            Err(e) => Some(format!("balayage interrompu : {e}")),
        })
        .collect();
    let found = found.load(Ordering::Relaxed);
    if cancel.load(Ordering::Relaxed) && !found {
        errors.push("Recherche annulée.".into());
    }
    let _ = app.emit(
        "scan-done",
        ScanDone {
            source: Source::Arp,
            count: count.load(Ordering::Relaxed),
            elapsed_ms: started.elapsed().as_millis() as u64,
            errors,
            found: found.then(|| format_mac(&target.unwrap_or_default())),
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
            found: None,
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
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            list_interfaces,
            discover_digi,
            scan_subnet,
            deep_scan,
            npcap_status,
            cancel_scan,
            export_csv,
            update::check_update,
            update::install_update
        ])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Sonar");
}
