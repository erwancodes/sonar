use std::net::Ipv4Addr;

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Interface {
    pub name: String,
    pub ip: String,
    pub netmask: String,
    /// Préfixe /24 dérivé de l'IP, ex. "192.168.1".
    pub prefix: String,
    pub prefix_len: u32,
    /// Adresse APIPA 169.254.x.x : souvent un appareil Digi sans DHCP.
    pub link_local: bool,
}

pub fn prefix_of(ip: Ipv4Addr) -> String {
    let o = ip.octets();
    format!("{}.{}.{}", o[0], o[1], o[2])
}

/// Interfaces IPv4 actives, hors boucle locale. Les adresses privées passent en premier.
pub fn list() -> Vec<Interface> {
    let mut out: Vec<Interface> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback())
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) => Some(Interface {
                name: i.name.clone(),
                ip: v4.ip.to_string(),
                netmask: v4.netmask.to_string(),
                prefix: prefix_of(v4.ip),
                prefix_len: u32::from(v4.netmask).count_ones(),
                link_local: v4.ip.is_link_local(),
            }),
            _ => None,
        })
        .collect();
    out.sort_by_key(|i| {
        let ip: Ipv4Addr = i.ip.parse().unwrap_or(Ipv4Addr::UNSPECIFIED);
        (i.link_local, !ip.is_private(), i.name.to_lowercase().contains("virtual") || i.name.starts_with("vEthernet"))
    });
    out
}

/// Liste (nom, IP, masque) à utiliser pour l'ADDP. `only` restreint à une IP d'interface.
pub fn targets(only: Option<&str>) -> Vec<(String, Ipv4Addr, Ipv4Addr)> {
    list()
        .into_iter()
        .filter(|i| only.map_or(true, |o| o == i.ip))
        .filter_map(|i| Some((i.name, i.ip.parse().ok()?, i.netmask.parse().ok()?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix() {
        assert_eq!(prefix_of(Ipv4Addr::new(192, 168, 1, 42)), "192.168.1");
    }

    #[test]
    fn lists_without_panicking() {
        for i in list() {
            assert!(!i.ip.starts_with("127."));
        }
    }
}
