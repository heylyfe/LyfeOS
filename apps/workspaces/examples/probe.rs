#[cfg(windows)]
fn main() {
    use workspaces_core::*;
    println!(
        "{:?}",
        capture_places(&WindowsDesktop::new(), "a", &DenyList::default()).map(|w| w.rules)
    );
}
#[cfg(not(windows))]
fn main() {}
