//! Faux appareils Digi pour tester Sonar sans matériel.
//!
//! ```powershell
//! cargo run --example fake_responder
//! ```
//!
//! Écoute le groupe ADDP 224.0.5.128:2362 sur toutes les interfaces et répond à chaque
//! requête de découverte avec trois appareils fictifs.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};

use socket2::{Domain, Protocol, Socket, Type};
use sonar_lib::addp::{self, tag};

fn device(mac_tail: u8, ip: [u8; 4], name: &str, host: &str, fw: &str, dhcp: bool) -> Vec<u8> {
    addp::build_response(&[
        (tag::MAC, vec![0x00, 0x40, 0x9d, 0x5a, 0x10, mac_tail]),
        (tag::IP, ip.to_vec()),
        (tag::NETMASK, vec![255, 255, 255, 0]),
        (tag::NETWORK_NAME, host.as_bytes().to_vec()),
        (tag::FIRMWARE, fw.as_bytes().to_vec()),
        (tag::GATEWAY, vec![ip[0], ip[1], ip[2], 1]),
        (tag::DEVICE_NAME, name.as_bytes().to_vec()),
        (tag::DNS, vec![ip[0], ip[1], ip[2], 1]),
        (tag::DHCP, vec![dhcp as u8]),
    ])
}

fn main() -> std::io::Result<()> {
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    s.bind(&SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, addp::PORT)).into())?;
    let mut joined = 0;
    for i in sonar_lib::interfaces::list() {
        if let Ok(ip) = i.ip.parse::<Ipv4Addr>() {
            if s.join_multicast_v4(&addp::MULTICAST_ADDR, &ip).is_ok() {
                println!("groupe ADDP rejoint sur {} ({ip})", i.name);
                joined += 1;
            }
        }
    }
    s.join_multicast_v4(&addp::MULTICAST_ADDR, &Ipv4Addr::LOCALHOST).ok();
    println!("{joined} interface(s). En attente de requêtes ADDP... (Ctrl+C pour quitter)");

    let sock: UdpSocket = s.into();
    let replies = [
        device(0x01, [192, 168, 1, 50], "Digi Connect ME", "ligne-3-automate", "82000856_F6 08/21/2015", false),
        device(0x02, [192, 168, 1, 51], "Digi PortServer TS 4", "quai-b-badgeuse", "82000747_W 05/2019", true),
        device(0x03, [169, 254, 12, 7], "Digi Connect IT 4", "", "24.3.28.88", true),
    ];
    let mut buf = [0u8; 1500];
    loop {
        let (n, from) = sock.recv_from(&mut buf)?;
        match addp::parse_header(&buf[..n]) {
            Some(h) if h.kind == addp::TYPE_DISCOVERY_REQUEST => {
                println!("requête de {from}, envoi de {} réponses", replies.len());
                for r in &replies {
                    sock.send_to(r, from)?;
                }
            }
            _ => {}
        }
    }
}
