//! Embeds the source-content identity used to admit persisted fragments.

#[path = "src/build_identity.rs"]
mod build_identity;

fn main() {
    let root = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let identity = build_identity::compute(&root)
        .unwrap_or_else(|error| panic!("cannot compute fragment build identity: {error}"));
    for path in identity.watched {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    println!(
        "cargo:rustc-env=FRAGMENT_BUILD_IDENTITY={}",
        identity.digest
    );
}
