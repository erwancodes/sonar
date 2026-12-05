//! Découverte des appareils Moxa (NPort, MGate, OnCell, ioLogik...) par le protocole
//! de l'utilitaire « NPort Search Utility », sur UDP 4800.
//!
//! La requête de recherche tient en 8 octets :
//!
//! ```text
//! 01 | 00 | longueur (u16 BE = 8) | 00 00 00 00
//! ```
//!
//! Chaque appareil répond avec le code fonction + 0x80 (0x81), un statut, la longueur
//! du paquet, puis un en-tête de 16 octets dont la MAC occupe les octets 14 à 19.
//! L'IP de l'appareil est l'adresse source du datagramme. Un appareil configuré dans
//! une autre plage reçoit la requête en broadcast de niveau 2 et y répond, souvent en
//! broadcast lui aussi : Sonar écoute donc aussi sur le port 4800.
//!
//! Sonar n'envoie que cette requête de recherche, en lecture seule. Les autres codes
//! fonction du protocole (configuration, mot de passe) ne sont jamais utilisés.

use std::collections::HashSet;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::UdpSocket;
use tokio::time::Instant;

use crate::model::{format_mac, Device, Source, Vendor};

pub const PORT: u16 = 4800;
pub const FN_SEARCH: u8 = 0x01;
/// Requête de recherche : tous les appareils.
pub const SEARCH_REQUEST: [u8; 8] = [FN_SEARCH, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x00];
const MOXA_OUI: [u8; 3] = [0x00, 0x90, 0xE8];

/// Construit une réponse de recherche factice (tests et répondeur de démonstration).
pub fn build_response(mac: [u8; 6], product_id: u16) -> Vec<u8> {
    let mut p = vec![FN_SEARCH | 0x80, 0x00, 0x00, 24, 0, 0, 0, 0];
    p.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]);
    p.extend_from_slice(&product_id.to_be_bytes());
    p.extend_from_slice(&mac);
    p.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]);
    p
}

/// Parse une réponse de recherche Moxa venue de `from`. Retourne `None` si ce n'en est pas une.
pub fn parse_response(buf: &[u8], from: Ipv4Addr) -> Option<Device> {
    if buf.len() < 20 || buf[0] != (FN_SEARCH | 0x80) || buf[1] != 0 {
        return None;
    }
    let declared = u16::from_be_bytes([buf[2], buf[3]]) as usize;
    if declared != 0 && declared > buf.len() {
        return None;
    }
    // La MAC est normalement aux octets 14 à 19. Certaines séries la décalent : on
    // cherche alors l'OUI Moxa dans l'en-tête.
    let at = if buf[14..17] == MOXA_OUI {
        14
    } else {
        (8..=buf.len() - 6).find(|&i| buf[i..i + 3] == MOXA_OUI).unwrap_or(14)
    };
    let mac = &buf[at..at + 6];
    if mac.iter().all(|&b| b == 0) || mac.iter().all(|&b| b == 0xff) {
        return None;
    }
    Some(Device {
        ip: from.to_string(),
        mac: Some(format_mac(mac)),
        vendor: Vendor::Moxa,
        source: Source::Moxa,
        ..Default::default()
    })
}

fn make_socket(local: Ipv4Addr, port: u16) -> std::io::Result<UdpSocket> {
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    s.set_broadcast(true)?;
    s.bind(&SocketAddr::V4(SocketAddrV4::new(local, port)).into())?;
    s.set_nonblocking(true)?;
    UdpSocket::from_std(s.into())
}

fn destinations(local: Ipv4Addr, netmask: Ipv4Addr) -> Vec<SocketAddr> {
    let directed = Ipv4Addr::from(u32::from(local) | !u32::from(netmask));
    let mut out = vec![Ipv4Addr::BROADCAST];
    if directed != Ipv4Addr::BROADCAST && netmask != Ipv4Addr::BROADCAST {
        out.push(directed);
    }
    out.into_iter().map(|a| SocketAddr::V4(SocketAddrV4::new(a, PORT))).collect()
}

async fn send_all(sock: &UdpSocket, targets: &[SocketAddr]) -> (usize, Option<std::io::Error>) {
    let mut ok = 0;
    let mut last = None;
    for t in targets {
        match sock.send_to(&SEARCH_REQUEST, t).await {
            Ok(_) => ok += 1,
            Err(e) => last = Some(e),
        }
    }
    (ok, last)
}

