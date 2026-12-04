//! Scan d'un /24 en ligne de commande : `cargo run --example scan -- 192.168.1`
use std::sync::{atomic::AtomicBool, Arc};
use std::time::{Duration, Instant};

#[tokio::main]
async fn main() {
    let arg = std::env::args().nth(1).unwrap_or_else(|| "192.168.1".into());
    let prefix = sonar_lib::scanner::parse_prefix(&arg).expect("préfixe invalide");
    let local_ips = sonar_lib::interfaces::targets(None).into_iter().map(|(_, ip, _)| ip).collect();
    let opts = sonar_lib::scanner::ScanOptions { prefix, timeout: Duration::from_millis(1000), local_ips };
    let start = Instant::now();
    let n = sonar_lib::scanner::scan(opts, Arc::new(AtomicBool::new(false)), |d| {
        println!("{:<15} {:<18} digi={} ports={:?} {:?}ms", d.ip, d.mac.unwrap_or_default(), d.is_digi, d.open_ports, d.latency_ms);
    }, |_, _| {})
    .await;
    println!("{n} hôtes en {:.1} s", start.elapsed().as_secs_f32());
}
