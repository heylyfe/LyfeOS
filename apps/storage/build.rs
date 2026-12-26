//! Embeds the Common Controls 6 dependency in the window program, without which
//! Windows ignores the search box placeholder. No build crates are needed.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bin=storage-prototype=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bin=storage-prototype=/MANIFESTDEPENDENCY:type='win32' \
             name='Microsoft.Windows.Common-Controls' version='6.0.0.0' \
             processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
        );
    }
}
