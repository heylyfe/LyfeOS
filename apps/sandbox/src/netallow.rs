//! Egress allow-list matching for the broker's proxy.
//!
//! The proxy itself is not implemented yet (phase S5). This module is the
//! decision function it will call, so the rules are fixed and tested now.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Why a destination was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EgressDenied {
    NetworkOff,
    NotInAllowlist(String),
    PrivateAddress(IpAddr),
    BadHost(String),
}

/// A host pattern is either an exact DNS name (`api.example.com`) or a
/// subdomain wildcard (`*.example.com`, which does not match `example.com`
/// itself). IP literals and bare TLD wildcards are refused.
pub fn is_valid_pattern(pattern: &str) -> bool {
    let p = pattern.trim();
    let name = p.strip_prefix("*.").unwrap_or(p);
    if name.contains('*') || p.parse::<IpAddr>().is_ok() {
        return false;
    }
    is_valid_dns_name(name) && name.contains('.')
}

fn is_valid_dns_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
}

/// Does `host` match one allow-list `pattern`? Case-insensitive, trailing dot
/// ignored.
pub fn host_matches(pattern: &str, host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let pattern = pattern.trim().to_ascii_lowercase();
    match pattern.strip_prefix("*.") {
        Some(suffix) => host.len() > suffix.len() + 1 && host.ends_with(&format!(".{suffix}")),
        None => host == pattern,
    }
}

/// Addresses the sandbox may never reach through the proxy, even if a name
/// resolves to them (DNS rebinding). Loopback is included: the inference
/// endpoint is granted separately and does not go through the proxy.
pub fn is_private_or_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_private_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_private_v4(v4);
            }
            is_private_v6(v6)
        }
    }
}

fn is_private_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || o[0] == 0
        // 100.64.0.0/10 carrier-grade NAT (also used by Tailscale)
        || (o[0] == 100 && (o[1] & 0xC0) == 64)
        // 198.18.0.0/15 benchmarking
        || (o[0] == 198 && (o[1] & 0xFE) == 18)
}

fn is_private_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    // An IPv4 address carried inside IPv6: well-known NAT64 (64:ff9b::/96) or
    // the old IPv4-compatible ::/96. Judge the IPv4 part, or
    // "64:ff9b::192.168.1.1" reaches the LAN on a NAT64 network.
    let embedded = Ipv4Addr::new((s[6] >> 8) as u8, s[6] as u8, (s[7] >> 8) as u8, s[7] as u8);
    let nat64 = s[0] == 0x64 && s[1] == 0xff9b && s[2..6] == [0; 4];
    let v4_compatible = s[..6] == [0; 6] && !ip.is_loopback() && !ip.is_unspecified();
    if (nat64 || v4_compatible) && is_private_v4(embedded) {
        return true;
    }
    ip.is_loopback()
        // 64:ff9b:1::/48 local-use NAT64: only ever a local translator
        || (s[0] == 0x64 && s[1] == 0xff9b && s[2] == 1)
        || ip.is_unspecified()
        || ip.is_multicast()
        // fc00::/7 unique local
        || (s[0] & 0xFE00) == 0xFC00
        // fe80::/10 link local
        || (s[0] & 0xFFC0) == 0xFE80
        // fec0::/10 site local (deprecated)
        || (s[0] & 0xFFC0) == 0xFEC0
}

/// Decide whether the proxy may connect `host` (already resolved to `ip`).
pub fn check_egress(
    policy: &crate::policy::NetworkPolicy,
    host: &str,
    ip: IpAddr,
) -> Result<(), EgressDenied> {
    use crate::policy::NetworkPolicy;
    if is_private_or_local(ip) {
        return Err(EgressDenied::PrivateAddress(ip));
    }
    let bare = host.trim_end_matches('.');
    if bare.parse::<IpAddr>().is_err() && !is_valid_dns_name(bare) {
        return Err(EgressDenied::BadHost(host.to_string()));
    }
    match policy {
        NetworkPolicy::Off => Err(EgressDenied::NetworkOff),
        NetworkPolicy::On => Ok(()),
        NetworkPolicy::Allowlist(patterns) => {
            if patterns.iter().any(|p| host_matches(p, host)) {
                Ok(())
            } else {
                Err(EgressDenied::NotInAllowlist(host.to_string()))
            }
        }
    }
}