/// Lance une recherche Moxa sur chaque interface `(nom, IP, masque)` pendant `timeout`.
/// `on_device` est appelé pour chaque nouvel appareil (dédoublonné par MAC).
/// Retourne les erreurs par interface.
pub async fn discover<F>(interfaces: Vec<(String, Ipv4Addr, Ipv4Addr)>, timeout: Duration, on_device: F) -> Vec<String>
where
    F: Fn(Device) + Send + Sync + 'static,
{
    let seen: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));
    let on_device = Arc::new(on_device);
    let deadline = Instant::now() + timeout;
    let mut tasks = Vec::new();

    for (name, ip, mask) in interfaces {
        let seen = seen.clone();
        let on_device = on_device.clone();
        tasks.push(async move {
            // On envoie depuis le port 4800 quand il est libre : certains firmwares
            // répondent au port 4800 plutôt qu'au port source.
            let sock = match make_socket(ip, PORT) {
                Ok(s) => s,
                Err(_) => make_socket(ip, 0).map_err(|e| format!("{name} ({ip}) : socket Moxa impossible, {e}"))?,
            };
            let targets = destinations(ip, mask);
            let (ok, err) = send_all(&sock, &targets).await;
            if ok == 0 {
                return Err(format!(
                    "{name} ({ip}) : envoi Moxa refusé, {}",
                    err.map(|e| e.to_string()).unwrap_or_default()
                ));
            }
            let start = Instant::now();
            let mut resends = [Duration::from_millis(300), Duration::from_millis(1000)].into_iter().peekable();
            let mut buf = [0u8; 1500];
            loop {
                let wake = resends.peek().map_or(deadline, |d| (start + *d).min(deadline));
                match tokio::time::timeout_at(wake, sock.recv_from(&mut buf)).await {
                    Ok(Ok((n, SocketAddr::V4(from)))) => {
                        if from.ip() == &ip {
                            continue; // notre propre requête renvoyée en broadcast
                        }
                        if let Some(mut d) = parse_response(&buf[..n], *from.ip()) {
                            d.via = Some(name.clone());
                            let key = d.mac.clone().unwrap_or_else(|| d.ip.clone());
                            if seen.lock().unwrap().insert(key) {
                                on_device(d);
                            }
                        }
                    }
                    Ok(_) => {}
                    Err(_) => {
                        if Instant::now() >= deadline {
                            break;
                        }
                        if resends.next().is_some() {
                            send_all(&sock, &targets).await;
                        }
                    }
                }
            }
            Ok(())
        });
    }

    futures::future::join_all(tasks)
        .await
        .into_iter()
        .filter_map(Result::err)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAC: [u8; 6] = [0x00, 0x90, 0xE8, 0x12, 0x34, 0x56];

    #[test]
    fn request_bytes() {
        assert_eq!(SEARCH_REQUEST, [1, 0, 0, 8, 0, 0, 0, 0]);
    }

    #[test]
    fn parses_response() {
        let d = parse_response(&build_response(MAC, 0x5610), Ipv4Addr::new(192, 168, 127, 254)).unwrap();
        assert_eq!(d.ip, "192.168.127.254");
        assert_eq!(d.mac.as_deref(), Some("00:90:E8:12:34:56"));
        assert_eq!(d.vendor, Vendor::Moxa);
        assert_eq!(d.source, Source::Moxa);
        assert!(!d.is_digi);
    }

    #[test]
    fn finds_shifted_mac() {
        let mut p = vec![0x81, 0, 0, 28, 0, 0, 0, 0, 0, 0, 0, 0, 0x56, 0x10, 0xAA, 0xBB];
        p.extend_from_slice(&MAC);
        p.extend_from_slice(&[0; 6]);
        let d = parse_response(&p, Ipv4Addr::new(10, 0, 0, 9)).unwrap();
        assert_eq!(d.mac.as_deref(), Some("00:90:E8:12:34:56"));
    }

    #[test]
    fn rejects_garbage() {
        let ip = Ipv4Addr::new(10, 0, 0, 1);
        assert!(parse_response(&SEARCH_REQUEST, ip).is_none());
        assert!(parse_response(b"DIGI\x00\x02\x00\x00", ip).is_none());
        assert!(parse_response(&[0x81; 24], ip).is_none()); // statut non nul
        let mut bad = build_response(MAC, 1);
        bad[1] = 0x01;
        assert!(parse_response(&bad, ip).is_none());
        assert!(parse_response(&build_response([0; 6], 1), ip).is_none());
    }

    /// Bout en bout sur la boucle locale avec un faux NPort.
    #[tokio::test]
    async fn loopback_roundtrip() {
        let device = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr = device.local_addr().unwrap();
        tokio::spawn(async move {
            let mut buf = [0u8; 64];
            let (n, from) = device.recv_from(&mut buf).await.unwrap();
            assert_eq!(&buf[..n], &SEARCH_REQUEST);
            device.send_to(&build_response(MAC, 0x5610), from).await.unwrap();
        });
        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        client.send_to(&SEARCH_REQUEST, addr).await.unwrap();
        let mut buf = [0u8; 1500];
        let (n, from) = tokio::time::timeout(Duration::from_secs(2), client.recv_from(&mut buf))
            .await
            .unwrap()
            .unwrap();
        let SocketAddr::V4(from) = from else { panic!() };
        let d = parse_response(&buf[..n], *from.ip()).unwrap();
        assert_eq!(d.ip, "127.0.0.1");
    }
}
