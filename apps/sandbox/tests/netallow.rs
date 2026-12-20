use sandbox_core::netallow::*;
use sandbox_core::policy::NetworkPolicy;
use std::net::IpAddr;

fn ip(s: &str) -> IpAddr {
    s.parse().unwrap()
}

#[test]
fn patterns() {
    assert!(is_valid_pattern("crates.io"));
    assert!(is_valid_pattern("*.github.com"));
    for bad in [
        "*",
        "*.com.*",
        "com",
        "*.com",
        "10.0.0.1",
        "::1",
        "exa mple.com",
        "-a.com",
        "",
    ] {
        assert!(!is_valid_pattern(bad), "{bad}");
    }
}

#[test]
fn matching() {
    assert!(host_matches("crates.io", "CRATES.io."));
    assert!(!host_matches("crates.io", "static.crates.io"));
    assert!(host_matches("*.crates.io", "static.crates.io"));
    assert!(!host_matches("*.crates.io", "crates.io"));
    assert!(!host_matches("*.crates.io", "evilcrates.io"));
}

#[test]
fn private_and_local_addresses() {
    for a in [
        "127.0.0.1",
        "10.1.2.3",
        "172.16.0.1",
        "192.168.1.1",
        "169.254.1.1",
        "100.64.0.1",
        "0.0.0.0",
        "198.18.0.1",
        "::1",
        "fe80::1",
        "fd00::1",
        "::ffff:192.168.0.1",
        "224.0.0.1",
        // NAT64 and IPv4-compatible forms of private IPv4 addresses
        "64:ff9b::192.168.1.1",
        "64:ff9b::7f00:1",
        "64:ff9b:1::808:808",
        "::127.0.0.1",
        // deprecated site-local, still routed locally by some stacks
        "fec0::1",
    ] {
        assert!(is_private_or_local(ip(a)), "{a}");
    }
    for a in [
        "1.1.1.1",
        "140.82.112.3",
        "2606:4700::1111",
        "100.128.0.1",
        "64:ff9b::101:101",
    ] {
        assert!(!is_private_or_local(ip(a)), "{a}");
    }
}

#[test]
fn egress_decisions() {
    let allow = NetworkPolicy::Allowlist(vec!["*.crates.io".into(), "github.com".into()]);
    assert_eq!(
        check_egress(&allow, "static.crates.io", ip("1.2.3.4")),
        Ok(())
    );
    assert_eq!(
        check_egress(&allow, "github.com", ip("140.82.112.3")),
        Ok(())
    );
    assert_eq!(
        check_egress(&allow, "example.com", ip("1.2.3.4")),
        Err(EgressDenied::NotInAllowlist("example.com".into()))
    );
    // DNS rebinding to a private address is refused even for allowed names.
    assert_eq!(
        check_egress(&allow, "github.com", ip("192.168.0.10")),
        Err(EgressDenied::PrivateAddress(ip("192.168.0.10")))
    );
    assert_eq!(
        check_egress(&NetworkPolicy::Off, "github.com", ip("1.2.3.4")),
        Err(EgressDenied::NetworkOff)
    );
    assert_eq!(
        check_egress(&NetworkPolicy::On, "anything.example", ip("1.2.3.4")),
        Ok(())
    );
    assert_eq!(
        check_egress(&NetworkPolicy::On, "local", ip("127.0.0.1")),
        Err(EgressDenied::PrivateAddress(ip("127.0.0.1")))
    );
    assert!(matches!(
        check_egress(&NetworkPolicy::On, "bad host", ip("1.2.3.4")),
        Err(EgressDenied::BadHost(_))
    ));
}
