// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! The domain — pure. What a resolved service means, what a host is, and the
//! restate register the agent says again on its timer.
//!
//! Owns: [`Picture`] (services → per-field statements, services → hosts),
//! the classifier [`dnssd_device_class`], [`txt_model`], [`txt_document`],
//! and the host's presence [`Sighting`]. Must not: name the mDNS crate (that is
//! [`crate::browser`]) or a client (the agent in `lib.rs`). Every function
//! here runs in a test with no daemon and no broker.

use crate::browser::Service;
use crate::topics;
use apkaudio_contracts::device_publish::Sighting;
use apkaudio_contracts::device_record::DeviceRecordStatus;
use apkaudio_contracts::presence;
use apkaudio_contracts::topics::sanitize_segment;
use std::collections::{BTreeSet, HashMap};

/// Where a MAC and a manufacturer come from — LIB.MAC_LOOKUP in the agent, a
/// stub in the tests. DNS-SD advertises no hardware address; a SLAAC IPv6
/// address embeds one (`apkaudio_maclookup::Oui::from_ipv6`).
pub trait Vendors {
    fn mac_of_any(&self, addresses: &[String]) -> Option<String>;
    fn vendor_of_any(&self, addresses: &[String]) -> Option<String>;
}

impl Vendors for apkaudio_maclookup::MacVendors {
    fn mac_of_any(&self, addresses: &[String]) -> Option<String> {
        apkaudio_maclookup::MacVendors::mac_of_any(self, addresses.iter().map(String::as_str)).map(|m| m.to_string())
    }
    fn vendor_of_any(&self, addresses: &[String]) -> Option<String> {
        apkaudio_maclookup::MacVendors::vendor_of_any(self, addresses.iter().map(String::as_str))
    }
}

/// One machine on the network, as every service it advertises adds up to it.
///
/// The join key is the hostname: a device is a box, and a service is one
/// thing the box is offering.
#[derive(Debug, Default, Clone)]
pub struct DnssdHost {
    /// Service types seen on this host — `_ipp._tcp`, `_ssh._tcp`. The only
    /// description DNS-SD gives, so it is what `deviceClass` is built from.
    pub service_types: BTreeSet<String>,
    pub addresses: BTreeSet<String>,
    /// Prefixes of the per-service topics this host owns, so a removal can
    /// tell whether the host has any services left.
    pub services: BTreeSet<String>,
    /// The model a TXT record states (`md=Google Nest Mini`), when one does —
    /// see [`txt_model`]. `None` is the honest answer for most hosts.
    pub model: Option<String>,
}

/// The TXT key that states a MODEL, PER SERVICE TYPE, most specific first — wire keys of
/// each service's own record, not a device list. A key means a model only in the service
/// that documents it so (ROAD-3567): `md` is Google Cast's model but RAOP's list of metadata
/// types (`md=0,1,2`), so an Apple TV whose `_raop` record resolved first read
/// `model = 0,1,2`, and the title flipped with resolution order. `_raop` states its model as
/// `am`, `_companion-link` as `rpMd`, AirPlay and `_device-info` as `model`, the printer
/// services as `ty` / `usb_MDL` (IPP Everywhere). Any other service: `model` alone.
fn txt_model_keys(service_type: &str) -> &'static [&'static str] {
    let ty = service_type.trim_end_matches('.').trim_end_matches(".local").to_ascii_lowercase();
    match ty.as_str() {
        "_googlecast._tcp" => &["md"],
        "_raop._tcp" => &["am"],
        "_companion-link._tcp" => &["rpmd"],
        "_airplay._tcp" | "_device-info._tcp" => &["model"],
        "_ipp._tcp" | "_ipps._tcp" | "_printer._tcp" | "_pdl-datastream._tcp" | "_uscan._tcp" => &["ty", "usb_mdl"],
        _ => &["model"],
    }
}

