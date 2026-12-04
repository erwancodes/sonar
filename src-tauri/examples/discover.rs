//! Découverte ADDP en ligne de commande, pour tester sans interface :
//! `cargo run --example discover` (avec `npm run fake-digi` dans un autre terminal).
use std::time::Duration;

#[tokio::main]
async fn main() {
    let targets = sonar_lib::interfaces::targets(None);
    println!("interfaces : {:?}", targets);
    let errors = sonar_lib::addp::discover(targets, Duration::from_secs(2), |d| {
        println!("{} {:?} {:?} {:?}", d.ip, d.mac, d.model, d.firmware);
    })
    .await;
    for e in errors {
        eprintln!("erreur : {e}");
    }
}
