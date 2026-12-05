use serde::{Deserialize, Serialize};

/// Un appareil trouvé par ADDP (Digi), par la découverte Moxa, par le scan de
/// sous-réseau ou par le balayage ARP hors plage.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub ip: String,
    pub mac: Option<String>,
    pub is_digi: bool,
    /// Fabricant reconnu (par le protocole qui a répondu ou par le préfixe MAC).
    #[serde(default)]
    pub vendor: Vendor,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub firmware: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub netmask: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gateway: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dhcp: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hostname: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dns: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open_ports: Vec<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u32>,
    /// Interface locale par laquelle l'appareil a répondu.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// Hors du sous-réseau de la carte qui l'a trouvé (balayage ARP).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub off_subnet: Option<bool>,
    pub source: Source,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    #[default]
    Addp,
    Moxa,
    Scan,
    Arp,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Vendor {
    Digi,
    Moxa,
    #[default]
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub done: u32,
    pub total: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanDone {
    pub source: Source,
    pub count: u32,
    pub elapsed_ms: u64,
    /// Interfaces sur lesquelles l'envoi a échoué (pare-feu, interface down...).
    pub errors: Vec<String>,
    /// Recherche hors plage : MAC recherchée qui a répondu (le balayage s'est arrêté là).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found: Option<String>,
}

/// Préfixe OUI attribué à Digi International.
pub const DIGI_OUIS: &[&str] = &["00:40:9D"];
/// Préfixes OUI attribués à Moxa.
pub const MOXA_OUIS: &[&str] = &["00:90:E8", "50:0B:88"];

fn has_oui(mac: &str, ouis: &[&str]) -> bool {
    let up = mac.to_ascii_uppercase().replace('-', ":");
    ouis.iter().any(|oui| up.starts_with(oui))
}

pub fn is_digi_mac(mac: &str) -> bool {
    has_oui(mac, DIGI_OUIS)
}

pub fn is_moxa_mac(mac: &str) -> bool {
    has_oui(mac, MOXA_OUIS)
}

/// Fabricant d'après le préfixe MAC.
pub fn vendor_of_mac(mac: Option<&str>) -> Vendor {
    match mac {
        Some(m) if is_digi_mac(m) => Vendor::Digi,
        Some(m) if is_moxa_mac(m) => Vendor::Moxa,
        _ => Vendor::Other,
    }
}

pub fn format_mac(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// Lit une adresse MAC saisie à la main : 00:40:9D:12:34:56, 00-40-9d-12-34-56,
/// 0040.9d12.3456 ou 00409D123456.
pub fn parse_mac(s: &str) -> Option<[u8; 6]> {
    let hex: String = s.chars().filter(|c| !matches!(c, ':' | '-' | '.' | ' ')).collect();
    if hex.len() != 12 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 6];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_typed_mac() {
        let want = Some([0x00, 0x40, 0x9D, 0x12, 0x34, 0x56]);
        assert_eq!(parse_mac("00:40:9D:12:34:56"), want);
        assert_eq!(parse_mac("00-40-9d-12-34-56"), want);
        assert_eq!(parse_mac("0040.9d12.3456"), want);
        assert_eq!(parse_mac(" 00409D123456 "), want);
        assert_eq!(parse_mac("00:40:9D:12:34"), None);
        assert_eq!(parse_mac("00:40:9D:12:34:5G"), None);
        assert_eq!(parse_mac("é0:40:9D:12:34:56"), None);
    }

    #[test]
    fn digi_oui() {
        assert!(is_digi_mac("00:40:9d:12:34:56"));
        assert!(is_digi_mac("00-40-9D-12-34-56"));
        assert!(!is_digi_mac("00:11:22:33:44:55"));
    }

    #[test]
    fn moxa_oui() {
        assert!(is_moxa_mac("00:90:e8:11:22:33"));
        assert!(is_moxa_mac("50-0B-88-11-22-33"));
        assert_eq!(vendor_of_mac(Some("00:90:E8:00:00:01")), Vendor::Moxa);
        assert_eq!(vendor_of_mac(Some("00:40:9D:00:00:01")), Vendor::Digi);
        assert_eq!(vendor_of_mac(None), Vendor::Other);
    }

    #[test]
    fn mac_format() {
        assert_eq!(format_mac(&[0, 0x40, 0x9d, 1, 2, 0xab]), "00:40:9D:01:02:AB");
    }

    #[test]
    fn serializes_camel_case() {
        let d = Device { ip: "10.0.0.2".into(), is_digi: true, source: Source::Scan, ..Default::default() };
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"isDigi\":true"));
        assert!(json.contains("\"source\":\"scan\""));
    }
}
