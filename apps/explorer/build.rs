// Embeds explorer.manifest (Common Controls v6), so that TaskDialogIndirect and
// the other v6 calls resolve, also for code that Windows tools load into the
// program. MSVC only.
fn main() {
    println!("cargo:rerun-if-changed=explorer.manifest");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("explorer.manifest");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest.display()
        );
    }
}
