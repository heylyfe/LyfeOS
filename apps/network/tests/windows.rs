#![cfg(windows)]

use network_diagnostics::WindowsDiagnostics;

#[test]
fn constructor_opens_and_closes_pdh() {
    let _diagnostics = WindowsDiagnostics::new();
}

#[test]
fn constructor_rejects_invalid_dns_names() {
    assert!(WindowsDiagnostics::with_dns_query("").is_err());
    assert!(WindowsDiagnostics::with_dns_query("bad\0name").is_err());
}
