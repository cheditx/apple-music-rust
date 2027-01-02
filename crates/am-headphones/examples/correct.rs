//! Downloads the first answer to each search and works out its filters.
//!
//! `cargo run -p am-headphones --example correct -- "oriveti od200" "hd 600"`

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use am_audio::headphone::{correct, LIMIT};
use am_headphones::{download, list, target};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cache = std::env::temp_dir().join("am-headphones-example");
    list::entries();
    for text in std::env::args().skip(1) {
        let began = Instant::now();
        let found = list::search(&text);
        let time = began.elapsed();
        println!("\n\"{text}\": {} results in {time:?}", found.len());
        let Some(entry) = found.first() else {
            continue;
        };
        println!("{}, {}, {:?}", entry.name, entry.reviewer, entry.kind);
        let began = Instant::now();
        let measured = download::measurement(&cache, entry).await?;
        println!("  measurement in {:?}", began.elapsed());
        for target in target::targets(entry.kind) {
            let stop = AtomicBool::new(false);
            let correction = correct(&measured, &target.response()?, &stop, LIMIT)?;
            println!(
                "  {}: {:.2} dB before, {:.2} dB after, {} filters",
                target.name,
                correction.error_now(),
                correction.error_predicted(),
                correction.filters.len()
            );
        }
    }
    Ok(())
}
