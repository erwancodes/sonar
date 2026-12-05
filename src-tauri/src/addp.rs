//! ADDP (Advanced Device Discovery Protocol), le protocole de découverte des appareils Digi.
//!
//! Format d'un paquet :
//!
//! ```text
//! "DIGI" (4 octets) | type (u16 BE) | longueur du payload (u16 BE) | payload
//! ```
//!
//! La requête de découverte (type 0x0001) a pour payload une adresse MAC de filtre :
//! `FF:FF:FF:FF:FF:FF` pour « tous les appareils ». Elle part en multicast sur
//! `224.0.5.128:2362` (Sonar l'envoie aussi en broadcast). Les appareils répondent (type 0x0002) avec une suite de
//! champs TLV : `tag (u8) | longueur (u8) | valeur`.
//!
//! Les tags viennent du dissecteur Wireshark `packet-addp.c` et des implémentations libres.

use std::collections::HashSet;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::UdpSocket;
use tokio::time::Instant;

use crate::model::{format_mac, Device, Source, Vendor};

pub const MAGIC: &[u8; 4] = b"DIGI";
pub const MULTICAST_ADDR: Ipv4Addr = Ipv4Addr::new(224, 0, 5, 128);
pub const PORT: u16 = 2362;

pub const TYPE_DISCOVERY_REQUEST: u16 = 0x0001;
pub const TYPE_DISCOVERY_RESPONSE: u16 = 0x0002;

pub mod tag {
    pub const MAC: u8 = 0x01;
    pub const IP: u8 = 0x02;
    pub const NETMASK: u8 = 0x03;
    pub const NETWORK_NAME: u8 = 0x04;
    pub const DOMAIN: u8 = 0x05;
    pub const HW_TYPE: u8 = 0x06;
    pub const HW_REV: u8 = 0x07;
    pub const FIRMWARE: u8 = 0x08;
    pub const RESULT_MSG: u8 = 0x09;
    pub const RESULT_FLAG: u8 = 0x0a;
    pub const GATEWAY: u8 = 0x0b;
    pub const CONF_ERR_CODE: u8 = 0x0c;
    pub const DEVICE_NAME: u8 = 0x0d;
    pub const REAL_PORT: u8 = 0x0e;
    pub const DNS: u8 = 0x0f;
    pub const DHCP: u8 = 0x10;
}

/// Construit la requête de découverte (toutes les MAC).
pub fn build_discovery_request() -> Vec<u8> {
    let mut p = Vec::with_capacity(14);
    p.extend_from_slice(MAGIC);
    p.extend_from_slice(&TYPE_DISCOVERY_REQUEST.to_be_bytes());
    p.extend_from_slice(&6u16.to_be_bytes());
    p.extend_from_slice(&[0xff; 6]);
    p
}

/// Construit une réponse de découverte à partir de champs TLV. Sert aux tests et au
/// répondeur factice (`cargo run --example fake_responder`).
pub fn build_response(fields: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut payload = Vec::new();
    for (t, v) in fields {
        payload.push(*t);
        payload.push(v.len() as u8);
        payload.extend_from_slice(v);
    }
    let mut p = Vec::with_capacity(8 + payload.len());
    p.extend_from_slice(MAGIC);
    p.extend_from_slice(&TYPE_DISCOVERY_RESPONSE.to_be_bytes());
    p.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    p.extend_from_slice(&payload);
    p
}

#[derive(Debug, PartialEq)]
pub struct Header {
    pub kind: u16,
    pub len: u16,
}

pub fn parse_header(buf: &[u8]) -> Option<Header> {
    if buf.len() < 8 || &buf[..4] != MAGIC {
        return None;
    }
    Some(Header {
        kind: u16::from_be_bytes([buf[4], buf[5]]),
        len: u16::from_be_bytes([buf[6], buf[7]]),
    })
}

