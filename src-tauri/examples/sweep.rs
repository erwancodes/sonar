//! Diagnostic : recherche Moxa puis balayage ARP hors plage, en console.
//! `cargo run --example sweep -- 192.168.1.0/24 10.0.0.0/16`
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sonar_lib::{arpsweep, interfaces, model, moxa};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let errs = moxa::discover(interfaces::targets(None), Duration::from_secs(2), |d| {
        println!("MOXA {} {}", d.ip, d.mac.unwrap_or_default())
    })
    .await;
    println!("moxa : erreurs {errs:?}");

    if let Err(e) = arpsweep::npcap_available() {
        println!("{e}");
        return;
    }
    let list = if args.is_empty() { arpsweep::DEFAULT_RANGES.iter().map(|s| s.to_string()).collect() } else { args };
    let targets = arpsweep::ordered_targets(&arpsweep::parse_ranges(&list).unwrap());
    for a in arpsweep::adapters().into_iter().filter(|a| a.has_gateway) {
        println!("carte {} {:?} {} adresses", a.name, a.ipv4, targets.len());
        let t0 = Instant::now();
        let home = a.clone();
        let r = arpsweep::sweep(&a, &targets, 3000, Arc::new(AtomicBool::new(false)), move |ip, mac| {
            let m = model::format_mac(&mac);
            println!(
                "  {:>6} ms  {ip:<16} {m}  {:?}{}",
                t0.elapsed().as_millis(),
                model::vendor_of_mac(Some(&m)),
                if home.on_link(ip) { "" } else { "  <<< HORS PLAGE" }
            );
        }, |_, _| {});
        println!("  fin {:?} en {:.1} s", r, t0.elapsed().as_secs_f32());
    }
}
