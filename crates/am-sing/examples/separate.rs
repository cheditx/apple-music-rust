//! `separate <model> <stereo 44.1 kHz f32le raw> <out voice raw>`: the voice of a
//! whole song, and how long it takes.
use am_audio::Separator;

fn main() {
    let mut args = std::env::args().skip(1);
    let (model, input, output) = (
        args.next().expect("model"),
        args.next().expect("input"),
        args.next().expect("output"),
    );
    let started = std::time::Instant::now();
    let network = am_sing::Network::load(model.as_ref()).expect("loads");
    println!("loaded in {:?}", started.elapsed());
    let bytes = std::fs::read(input).expect("reads");
    let song: Vec<f32> = bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    let length = network.frames() * 2;
    let mut voice = Vec::new();
    for (n, piece) in song.chunks(length).enumerate() {
        let mut passage = piece.to_vec();
        passage.resize(length, 0.0);
        let started = std::time::Instant::now();
        let found = network.voice(&passage).expect("runs");
        println!("passage {n}: {:?}", started.elapsed());
        voice.extend_from_slice(&found[..piece.len()]);
    }
    let bytes: Vec<u8> = voice.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(output, bytes).expect("writes");
    println!("done");
    std::thread::sleep(std::time::Duration::from_secs(2));
}
