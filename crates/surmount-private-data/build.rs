//! Derive SOURCE_STAMP from crate sources at compile time.

#[path = "src/stamp.rs"]
mod stamp;

fn main() {
    let manifest =
        std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let stamp = stamp::derive_source_stamp(&manifest).expect("derive source stamp");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"))
        .join("source_stamp.txt");
    std::fs::write(&out, stamp.as_bytes()).expect("write source stamp");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=build.rs");
}
