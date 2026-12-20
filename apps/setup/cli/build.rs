// Embeds setup.exe.manifest so Windows never shows an admin prompt for a
// program named "setup" (installer detection). MSVC only; see README.
fn main() {
    println!("cargo:rerun-if-changed=setup.exe.manifest");
    println!("cargo:rerun-if-env-changed=LYFEOS_RELEASE_KEY");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("setup.exe.manifest");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest.display()
        );
    }
}
