// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! The dnssd topic tree — owned here, ONCE, and derived from the contract.
//!
//! ```text
//! APK.audio/System/Protocols/dnssd/Device/{service_type}/{instance}/{key}
//! ```
//!
//! One topic per attribute of every resolved instance, QoS 0, NOT retained
//! (the v40 field-per-topic shape the Discovered-tab builder sweeps).
//! `apkaudio_contracts::topics::protocols` owns the `System/Protocols/{proto}`
//! shape (RP-07); nothing else in this crate spells any of it.

use apkaudio_contracts::topics;

/// The protocol token this plugin answers to on the bus.
pub const PROTO: &str = "dnssd";

/// Attribute keys per resolved instance. Order here is the UI column order.
///
/// `vendor` follows `addresses` because that is where it comes from: a host
/// that built its IPv6 address by SLAAC embedded its MAC in the low 64 bits.
/// It stays blank under RFC 4941 privacy addressing.
pub const DEVICE_KEYS: [&str; 11] = [
    "service_type",
    "instance",
    "hostname",
    "addresses",
    // The address `vendor` was read out of — the evidence for the name.
    "mac",
    "vendor",
    "port",
    "txt",
    "status",
    // `-1` while the service is resolving — see `apkaudio_contracts::presence`.
    "last_online",
    "online_since",
];

/// `APK.audio/System/Protocols/dnssd/Device`. Both segments are literals of
/// this crate, so the contract's refusal is unreachable.
pub fn device_root() -> String {
    topics::protocols(PROTO, &["Device"]).expect("`dnssd` and `Device` are plain segments the contract cannot refuse")
}

/// One service's prefix. `service_type` and `instance` arrive sanitised
/// (`sanitize_segment`), so the contract builder cannot refuse them either;
/// should it ever, the root-joined form is the same string.
pub fn service(service_type: &str, instance: &str) -> String {
    topics::protocols(PROTO, &["Device", service_type, instance])
        .unwrap_or_else(|_| format!("{}/{service_type}/{instance}", device_root()))
}

/// One attribute's topic under a service prefix.
pub fn field(prefix: &str, key: &str) -> String {
    format!("{prefix}/{key}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The device root is the contract's `protocols` shape (RP-07).
    #[test]
    fn the_device_root_is_the_contract_protocols_root() {
        assert_eq!(device_root(), "APK.audio/System/Protocols/dnssd/Device");
        assert_eq!(device_root(), topics::protocols("dnssd", &["Device"]).unwrap());
    }

    /// Every field topic of a service parses back as the dnssd protocol tree.
    #[test]
    fn every_field_topic_is_under_the_root_and_parses() {
        let prefix = service("_ipp__tcp", "Office");
        assert!(prefix.starts_with(&format!("{}/", device_root())));
        for key in DEVICE_KEYS {
            let t = field(&prefix, key);
            match topics::parse(&t) {
                topics::ParsedTopic::Protocols { proto, path } => {
                    assert_eq!(proto, PROTO);
                    assert_eq!(path, ["Device", "_ipp__tcp", "Office", key]);
                }
                other => panic!("{t} parsed as {other:?}"),
            }
        }
    }
}
