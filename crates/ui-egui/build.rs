//! Emit empty contributor/model credit tables so no developer personal data is baked into the binary.

fn main() {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default()).join("credits.rs");
    let body = "pub static TOTAL_COMMITS: u64 = 0;\npub static CONTRIBUTORS: &[Contributor] = &[];\npub static MODELS: &[Model] = &[];\n";
    if let Err(e) = std::fs::write(&out, body) {
        println!("cargo::warning=writing {}: {e}", out.display());
    }
}