/// The model a service's TXT record states, read only from the key its service type
/// documents as the model (see [`txt_model_keys`]), or `None`.
///
/// NOT THE HOSTNAME. The sighting used to carry the hostname as its model, so
/// every Cast device read `model = 0bb426e5-….local` — a name, not what it is.
pub fn txt_model<'a>(service_type: &str, props: impl IntoIterator<Item = (&'a str, &'a str)>) -> Option<String> {
    let props: Vec<(&str, &str)> = props.into_iter().collect();
    txt_model_keys(service_type).iter().find_map(|want| {
        props
            .iter()
            .find(|(k, v)| k.eq_ignore_ascii_case(want) && !v.trim().is_empty())
            .map(|(_, v)| v.trim().to_string())
    })
}

/// What a set of advertised service types says the machine is.
///
/// Read downstream by `element.rs::KEYWORDS` to infer direction, so the words
/// matter: a host offering `_ipp` is a printer and takes work in. Anything
/// unrecognised stays "Network Host" — a DNS-SD responder is not evidence of
/// what a box is FOR.
pub fn dnssd_device_class(service_types: &BTreeSet<String>) -> String {
    let has = |needle: &str| service_types.iter().any(|t| t.contains(needle));
    if has("_ipp") || has("_printer") || has("_pdl-datastream") {
        "Printer".to_string()
    } else if has("_airplay") || has("_raop") || has("_googlecast") {
        "Media Player".to_string()
    } else if has("_rtsp") || has("_ravenna") || has("_netaudio") {
        "Audio Interface".to_string()
    } else if has("_workstation") || has("_ssh") || has("_smb") || has("_afpovertcp") {
        "Workstation".to_string()
    } else {
        "Network Host".to_string()
    }
}

/// Strip the trailing `.local.` domain from a DNS-SD name before it becomes a
/// topic level. The domain is constant across every record published here.
pub fn strip_local_domain(raw: &str) -> &str {
    raw.trim_end_matches('.').trim_end_matches("local").trim_end_matches('.')
}

/// The `txt` topic's payload: a TXT record as a JSON object, one key per
/// property (PLAN-946.02). An empty record is `{}`, not `"-"`. Duplicate keys
/// are legal in TXT and not in JSON — the last one wins.
pub fn txt_document(properties: impl Iterator<Item = (String, String)>) -> String {
    let map: serde_json::Map<String, serde_json::Value> =
        properties.map(|(key, value)| (key, serde_json::Value::String(value))).collect();
    serde_json::Value::Object(map).to_string()
}

/// One host, as a presence sighting.
///
/// IDENTITY IS THE MAC, THEN THE HOSTNAME. Not the address: DNS-SD hosts move
/// between addresses and this agent sees both families for the same box. The
/// addresses still reach the document through `notes`.
pub fn dnssd_sighting(hostname: &str, host: &DnssdHost, vendors: &dyn Vendors) -> Sighting {
    let addresses: Vec<String> = host.addresses.iter().cloned().collect();
    let mut sighting = Sighting::new("dnssd", hostname)
        .class(&dnssd_device_class(&host.service_types))
        .made_by(
            &vendors.vendor_of_any(&addresses).unwrap_or_else(|| "-".to_string()),
            host.model.as_deref().unwrap_or_default(),
        )
        .status(DeviceRecordStatus::Identified);
    if let Some(mac) = vendors.mac_of_any(&addresses) {
        sighting = sighting.serial(&mac);
    }
    // The service list is the evidence behind `deviceClass`, carried so a
    // reader can disagree with the classification rather than trust it.
    if !host.service_types.is_empty() {
        sighting = sighting.raw_idn(&host.service_types.iter().cloned().collect::<Vec<_>>().join(" "));
    }
    if !addresses.is_empty() {
        sighting = sighting.notes(&format!("reachable at {}", addresses.join(", ")));
    }
    sighting
}