fn ipv4(v: &[u8]) -> Option<String> {
    (v.len() == 4).then(|| Ipv4Addr::new(v[0], v[1], v[2], v[3]).to_string())
}

fn text(v: &[u8]) -> Option<String> {
    let s = String::from_utf8_lossy(v)
        .trim_matches(char::from(0))
        .trim()
        .to_string();
    (!s.is_empty()).then_some(s)
}

/// Parse une réponse de découverte ADDP. Retourne `None` si ce n'en est pas une.
pub fn parse_response(buf: &[u8]) -> Option<Device> {
    let h = parse_header(buf)?;
    if h.kind != TYPE_DISCOVERY_RESPONSE {
        return None;
    }
    let end = (8 + h.len as usize).min(buf.len());
    let mut i = 8;
    let mut d = Device { source: Source::Addp, is_digi: true, vendor: Vendor::Digi, ..Default::default() };
    let mut has_ip = false;

    while i + 2 <= end {
        let t = buf[i];
        let l = buf[i + 1] as usize;
        let start = i + 2;
        if start + l > end {
            break; // champ tronqué : on garde ce qu'on a déjà lu
        }
        let v = &buf[start..start + l];
        match t {
            tag::MAC if l == 6 => d.mac = Some(format_mac(v)),
            tag::IP => {
                if let Some(ip) = ipv4(v) {
                    d.ip = ip;
                    has_ip = true;
                }
            }
            tag::NETMASK => d.netmask = ipv4(v),
            tag::GATEWAY => d.gateway = ipv4(v),
            tag::DNS => d.dns = ipv4(v),
            tag::NETWORK_NAME => d.hostname = text(v),
            tag::DEVICE_NAME => d.model = text(v),
            tag::FIRMWARE => d.firmware = text(v),
            tag::DHCP if l >= 1 => d.dhcp = Some(v[0] != 0),
            _ => {}
        }
        i = start + l;
    }

    if !has_ip {
        return None;
    }
    // Seule la pile réseau Digi répond à ADDP : tout ce qui répond est un Digi,
    // y compris les produits OEM dont la MAC n'est pas dans l'OUI Digi.
    d.is_digi = true;
    Some(d)
}

/// Clé de dédoublonnage : la MAC si on l'a, sinon l'IP.
pub fn dedupe_key(d: &Device) -> String {
    d.mac.clone().unwrap_or_else(|| format!("ip:{}", d.ip))
}

fn make_socket(local: Ipv4Addr, port: u16, join: bool) -> std::io::Result<UdpSocket> {
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    s.set_broadcast(true)?;
    s.bind(&SocketAddr::V4(SocketAddrV4::new(local, port)).into())?;
    s.set_multicast_if_v4(&local)?;
    s.set_multicast_ttl_v4(8)?;
    s.set_multicast_loop_v4(true)?;
    if join {
        s.join_multicast_v4(&MULTICAST_ADDR, &local)?;
    }
    s.set_nonblocking(true)?;
    UdpSocket::from_std(s.into())
}

/// Adresses où envoyer la requête : le groupe multicast, le broadcast général et le
/// broadcast dirigé de l'interface. Un appareil configuré dans une autre plage ne voit
/// pas forcément le multicast (switch qui le filtre, Wi-Fi qui le relaie mal), mais il
/// reçoit toujours un broadcast de niveau 2.
fn destinations(local: Ipv4Addr, netmask: Ipv4Addr) -> Vec<SocketAddr> {
    let directed = Ipv4Addr::from(u32::from(local) | !u32::from(netmask));
    let mut out = vec![MULTICAST_ADDR, Ipv4Addr::BROADCAST];
    if directed != Ipv4Addr::BROADCAST && netmask != Ipv4Addr::BROADCAST {
        out.push(directed);
    }
    out.into_iter().map(|a| SocketAddr::V4(SocketAddrV4::new(a, PORT))).collect()
}

