//! Accès à la pile réseau Windows via l'IP Helper API (iphlpapi), sans droits admin :
//! table ARP (`GetIpNetTable2`), requête ARP ciblée (`SendARP`) et ping ICMP (`IcmpSendEcho`).

use std::collections::HashMap;
use std::net::Ipv4Addr;

fn usable_mac(bytes: &[u8]) -> bool {
    bytes.len() == 6
        && bytes.iter().any(|b| *b != 0)
        && !bytes.iter().all(|b| *b == 0xff)
        && bytes[0] & 0x01 == 0 // pas une MAC multicast
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::model::format_mac;
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetIpNetTable2, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, SendARP,
        ICMP_ECHO_REPLY, MIB_IPNET_TABLE2,
    };
    use windows_sys::Win32::Networking::WinSock::AF_INET;

    /// Adresse IPv4 au format attendu par l'API (ordre réseau en mémoire).
    fn raw(ip: Ipv4Addr) -> u32 {
        u32::from_ne_bytes(ip.octets())
    }

    pub fn arp_table() -> HashMap<Ipv4Addr, String> {
        let mut out = HashMap::new();
        unsafe {
            let mut table: *mut MIB_IPNET_TABLE2 = std::ptr::null_mut();
            if GetIpNetTable2(AF_INET, &mut table) != 0 || table.is_null() {
                return out;
            }
            let n = (*table).NumEntries as usize;
            let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), n);
            for row in rows {
                // NlnsUnreachable = 0, NlnsIncomplete = 1
                if row.State <= 1 {
                    continue;
                }
                let len = (row.PhysicalAddressLength as usize).min(32);
                let mac = &row.PhysicalAddress[..len];
                if !usable_mac(mac) {
                    continue;
                }
                let s_addr = row.Address.Ipv4.sin_addr.S_un.S_addr;
                let ip = Ipv4Addr::from(s_addr.to_ne_bytes());
                out.insert(ip, format_mac(mac));
            }
            FreeMibTable(table as *const c_void);
        }
        out
    }

    pub fn send_arp(ip: Ipv4Addr) -> Option<String> {
        let mut mac = [0u8; 8];
        let mut len: u32 = mac.len() as u32;
        let rc = unsafe { SendARP(raw(ip), 0, mac.as_mut_ptr() as *mut c_void, &mut len) };
        (rc == 0 && usable_mac(&mac[..len as usize])).then(|| format_mac(&mac[..len as usize]))
    }

    /// Ping ICMP via iphlpapi : marche sans droits admin, contrairement aux raw sockets.
    pub fn ping(ip: Ipv4Addr, timeout_ms: u32) -> Option<u32> {
        unsafe {
            let h = IcmpCreateFile();
            if h == INVALID_HANDLE_VALUE || h.is_null() {
                return None;
            }
            let data = *b"sonar-ping";
            let mut reply = vec![0u8; std::mem::size_of::<ICMP_ECHO_REPLY>() + data.len() + 8];
            let n = IcmpSendEcho(
                h,
                raw(ip),
                data.as_ptr() as *const c_void,
                data.len() as u16,
                std::ptr::null(),
                reply.as_mut_ptr() as *mut c_void,
                reply.len() as u32,
                timeout_ms,
            );
            let out = if n > 0 {
                let r = &*(reply.as_ptr() as *const ICMP_ECHO_REPLY);
                // IP_SUCCESS = 0, et la réponse doit venir de la cible (pas d'un routeur).
                (r.Status == 0 && r.Address == raw(ip)).then_some(r.RoundTripTime)
            } else {
                None
            };
            IcmpCloseHandle(h);
            out
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn arp_table() -> HashMap<Ipv4Addr, String> {
        HashMap::new()
    }
    pub fn send_arp(_ip: Ipv4Addr) -> Option<String> {
        None
    }
    pub fn ping(_ip: Ipv4Addr, _timeout_ms: u32) -> Option<u32> {
        None
    }
}

pub use imp::{arp_table, ping, send_arp};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_filter() {
        assert!(usable_mac(&[0, 0x40, 0x9d, 1, 2, 3]));
        assert!(!usable_mac(&[0; 6]));
        assert!(!usable_mac(&[0xff; 6]));
        assert!(!usable_mac(&[0x01, 0, 0x5e, 0, 0, 1]));
        assert!(!usable_mac(&[1, 2, 3]));
    }

    #[test]
    fn arp_table_reads() {
        // Ne doit pas paniquer ; sur une machine en réseau la table n'est jamais vide.
        let _ = arp_table();
    }

    #[cfg(windows)]
    #[test]
    fn ping_loopback() {
        assert!(ping(Ipv4Addr::LOCALHOST, 1000).is_some());
    }
}
