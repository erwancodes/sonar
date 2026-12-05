use std::path::Path;

use crate::model::{Device, Vendor};

const HEADERS: [&str; 15] = [
    "ip", "mac", "digi", "fabricant", "modele", "firmware", "masque", "passerelle", "dhcp", "nom_hote", "dns",
    "ports_ouverts", "latence_ms", "interface", "source",
];

fn opt(v: &Option<String>) -> String {
    v.clone().unwrap_or_default()
}

pub fn to_csv(devices: &[Device]) -> Result<Vec<u8>, String> {
    let mut w = csv::WriterBuilder::new().delimiter(b';').from_writer(Vec::new());
    w.write_record(HEADERS).map_err(|e| e.to_string())?;
    for d in devices {
        let ports = d.open_ports.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(" ");
        w.write_record([
            d.ip.clone(),
            opt(&d.mac),
            if d.is_digi { "oui" } else { "non" }.into(),
            match d.vendor {
                Vendor::Digi => "Digi",
                Vendor::Moxa => "Moxa",
                Vendor::Other => "",
            }
            .into(),
            opt(&d.model),
            opt(&d.firmware),
            opt(&d.netmask),
            opt(&d.gateway),
            d.dhcp.map(|b| if b { "oui" } else { "non" }.to_string()).unwrap_or_default(),
            opt(&d.hostname),
            opt(&d.dns),
            ports,
            d.latency_ms.map(|l| l.to_string()).unwrap_or_default(),
            opt(&d.via),
            serde_json::to_value(d.source).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default(),
        ])
        .map_err(|e| e.to_string())?;
    }
    w.into_inner().map_err(|e| e.to_string())
}

/// Écrit le CSV avec un BOM UTF-8 et des « ; » pour qu'Excel FR l'ouvre correctement.
pub fn write(devices: &[Device], path: &Path) -> Result<(), String> {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend(to_csv(devices)?);
    std::fs::write(path, bytes).map_err(|e| format!("Impossible d'écrire {} : {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Source;

    #[test]
    fn csv_rows() {
        let devices = vec![Device {
            ip: "192.168.1.50".into(),
            mac: Some("00:40:9D:31:52:A8".into()),
            is_digi: true,
            vendor: Vendor::Digi,
            model: Some("Digi Connect ME; rev B".into()),
            dhcp: Some(false),
            open_ports: vec![80, 23],
            source: Source::Addp,
            ..Default::default()
        }];
        let s = String::from_utf8(to_csv(&devices).unwrap()).unwrap();
        let mut lines = s.lines();
        assert!(lines.next().unwrap().starts_with("ip;mac;digi"));
        let row = lines.next().unwrap();
        assert!(row.contains("192.168.1.50;00:40:9D:31:52:A8;oui;Digi;\"Digi Connect ME; rev B\""));
        assert!(row.contains(";non;"));
        assert!(row.contains("80 23"));
        assert!(row.ends_with(";addp"));
    }

    #[test]
    fn writes_with_bom() {
        let p = std::env::temp_dir().join("sonar-test-export.csv");
        write(&[], &p).unwrap();
        let b = std::fs::read(&p).unwrap();
        assert_eq!(&b[..3], &[0xEF, 0xBB, 0xBF]);
        let _ = std::fs::remove_file(p);
    }
}