/// What one resolution asks the agent to do on the bus and in presence.
pub struct Resolved {
    /// Every field of the service, in [`topics::DEVICE_KEYS`] order — all of
    /// them, every resolution (unkept: a skipped write is a value no later
    /// subscriber can see).
    pub statements: Vec<(String, String)>,
    /// How many of those are news — for the log line only.
    pub news: usize,
    /// The service row's prefix, linked to its host's presence.
    pub prefix: String,
    /// The host's sighting, when the service named a host.
    pub sighting: Option<Sighting>,
    /// The presence id the host moved FROM (hostname → MAC), to retire.
    pub retire: Option<String>,
}

/// What one removal asks the agent to do.
pub struct Removed {
    pub prefix: String,
    /// Hosts whose LAST service just went, as sightings to say gone.
    pub gone: Vec<Sighting>,
}

/// The whole known picture: the restate register, the arrival stamps, and
/// the services folded into hosts.
#[derive(Default)]
pub struct Picture {
    /// `{topic: value}` — what the last resolution produced, said again on
    /// the restate timer.
    pub published: HashMap<String, String>,
    arrived: presence::Presence,
    hosts: HashMap<String, DnssdHost>,
    /// `{hostname: the id presence was last told}`.
    reported: HashMap<String, String>,
}

impl Picture {
    pub fn new() -> Self {
        Picture { arrived: presence::Presence::new(), ..Default::default() }
    }

    /// Fold one resolved service in.
    pub fn resolve(&mut self, service: &Service, vendors: &dyn Vendors, now_secs: u64) -> Resolved {
        let prefix = service_prefix(&service.ty_domain, &service.fullname);
        let txt = txt_document(service.txt.iter().cloned());
        let values = [
            service.ty_domain.trim_end_matches('.').to_string(),
            service.fullname.clone(),
            service.host.trim_end_matches('.').to_string(),
            service.addresses.join(", "),
            vendors.mac_of_any(&service.addresses).unwrap_or_else(|| "-".to_string()),
            vendors.vendor_of_any(&service.addresses).unwrap_or_else(|| "-".to_string()),
            service.port.to_string(),
            txt,
            "identified".to_string(),
            presence::ONLINE_NOW.to_string(),
            self.arrived.since(&prefix, now_secs).to_string(),
        ];
        let mut statements = Vec::with_capacity(values.len());
        let mut news = 0usize;
        for (key, value) in topics::DEVICE_KEYS.iter().zip(values) {
            let topic = topics::field(&prefix, key);
            if self.published.get(&topic).is_none_or(|p| *p != value) {
                news += 1;
            }
            self.published.insert(topic.clone(), value.clone());
            statements.push((topic, value));
        }

        let hostname = service.host.trim_end_matches('.').to_string();
        let (mut sighting, mut retire) = (None, None);
        if !hostname.is_empty() {
            let entry = self.hosts.entry(hostname.clone()).or_default();
            entry.service_types.insert(service.ty_domain.trim_end_matches('.').to_string());
            entry.addresses.extend(service.addresses.iter().cloned());
            entry.services.insert(prefix.clone());
            if entry.model.is_none() {
                entry.model = txt_model(&service.ty_domain, service.txt.iter().map(|(k, v)| (k.as_str(), v.as_str())));
            }
            let s = dnssd_sighting(&hostname, entry, vendors);
            // The id moves from the hostname to the MAC when an address that
            // yields one arrives; the id it moved from is retired. Addresses
            // only accumulate, so it moves once.
            let id = s.device_id();
            if let Some(old) = self.reported.insert(hostname, id.clone()) {
                if old != id {
                    retire = Some(old);
                }
            }
            sighting = Some(s);
        }
        Resolved { statements, news, prefix, sighting, retire }
    }

