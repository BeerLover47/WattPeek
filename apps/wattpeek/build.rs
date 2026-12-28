fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "msvc" {
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
        let manifest_path = std::path::Path::new(&manifest_dir).join("wattpeek.manifest");
        println!("cargo:rerun-if-changed={}", manifest_path.display());
        println!("cargo:rustc-link-arg-bin=wattpeek=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bin=wattpeek=/MANIFESTINPUT:{}",
            manifest_path.display()
        );
    }
}
