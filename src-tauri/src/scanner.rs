//! Scan d'un préfixe /24 : ping ICMP + connexion TCP sur 80/443/22/23 + ARP ciblé,
//! les 254 hôtes en parallèle.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpStream;

use crate::arp;
use crate::model::{is_digi_mac, vendor_of_mac, Device, Source};

pub const PORTS: [u16; 4] = [80, 443, 22, 23];

/// Normalise "192.168.1", "192.168.1.", "192.168.1.0/24" ou "192.168.1.17" en [192, 168, 1].
pub fn parse_prefix(input: &str) -> Result<[u8; 3], String> {
    let s = input.trim().split('/').next().unwrap_or("").trim_end_matches('.');
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() < 3 || parts.len() > 4 {
        return Err(format!("Préfixe invalide : « {input} ». Exemple attendu : 192.168.1"));
    }
    let mut out = [0u8; 3];
    for (i, p) in parts.iter().take(3).enumerate() {
        out[i] = p
            .parse::<u8>()
            .map_err(|_| format!("Préfixe invalide : « {input} ». Chaque nombre va de 0 à 255."))?;
    }
    Ok(out)
}

pub struct ScanOptions {
    pub prefix: [u8; 3],
    pub timeout: Duration,
    /// IPs locales de la machine (pour marquer « ce PC » et savoir si l'ARP a un sens).
    pub local_ips: Vec<Ipv4Addr>,
}

async fn tcp_probe(ip: Ipv4Addr, port: u16, timeout: Duration) -> bool {
    matches!(
        tokio::time::timeout(timeout, TcpStream::connect(SocketAddr::from((ip, port)))).await,
        Ok(Ok(_))
    )
}

async fn probe(ip: Ipv4Addr, timeout: Duration, use_arp: bool) -> Option<Device> {
    let ms = timeout.as_millis() as u32;
    let ping = tokio::task::spawn_blocking(move || arp::ping(ip, ms));
    let arp_req = async move {
        if use_arp {
            tokio::task::spawn_blocking(move || arp::send_arp(ip)).await.ok().flatten()
        } else {
            None
        }
    };
    let ports = futures::future::join_all(PORTS.iter().map(|p| async move {
        tcp_probe(ip, *p, timeout).await.then_some(*p)
    }));

    let (ping, mac, ports) = tokio::join!(ping, arp_req, ports);
    let latency = ping.ok().flatten();
    let open: Vec<u16> = ports.into_iter().flatten().collect();

    if latency.is_none() && open.is_empty() && mac.is_none() {
        return None;
    }
    Some(Device {
        ip: ip.to_string(),
        is_digi: mac.as_deref().is_some_and(is_digi_mac),
        vendor: vendor_of_mac(mac.as_deref()),
        mac,
        open_ports: open,
        latency_ms: latency,
        source: Source::Scan,
        ..Default::default()
    })
}

/// Scanne `.1` à `.254`. `on_device` est appelé pour chaque hôte vivant (et une seconde fois
/// si la table ARP finale apporte une MAC manquante), `on_progress(done, total)` après chaque hôte.
pub async fn scan<D, P>(opts: ScanOptions, cancel: Arc<AtomicBool>, on_device: D, on_progress: P) -> u32
where
    D: Fn(Device) + Send + Sync + 'static,
    P: Fn(u32, u32) + Send + Sync + 'static,
{
    let [a, b, c] = opts.prefix;
    let total = 254u32;
    let on_device = Arc::new(on_device);
    let on_progress = Arc::new(on_progress);
    let done = Arc::new(AtomicU32::new(0));
    // L'ARP n'a de sens que si le préfixe est sur un lien local de la machine.
    let same_link = opts.local_ips.iter().any(|ip| ip.octets()[..3] == [a, b, c]);
    let local_ips = Arc::new(opts.local_ips);

    let tasks = (1..=254u8).map(|d| {
        let ip = Ipv4Addr::new(a, b, c, d);
        let (on_device, on_progress, done, cancel, local_ips) =
            (on_device.clone(), on_progress.clone(), done.clone(), cancel.clone(), local_ips.clone());
        let timeout = opts.timeout;
        tokio::spawn(async move {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let mut found = probe(ip, timeout, same_link).await;
            if let Some(dev) = found.as_mut() {
                if local_ips.contains(&ip) {
                    dev.hostname = Some("Ce PC".into());
                }
                if !cancel.load(Ordering::Relaxed) {
                    on_device(dev.clone());
                }
            }
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            on_progress(n, total);
            found
        })
    });

    let mut alive: Vec<Device> = futures::future::join_all(tasks)
        .await
        .into_iter()
        .filter_map(|r| r.ok().flatten())
        .collect();

    // Complète les MAC manquantes avec la table ARP de Windows.
    if same_link && !cancel.load(Ordering::Relaxed) {
        let table = tokio::task::spawn_blocking(arp::arp_table).await.unwrap_or_default();
        for dev in alive.iter_mut().filter(|d| d.mac.is_none()) {
            if let Some(mac) = dev.ip.parse().ok().and_then(|ip: Ipv4Addr| table.get(&ip)) {
                dev.is_digi = is_digi_mac(mac);
                dev.vendor = vendor_of_mac(Some(mac));
                dev.mac = Some(mac.clone());
                on_device(dev.clone());
            }
        }
    }
    alive.len() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes() {
        assert_eq!(parse_prefix("192.168.1").unwrap(), [192, 168, 1]);
        assert_eq!(parse_prefix(" 10.0.12. ").unwrap(), [10, 0, 12]);
        assert_eq!(parse_prefix("172.16.5.0/24").unwrap(), [172, 16, 5]);
        assert_eq!(parse_prefix("192.168.1.77").unwrap(), [192, 168, 1]);
        assert!(parse_prefix("192.168").is_err());
        assert!(parse_prefix("192.168.300").is_err());
        assert!(parse_prefix("abc").is_err());
    }

    #[tokio::test]
    async fn finds_open_tcp_port_on_loopback() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        assert!(tcp_probe(Ipv4Addr::LOCALHOST, port, Duration::from_millis(500)).await);
        drop(l);
    }

    #[tokio::test]
    async fn scans_loopback_prefix() {
        let cancel = Arc::new(AtomicBool::new(false));
        let found = Arc::new(std::sync::Mutex::new(Vec::new()));
        let f2 = found.clone();
        let last = Arc::new(AtomicU32::new(0));
        let l2 = last.clone();
        let started = std::time::Instant::now();
        scan(
            ScanOptions { prefix: [127, 0, 0], timeout: Duration::from_millis(600), local_ips: vec![] },
            cancel,
            move |d| f2.lock().unwrap().push(d.ip),
            move |n, _| {
                l2.fetch_max(n, Ordering::Relaxed);
            },
        )
        .await;
        assert_eq!(last.load(Ordering::Relaxed), 254);
        assert!(found.lock().unwrap().contains(&"127.0.0.1".to_string()));
        assert!(started.elapsed() < Duration::from_secs(5), "scan trop lent : {:?}", started.elapsed());
    }
}