    /// Drop one removed service. A host goes only when its LAST service goes.
    pub fn remove(&mut self, ty_domain: &str, fullname: &str, vendors: &dyn Vendors) -> Removed {
        let prefix = service_prefix(ty_domain, fullname);
        // Unkept: dropping it from the register is the retraction.
        let below = format!("{prefix}/");
        self.published.retain(|topic, _| !topic.starts_with(&below));
        self.arrived.forget(&prefix);
        let emptied: Vec<String> = self
            .hosts
            .iter_mut()
            .filter_map(|(hostname, entry)| {
                entry.services.remove(&prefix);
                entry.services.is_empty().then(|| hostname.clone())
            })
            .collect();
        let mut gone = Vec::new();
        for hostname in emptied {
            if let Some(host) = self.hosts.remove(&hostname) {
                gone.push(dnssd_sighting(&hostname, &host, vendors));
                // A host that comes back starts its addresses again, so its
                // first id may be the hostname: that must not retire the MAC
                // document it is about to move back to.
                self.reported.remove(&hostname);
            }
        }
        Removed { prefix, gone }
    }
}

/// `{device_root}/{service_type}/{instance}` for one service.
pub fn service_prefix(ty_domain: &str, fullname: &str) -> String {
    let stype = sanitize_segment(strip_local_domain(ty_domain));
    let instance = sanitize_segment(strip_local_domain(fullname.trim_end_matches(ty_domain)));
    topics::service(&stype, &instance)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No lookups: the domain is tested without LIB.MAC_LOOKUP's worker.
    struct NoVendors;
    impl Vendors for NoVendors {
        fn mac_of_any(&self, _: &[String]) -> Option<String> {
            None
        }
        fn vendor_of_any(&self, _: &[String]) -> Option<String> {
            None
        }
    }

    /// A vendor table that knows one MAC behind one address.
    struct OneMac;
    impl Vendors for OneMac {
        fn mac_of_any(&self, a: &[String]) -> Option<String> {
            a.iter().any(|x| x == "fe80::1").then(|| "AA:BB:CC:00:11:22".to_string())
        }
        fn vendor_of_any(&self, a: &[String]) -> Option<String> {
            self.mac_of_any(a).map(|_| "Acme".to_string())
        }
    }

    fn service(ty: &str, name: &str, host: &str, addresses: &[&str]) -> Service {
        Service {
            ty_domain: ty.to_string(),
            fullname: format!("{name}.{ty}"),
            host: host.to_string(),
            addresses: addresses.iter().map(|a| a.to_string()).collect(),
            port: 631,
            txt: vec![("ty".into(), "Brother HL-L2405W series".into())],
        }
    }

    #[test]
    fn strips_the_trailing_local_domain() {
        assert_eq!(strip_local_domain("_osc._udp.local."), "_osc._udp");
        assert_eq!(strip_local_domain("_http._tcp.local."), "_http._tcp");
        assert_eq!(strip_local_domain("_osc._udp.local"), "_osc._udp");
    }

    #[test]
    fn leaves_a_bare_name_alone() {
        assert_eq!(strip_local_domain("Studio Desk"), "Studio Desk");
        assert_eq!(strip_local_domain(""), "");
    }

    /// `trim_end_matches` strips EVERY trailing repetition; a dot between them
    /// stops it. Recorded rather than fixed (no instance here is named `local`).
    #[test]
    fn repeated_trim_is_greedy_only_without_a_separator() {
        assert_eq!(strip_local_domain("Studio.local."), "Studio");
        assert_eq!(strip_local_domain("local.local."), "local");
        assert_eq!(strip_local_domain("locallocal."), "");
    }

    #[test]
    fn a_txt_record_publishes_as_an_object() {
        let doc = txt_document([("md".to_string(), "Chromecast".to_string()), ("id".to_string(), "abc123".to_string())].into_iter());
        let parsed: serde_json::Value = serde_json::from_str(&doc).unwrap();
        assert_eq!(parsed["md"], "Chromecast");
        assert_eq!(parsed["id"], "abc123");
    }

    #[test]
    fn an_empty_txt_record_is_an_empty_object() {
        assert_eq!(txt_document(std::iter::empty()), "{}");
    }

    #[test]
    fn a_value_carrying_the_old_separators_survives() {
        let doc = txt_document([("note".to_string(), r#"a | b = "c""#.to_string())].into_iter());
        let parsed: serde_json::Value = serde_json::from_str(&doc).unwrap();
        assert_eq!(parsed["note"], r#"a | b = "c""#);
    }

    /// The Living Room Apple TV's records, as the bench recorded them (2026-11-06): RAOP's
    /// `md` is its metadata types, not a model (ROAD-3567).
    #[test]
    fn each_service_s_model_key_is_its_own_and_raop_md_is_no_model() {
        // avahi-browse -rpt _raop._tcp, the bench's Living Room Apple TV, verbatim (key order kept)
        let raop = [("vv", "1"), ("ov", "26.6.1"), ("vs", "960.13.1"), ("vn", "65537"), ("tp", "UDP"), ("am", "AppleTV5,3"),
                    ("md", "0,1,2"), ("sf", "0x100244"), ("ft", "0x5A7FDFD5,0x3C175FDE"), ("et", "0,3,5"), ("da", "true"), ("cn", "0,1,2,3")];
        assert_eq!(txt_model("_raop._tcp.local.", raop), Some("AppleTV5,3".to_string()));
        assert_eq!(txt_model("_airplay._tcp.local.", [("features", "0x5A7FDFD5,0x3C175FDE"), ("model", "AppleTV5,3")]), Some("AppleTV5,3".to_string()));
        assert_eq!(txt_model("_companion-link._tcp.local.", [("rpVr", "195.2"), ("rpMd", "AppleTV5,3")]), Some("AppleTV5,3".to_string()));
        assert_eq!(txt_model("_sleep-proxy._udp.local.", [("md", "0,1,2")]), None, "a key no service documents is no model");
        // Whatever order the host's records resolve in, it reads one model.
        for first in ["_raop._tcp.local.", "_airplay._tcp.local."] {
            let mut host = DnssdHost::default();
            for ty in [first, "_raop._tcp.local.", "_airplay._tcp.local."] {
                if host.model.is_none() {
                    host.model = txt_model(ty, if ty.starts_with("_raop") { raop.to_vec() } else { vec![("model", "AppleTV5,3")] });
                }
            }
            assert_eq!(host.model.as_deref(), Some("AppleTV5,3"));
        }
    }

    #[test]
    fn the_model_is_the_txt_record_s_not_the_hostname() {
        let cast = "_googlecast._tcp.local.";
        assert_eq!(txt_model(cast, [("id", "0bb4"), ("md", "Google Nest Mini"), ("fn", "Garage")]), Some("Google Nest Mini".to_string()));
        assert_eq!(
            txt_model("_ipp._tcp.local.", [("ty", "Brother HL-L2405W series"), ("usb_MDL", "HL-L2405W")]),
            Some("Brother HL-L2405W series".to_string()),
            "most specific key first"
        );
        assert_eq!(txt_model(cast, [("id", "0bb4"), ("md", " ")]), None);

        let mut host = DnssdHost::default();
        host.service_types.insert("_googlecast._tcp.local".to_string());
        let hostname = "0bb426e5-069e-6ecc-0866-a8a9f387e649.local";
        assert_eq!(dnssd_sighting(hostname, &host, &NoVendors).model, "", "a name is not a model");
        host.model = Some("Google Nest Mini".to_string());
        let s = dnssd_sighting(hostname, &host, &NoVendors);
        assert_eq!(s.model, "Google Nest Mini");
        assert_eq!(s.device_id(), format!("dnssd:{hostname}"), "the id does not move with the model");
    }

    #[test]
    fn the_class_comes_from_the_service_types() {
        let set = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
        assert_eq!(dnssd_device_class(&set(&["_ipp._tcp"])), "Printer");
        assert_eq!(dnssd_device_class(&set(&["_googlecast._tcp"])), "Media Player");
        assert_eq!(dnssd_device_class(&set(&["_netaudio-arc._udp"])), "Audio Interface");
        assert_eq!(dnssd_device_class(&set(&["_ssh._tcp"])), "Workstation");
        assert_eq!(dnssd_device_class(&set(&["_whatever._tcp"])), "Network Host");
    }

    /// A resolution states every field under the service's prefix, in the
    /// key order, and a repeat of the same record is said again but is no news.
    #[test]
    fn a_resolution_states_every_field_and_a_repeat_is_not_news() {
        let mut p = Picture::new();
        let s = service("_ipp._tcp.local.", "Office", "printer.local.", &["44.44.44.20"]);
        let r = p.resolve(&s, &NoVendors, 100);
        assert_eq!(r.prefix, "APK.audio/System/Protocols/dnssd/Device/_ipp__tcp/Office");
        let keys: Vec<&str> = r.statements.iter().map(|(t, _)| t.rsplit('/').next().unwrap()).collect();
        assert_eq!(keys, topics::DEVICE_KEYS.to_vec());
        assert_eq!(r.news, topics::DEVICE_KEYS.len());
        let again = p.resolve(&s, &NoVendors, 200);
        assert_eq!(again.statements.len(), topics::DEVICE_KEYS.len(), "unkept: said in full every time");
        assert_eq!(again.news, 0, "online_since is the arrival stamp, not now");
        let since = &again.statements.iter().find(|(t, _)| t.ends_with("/online_since")).unwrap().1;
        assert_eq!(since, "100");
        assert_eq!(r.sighting.as_ref().unwrap().model, "Brother HL-L2405W series");
    }

    /// Two services on one box are one host; the host is gone only with its
    /// last service, and the register forgets the removed service's fields.
    #[test]
    fn a_host_leaves_with_its_last_service() {
        let mut p = Picture::new();
        let ipp = service("_ipp._tcp.local.", "Office", "printer.local.", &["44.44.44.20"]);
        let http = service("_http._tcp.local.", "Office", "printer.local.", &["44.44.44.20"]);
        p.resolve(&ipp, &NoVendors, 1);
        p.resolve(&http, &NoVendors, 1);
        assert_eq!(p.published.len(), 2 * topics::DEVICE_KEYS.len());
        let first = p.remove(&ipp.ty_domain, &ipp.fullname, &NoVendors);
        assert!(first.gone.is_empty(), "still offering _http");
        assert_eq!(p.published.len(), topics::DEVICE_KEYS.len());
        let last = p.remove(&http.ty_domain, &http.fullname, &NoVendors);
        assert_eq!(last.gone.len(), 1);
        assert_eq!(last.gone[0].device_id(), "dnssd:printer.local");
        assert!(p.published.is_empty());
    }

    /// The id moves hostname → MAC once an address yields one, and the old id
    /// is handed back to retire.
    #[test]
    fn the_id_moves_to_the_mac_once_and_retires_the_hostname() {
        let mut p = Picture::new();
        let v4 = service("_ipp._tcp.local.", "Office", "printer.local.", &["44.44.44.20"]);
        let r = p.resolve(&v4, &OneMac, 1);
        assert_eq!(r.retire, None);
        let hostname_id = r.sighting.unwrap().device_id();
        let v6 = service("_http._tcp.local.", "Office", "printer.local.", &["fe80::1"]);
        let r = p.resolve(&v6, &OneMac, 2);
        assert_eq!(r.retire.as_deref(), Some(hostname_id.as_str()));
        assert_ne!(r.sighting.unwrap().device_id(), hostname_id);
        assert_eq!(p.resolve(&v4, &OneMac, 3).retire, None, "addresses accumulate: it moves once");
    }
}