async fn send_all(sock: &UdpSocket, request: &[u8], targets: &[SocketAddr]) -> (usize, Option<std::io::Error>) {
    let mut ok = 0;
    let mut err = None;
    for t in targets {
        match sock.send_to(request, t).await {
            Ok(_) => ok += 1,
            Err(e) => err = Some(e),
        }
    }
    (ok, err)
}

/// Lance une découverte ADDP sur chaque interface fournie `(nom, IP, masque)`, pendant `timeout`.
/// `on_device` est appelé dès qu'un nouvel appareil (dédoublonné par MAC) répond.
/// Retourne la liste des erreurs par interface (envoi bloqué, socket impossible...).
///
/// Sur chaque interface, deux sockets écoutent : celle qui envoie (port éphémère, pour les
/// réponses unicast) et une seconde sur le port ADDP 2362 abonnée au groupe, pour les
/// appareils qui répondent en multicast ou en broadcast, ce que font ceux qui ne peuvent
/// pas router une réponse unicast vers un PC hors de leur plage.
pub async fn discover<F>(interfaces: Vec<(String, Ipv4Addr, Ipv4Addr)>, timeout: Duration, on_device: F) -> Vec<String>
where
    F: Fn(Device) + Send + Sync + 'static,
{
    let seen: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));
    let on_device = Arc::new(on_device);
    let deadline = Instant::now() + timeout;
    let request = build_discovery_request();

    let mut tasks = Vec::new();
    for (name, ip, mask) in interfaces {
        let handle = {
            let seen = seen.clone();
            let on_device = on_device.clone();
            let name = name.clone();
            move |buf: &[u8], from: SocketAddr| {
                if let Some(mut d) = parse_response(buf) {
                    if d.ip == "0.0.0.0" {
                        d.ip = from.ip().to_string();
                    }
                    d.via = Some(name.clone());
                    if seen.lock().unwrap().insert(dedupe_key(&d)) {
                        on_device(d);
                    }
                }
            }
        };

        // Écoute du port ADDP : facultative (un autre outil Digi peut l'occuper sans
        // SO_REUSEADDR), on continue sans elle.
        if let Ok(listener) = make_socket(ip, PORT, true) {
            let handle = handle.clone();
            tasks.push(Box::pin(async move {
                let mut buf = [0u8; 1500];
                while let Ok(r) = tokio::time::timeout_at(deadline, listener.recv_from(&mut buf)).await {
                    if let Ok((n, from)) = r {
                        handle(&buf[..n], from);
                    }
                }
                Ok::<(), String>(())
            }) as std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send>>);
        }

        let request = request.clone();
        let targets = destinations(ip, mask);
        tasks.push(Box::pin(async move {
            let sock = make_socket(ip, 0, false).map_err(|e| format!("{name} ({ip}) : socket impossible, {e}"))?;
            let mut sent = 0;
            let mut last_err = None;
            let (ok, err) = send_all(&sock, &request, &targets).await;
            sent += ok;
            if err.is_some() {
                last_err = err;
            }
            if sent == 0 {
                return Err(format!(
                    "{name} ({ip}) : envoi refusé, {}",
                    last_err.map(|e| e.to_string()).unwrap_or_default()
                ));
            }

            // Renvois à 250 ms puis 1 s : l'UDP peut se perdre, et un appareil occupé
            // peut manquer la première requête.
            let start = Instant::now();
            let mut resends = [Duration::from_millis(250), Duration::from_millis(1000)].into_iter().peekable();
            let mut buf = [0u8; 1500];
            loop {
                let wake = resends.peek().map_or(deadline, |d| (start + *d).min(deadline));
                match tokio::time::timeout_at(wake, sock.recv_from(&mut buf)).await {
                    Ok(Ok((n, from))) => handle(&buf[..n], from),
                    Ok(Err(_)) => {} // ex. WSAECONNRESET sous Windows : on continue d'écouter
                    Err(_) => {
                        if Instant::now() >= deadline {
                            break;
                        }
                        if resends.next().is_some() {
                            send_all(&sock, &request, &targets).await;
                        }
                    }
                }
            }
            Ok(())
        }));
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

    fn sample() -> Vec<u8> {
        build_response(&[
            (tag::MAC, vec![0x00, 0x40, 0x9d, 0x31, 0x52, 0xa8]),
            (tag::IP, vec![192, 168, 1, 50]),
            (tag::NETMASK, vec![255, 255, 255, 0]),
            (tag::NETWORK_NAME, b"atelier-ligne-3".to_vec()),
            (tag::HW_TYPE, vec![0x4a]),
            (tag::FIRMWARE, b"Version 82000856_F6 08/21/2015\0".to_vec()),
            (tag::GATEWAY, vec![192, 168, 1, 1]),
            (tag::DEVICE_NAME, b"Digi Connect ME".to_vec()),
            (tag::REAL_PORT, vec![0, 0, 0x03, 0x83]),
            (tag::DHCP, vec![1]),
        ])
    }

    #[test]
    fn request_bytes() {
        assert_eq!(
            build_discovery_request(),
            vec![b'D', b'I', b'G', b'I', 0, 1, 0, 6, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]
        );
    }

    #[test]
    fn parses_full_response() {
        let d = parse_response(&sample()).unwrap();
        assert_eq!(d.ip, "192.168.1.50");
        assert_eq!(d.mac.as_deref(), Some("00:40:9D:31:52:A8"));
        assert_eq!(d.netmask.as_deref(), Some("255.255.255.0"));
        assert_eq!(d.gateway.as_deref(), Some("192.168.1.1"));
        assert_eq!(d.model.as_deref(), Some("Digi Connect ME"));
        assert_eq!(d.firmware.as_deref(), Some("Version 82000856_F6 08/21/2015"));
        assert_eq!(d.hostname.as_deref(), Some("atelier-ligne-3"));
        assert_eq!(d.dhcp, Some(true));
        assert!(d.is_digi);
        assert_eq!(d.source, Source::Addp);
    }

    #[test]
    fn rejects_garbage_and_requests() {
        assert!(parse_response(b"hello world").is_none());
        assert!(parse_response(&build_discovery_request()).is_none());
        assert!(parse_response(&[]).is_none());
    }

    #[test]
    fn survives_truncated_field() {
        let mut p = sample();
        p.truncate(p.len() - 3);
        let d = parse_response(&p).unwrap();
        assert_eq!(d.ip, "192.168.1.50");
        assert_eq!(d.dhcp, None);
    }

    #[test]
    fn response_without_ip_is_ignored() {
        let p = build_response(&[(tag::MAC, vec![0, 0x40, 0x9d, 0, 0, 1])]);
        assert!(parse_response(&p).is_none());
    }

    /// Bout en bout sur la boucle locale : un faux appareil écoute en unicast, on lui
    /// envoie la requête, il répond, et on vérifie le parsing côté client.
    #[tokio::test]
    async fn loopback_roundtrip() {
        let device = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr = device.local_addr().unwrap();
        let resp = sample();
        tokio::spawn(async move {
            let mut buf = [0u8; 64];
            let (n, from) = device.recv_from(&mut buf).await.unwrap();
            let h = parse_header(&buf[..n]).unwrap();
            assert_eq!(h.kind, TYPE_DISCOVERY_REQUEST);
            device.send_to(&resp, from).await.unwrap();
        });
        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        client.send_to(&build_discovery_request(), addr).await.unwrap();
        let mut buf = [0u8; 1500];
        let (n, _) = tokio::time::timeout(Duration::from_secs(2), client.recv_from(&mut buf))
            .await
            .unwrap()
            .unwrap();
        let d = parse_response(&buf[..n]).unwrap();
        assert_eq!(d.model.as_deref(), Some("Digi Connect ME"));
    }
}
