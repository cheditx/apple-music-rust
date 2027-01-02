//! Compresses the list and the targets in `assets`, which are kept as plain text.

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=assets");
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    for file in std::fs::read_dir("assets").expect("assets") {
        let file = file.expect("file");
        let text = std::fs::read(file.path()).expect("text");
        let small = miniz_oxide::deflate::compress_to_vec(&text, 10);
        std::fs::write(Path::new(&out).join(file.file_name()), small).expect("write");
    }
}
