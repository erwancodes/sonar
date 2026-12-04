//! Sonde ADDP de diagnostic : `cargo run --example probe`.
//!
//! Sur chaque interface, envoie la requête de découverte en multicast (224.0.5.128),
//! en broadcast général et en broadcast dirigé, toutes les secondes pendant N s (`probe 60`, 6 par défaut).
//! Écoute à la fois sur le port source éphémère et sur le port ADDP 2362 (groupe rejoint),
//! et affiche chaque paquet reçu avec son origine : on voit ainsi comment un appareil répond.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

use socket2::{Domain, Protocol, Socket, Type};
use sonar_lib::addp;
use tokio::net::UdpSocket;

fn udp(bind: SocketAddrV4, iface: Ipv4Addr, join: bool) -> std::io::Result<UdpSocket> {
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    s.set_broadcast(true)?;
    s.bind(&SocketAddr::V4(bind).into())?;
    s.set_multicast_if_v4(&iface)?;
    s.set_multicast_ttl_v4(8)?;
    if join {
        s.join_multicast_v4(&addp::MULTICAST_ADDR, &iface)?;
    }
    s.set_nonblocking(true)?;
    UdpSocket::from_std(s.into())
}

async fn listen(label: String, sock: std::sync::Arc<UdpSocket>) {
    let mut buf = [0u8; 1500];
    let mut seen = std::collections::HashSet::new();
    loop {
        match sock.recv_from(&mut buf).await {
            Ok((n, from)) => {
                let kind = addp::parse_header(&buf[..n]).map(|h| h.kind);
                match kind {
                    Some(addp::TYPE_DISCOVERY_REQUEST) => {
                        // Nos propres requêtes en boucle (ou celles d'un autre outil) :
                        // on n'en affiche que la première, preuve que la réception marche.
                        if seen.insert(from) {
                            println!("[{label}] requête ADDP vue de {from}");
                        }
                    }
                    Some(k) => {
                        let d = addp::parse_response(&buf[..n]);
                        println!(
                            "[{label}] {n} o de {from} type 0x{k:04x} -> {:?}",
                            d.map(|d| (d.ip, d.mac, d.netmask, d.gateway, d.model, d.dhcp))
                        );
                    }
                    None => println!("[{label}] {n} o de {from} (pas ADDP)"),
                }
            }
            Err(e) => {
                if e.kind() != std::io::ErrorKind::ConnectionReset {
                    println!("[{label}] erreur {e}");
                }
            }
        }
    }
}

#[tokio::main]
async fn main() {
    let req = addp::build_discovery_request();
    let mut senders = Vec::new();
    for i in sonar_lib::interfaces::list() {
        let ip: Ipv4Addr = i.ip.parse().unwrap();
        let mask: Ipv4Addr = i.netmask.parse().unwrap();
        let bcast = Ipv4Addr::from(u32::from(ip) | !u32::from(mask));
        match udp(SocketAddrV4::new(ip, 0), ip, false) {
            Ok(s) => {
                let s = std::sync::Arc::new(s);
                tokio::spawn(listen(format!("{} eph", i.name), s.clone()));
                senders.push((i.name.clone(), s, bcast));
            }
            Err(e) => println!("{} : socket envoi impossible {e}", i.name),
        }
        match udp(SocketAddrV4::new(ip, addp::PORT), ip, true) {
            Ok(s) => {
                tokio::spawn(listen(format!("{} :2362", i.name), std::sync::Arc::new(s)));
            }
            Err(e) => println!("{} : écoute 2362 impossible {e}", i.name),
        }
        println!("interface {} {ip}/{} broadcast {bcast}", i.name, i.prefix_len);
    }
    let secs: u64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(6);
    for round in 0..secs {
        for (name, s, bcast) in &senders {
            for dst in [addp::MULTICAST_ADDR, Ipv4Addr::BROADCAST, *bcast] {
                if let Err(e) = s.send_to(&req, SocketAddrV4::new(dst, addp::PORT)).await {
                    if round == 0 {
                        println!("{name} -> {dst} : envoi refusé {e}");
                    }
                }
            }
        }
        if round % 10 == 0 {
            println!("envoi {} / {secs}", round + 1);
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    println!("fin");
}
