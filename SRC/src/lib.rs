// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! apkaudio-dnssd — DNS-SD / mDNS (Bonjour, Zeroconf) discovery agent.
//!
//! Was a 25-line stub; now browses the network for real. Strategy: browse
//! the meta-service `_services._dns-sd._udp.local.` to enumerate every
//! advertised service TYPE, then browse each type and publish one topic per
//! attribute of every resolved instance — QoS 0, NOT retained (`say`):
//!
//!   APK.audio/System/Protocols/dnssd/Device/{service_type}/{instance}/{key}
//!
//! (the same v40 field-per-topic shape the Discovered-tab builder sweeps —
//! Phase 4's Device Registry replaces this with one DeviceRecord document,
//! see contracts D1). Browsing is continuous: a resolved service is published
//! at once and every field is restated every `RESTATE` (120 s) from values in
//! hand; a vanished service is dropped from that register and so stops being
//! said. There is no empty-payload delete, because nothing was stored to
//! delete — the broker holds none of this tree, and a subscriber learns it
//! from the next resolution or restate. LOOSE-dnssd-3-17.

use mdns_sd::{ServiceDaemon, ServiceEvent};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Duration;
use apkaudio_contracts::agent_state::AgentReport;
use apkaudio_contracts::device_publish::Sighting;
use apkaudio_contracts::device_record::DeviceRecordStatus;
use apkaudio_contracts::presence;
use apkaudio_contracts::topics::{self, sanitize_segment, TopicError};

/// One machine on the network, as every service it advertises adds up to it.
///
/// The join key is the hostname, for the reason in `run_browse_agent`: a
/// device is a box, and a service is one thing the box is offering.
#[derive(Default, Clone)]
struct DnssdHost {
    /// Service types seen on this host — `_ipp._tcp`, `_ssh._tcp`. This is the
    /// only description DNS-SD gives, so it is what `deviceClass` is built
    /// from.
    service_types: BTreeSet<String>,
    addresses: BTreeSet<String>,
    /// Prefixes of the per-service topics this host owns, so a
    /// removal can tell whether the host has any services left.
    services: BTreeSet<String>,
    /// The model a TXT record states (`md=Google Nest Mini`, `ty=Brother
    /// HL-L2405W series`), when one does — see [`txt_model`]. `None` is the
    /// honest answer for most hosts: DNS-SD does not otherwise say.
    model: Option<String>,
}

/// TXT keys that state a MODEL, most specific first. Wire keys of the
/// service records, not a device list: `md` is Google Cast's model, `model`
/// AirPlay/`_device-info`'s, `ty` and `usb_MDL` the printer ones (RFC 6763 §12,
/// the IPP Everywhere TXT keys).
const TXT_MODEL_KEYS: [&str; 4] = ["md", "model", "ty", "usb_MDL"];

/// The model a TXT record states, or `None`.
///
/// NOT THE HOSTNAME. The sighting used to carry the hostname as its model, so
/// every Cast device read `model = 0bb426e5-….local` — a name, not what it
/// is — and the launcher filed it under that. Nothing is better than that.
fn txt_model<'a>(props: impl IntoIterator<Item = (&'a str, &'a str)>) -> Option<String> {
    let props: Vec<(&str, &str)> = props.into_iter().collect();
    TXT_MODEL_KEYS.iter().find_map(|want| {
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
/// unrecognised stays "Network Host" rather than being promoted to a guess —
/// a DNS-SD responder is not evidence of what a box is FOR.
fn dnssd_device_class(service_types: &BTreeSet<String>) -> String {
    let has = |needle: &str| service_types.iter().any(|t| t.contains(needle));
    if has("_ipp") || has("_printer") || has("_pdl-datastream") {
        "Printer".to_string()
    } else if has("_airplay") || has("_raop") {
        "Media Player".to_string()
    } else if has("_googlecast") {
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
/// topic level. The domain is constant across every record published here, so
/// it carries no information and only lengthens the topic.
///
/// This used to be folded into the crate-local `seg()` — a "sanitiser" that
/// silently also did domain surgery. Split out and named for what it does.
fn strip_local_domain(raw: &str) -> &str {
    raw.trim_end_matches('.').trim_end_matches("local").trim_end_matches('.')
}

/// The protocol token this plugin answers to on the bus.
const PROTO: &str = "dnssd";

/// `APK.audio/System/Protocols/dnssd/Device` — the root every resolved
/// service is published under (`{root}/{service_type}/{instance}/{key}`).
///
/// **Derived, never typed** (RP-07, LOOSE-sdk-plugin-dnssd):
/// `apkaudio_contracts::topics::protocols` owns the
/// `System/Protocols/{proto}/{...path}` shape. The resolve and the remove
/// paths used to spell it out by hand, twice, which is two chances for a
/// rename of the tree to leave a removal unable to find what the resolve
/// published. Both now take their prefix from here. Both segments are
/// literals of this crate, so the contract's refusal is unreachable.
fn device_root() -> String {
    topics::protocols(PROTO, &["Device"])
        .expect("`dnssd` and `Device` are plain segments the contract cannot refuse")
}

const META_QUERY: &str = "_services._dns-sd._udp.local.";

/// Attribute keys per resolved instance (unretained, restated). Order here is the UI column
/// order.
///
/// `vendor` follows `addresses` because that is where it comes from. DNS-SD
/// advertises no hardware address at all — but a host that built its IPv6
/// address by SLAAC embedded its MAC in the low 64 bits, so the OUI is sitting
/// in the `addresses` column already, one bit-flip away from a manufacturer.
/// See `apkaudio_maclookup::Oui::from_ipv6`.
///
/// It stays blank for a device using RFC 4941 privacy addressing, where the
/// interface ID really is random. Apple hosts do; naming one anyway would mean
/// reading a vendor out of noise.
const DEVICE_KEYS: [&str; 11] = [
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


/// How often the whole known picture is restated.
///
/// Nothing this agent publishes is kept, so this is not a refresh of a stored
/// value — between mDNS events it is the only reason anything is on the bus.
///
/// TWO MINUTES, NOT THIRTY SECONDS (PLAN-3386.01). At 30 s the picture was 624
/// topics twice a minute — 45 % of the whole live bus with nothing changed —
/// and every wide subscriber paid for each one. 120 s is still well inside the
/// five minutes after which nothing unverified is trusted, and an mDNS event is
/// still published the moment it arrives.
const RESTATE: std::time::Duration = std::time::Duration::from_secs(120);

/// How often the agent's own state (`AgentReport`) is restated: the small
/// liveness line, kept on its old cadence while the big picture slows down.
const STATE_RESTATE: std::time::Duration = std::time::Duration::from_secs(30);

/// Which restates are due. The loop wakes on mDNS events and on
/// [`STATE_RESTATE`]; this says, for one wake, whether the picture, the state
/// line, or both are owed.
struct RestateClock {
    picture: std::time::Instant,
    state: std::time::Instant,
}

impl RestateClock {
    fn new(now: std::time::Instant) -> Self {
        RestateClock { picture: now, state: now }
    }

    /// `(picture, state)`: which to restate now. Each one's clock restarts
    /// only when it is owed.
    fn due(&mut self, now: std::time::Instant) -> (bool, bool) {
        let picture = now.duration_since(self.picture) >= RESTATE;
        let state = now.duration_since(self.state) >= STATE_RESTATE;
        if picture {
            self.picture = now;
        }
        if state {
            self.state = now;
        }
        (picture, state)
    }
}

/// Every publish this agent makes: at most once, never retained, never stored.
///
/// The one combination MQTT offers that the broker neither stores on the topic,
/// nor queues for an absent subscriber, nor writes to its persistence file.
/// DNS-SD is the chattiest tree here — every service any box on the LAN
/// advertises — and retaining it made the broker the permanent archive of
/// everything that ever briefly appeared on the network.
fn say(mqtt_client: &rumqttc::Client, topic: impl Into<String>, payload: impl Into<Vec<u8>>) {
    let _ = mqtt_client.publish(topic.into(), rumqttc::QoS::AtMostOnce, false, payload.into());
}

/// Delete whatever an older agent kept on `topic`.
///
/// A zero-length retained payload is MQTT's delete: the broker stores nothing,
/// it drops what it had. This is the only other publish here, and it exists
/// because an unretained statement cannot overwrite a retained one — an older
/// agent's kept `Agent/interface` (or `state`, `detail`) would otherwise keep
/// answering every fresh subscriber beside this agent's unkept restates.
fn forget(mqtt_client: &rumqttc::Client, topic: impl Into<String>) {
    let _ = mqtt_client.publish(topic.into(), rumqttc::QoS::AtMostOnce, true, Vec::<u8>::new());
}

/// Say every known field again, from values already in hand.
fn restate(mqtt_client: &rumqttc::Client, published: &HashMap<String, String>) {
    for (topic, value) in published {
        say(mqtt_client, topic.clone(), value.clone().into_bytes());
    }
}

/// Say on the bus whether this agent can see the network.
///
/// The orchestrator marks a protocol `online` from the presence of its
/// `config.ini`, which cannot know whether the mDNS daemon actually came up.
/// Topics and vocabulary are `agent_state`'s; the retain flag is not honoured,
/// because unkept a one-shot startup publish is heard by whoever happened to be
/// subscribed in that instant and by nobody else ever. The entries are returned
/// so the caller can restate them on the timer.
fn publications_of(account: Result<AgentReport, TopicError>) -> Vec<(String, Vec<u8>)> {
    match account.and_then(|a| a.publications()) {
        Ok(entries) => entries
            .into_iter()
            .map(|(topic, payload, _retain)| (topic, payload))
            .collect(),
        Err(e) => {
            eprintln!("⚠️  [DNSSD] agent state not published: {e}");
            Vec::new()
        }
    }
}

fn report(mqtt_client: &rumqttc::Client, account: Result<AgentReport, TopicError>) {
    first_state(mqtt_client, &publications_of(account));
}

/// The agent's first account of itself: clear anything an older agent kept on
/// these leaves, then say the account unkept. Only the first time — after that
/// nothing here is kept, so there is nothing left to clear.
fn first_state(mqtt_client: &rumqttc::Client, entries: &[(String, Vec<u8>)]) {
    for (topic, _) in entries {
        forget(mqtt_client, topic.clone());
    }
    restate_state(mqtt_client, entries);
}

/// Say the agent's state again — an unkept statement has a shelf life of one
/// restate interval.
fn restate_state(mqtt_client: &rumqttc::Client, entries: &[(String, Vec<u8>)]) {
    for (topic, payload) in entries {
        say(mqtt_client, topic.clone(), payload.clone());
    }
}

/// Blocking browse loop — run on a dedicated thread. Publishes discovery
/// topics (unretained, restated every `RESTATE`) as services resolve, and
/// stops restating a service once it vanishes.
pub fn run_browse_agent(mqtt_host: &str, mqtt_port: u16) {
    let mut mqttoptions = rumqttc::MqttOptions::new("apkaudio-dnssd", mqtt_host, mqtt_port);
    mqttoptions.set_keep_alive(Duration::from_secs(30));
    if let Some((username, password)) = apkaudio_contracts::broker_auth::credentials() {
        mqttoptions.set_credentials(username, password);
    }
    let (mqtt_client, mut connection) = rumqttc::Client::new(mqttoptions, 64);
    std::thread::spawn(move || {
        apkaudio_contracts::broker_backoff::drain(
            "dnssd",
            connection.iter(),
            |e| matches!(e, rumqttc::ConnectionError::ConnectionRefused(_)),
            |_| {},
        );
    });

    // One cache and one worker thread for the life of the agent. This tab is
    // the widest by far — 50-odd instances across a dozen service types — and
    // most of them are the same handful of hosts announcing several services,
    // so the OUI cache collapses it to a few requests.
    let vendors = apkaudio_maclookup::MacVendors::start();

    let daemon = match ServiceDaemon::new() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("🛑 [DNSSD] cannot start mDNS daemon: {e}");
            report(&mqtt_client, AgentReport::unavailable("dnssd", &format!("mDNS daemon would not start: {e}")));
            return;
        }
    };

    let meta = match daemon.browse(META_QUERY) {
        Ok(rx) => rx,
        Err(e) => {
            eprintln!("🛑 [DNSSD] meta-browse failed: {e}");
            report(&mqtt_client, AgentReport::unavailable("dnssd", &format!("meta-browse {META_QUERY} refused: {e}")));
            return;
        }
    };

    println!("🔎 [DNSSD] Browsing {META_QUERY} for service types...");
    // The third publisher of `Agent/state`, and the first that needs no
    // capability to say `listening`. Twenty-three crates live here and two
    // could speak; both of those wanted a privilege this bench is refused, so
    // a status display had nothing live to be designed against. This one does.
    //
    // No interface is named: `mdns_sd` browses every interface it can join and
    // does not report which, so claiming one would be a guess. The empty leaf
    // says so. Sent unretained it could not overwrite a retained interface a
    // previous agent left there, so `first_state` deletes those first (a
    // retained empty payload) and then says the account unkept.
    // Kept in hand, not just sent: unretained, this account is true for one
    // restate interval at a time and has to be said again for as long as it holds.
    let state_publications =
        publications_of(AgentReport::listening("dnssd", &format!("browsing {META_QUERY}")));
    first_state(&mqtt_client, &state_publications);
    let (found_tx, found_rx) = std::sync::mpsc::channel::<ServiceEvent>();

    // Meta-query listener: every advertised service type spawns a per-type
    // browse whose events funnel into the single publisher channel below.
    {
        let daemon = daemon.clone();
        let found_tx = found_tx.clone();
        std::thread::spawn(move || {
            let mut browsing: HashSet<String> = HashSet::new();
            while let Ok(event) = meta.recv() {
                if let ServiceEvent::ServiceFound(_, fullname) = event {
                    if browsing.insert(fullname.clone()) {
                        println!("   🔎 [DNSSD] service type discovered: {fullname}");
                        if let Ok(rx) = daemon.browse(&fullname) {
                            let tx = found_tx.clone();
                            std::thread::spawn(move || {
                                while let Ok(ev) = rx.recv() {
                                    let _ = tx.send(ev);
                                }
                            });
                        }
                    }
                }
            }
        });
    }

    // Publisher: resolved instances become attribute topics that are NOT KEPT.
    //
    // mDNS re-announces continuously, so the SAME service resolves again every
    // few seconds for as long as it is on the network. Printing a line each
    // time is what made discovery look like a scan running on a loop nobody
    // asked for — 54 services on this network, forever — so the LOG is still
    // deduped and says only what is news.
    //
    // The TOPICS are not deduped any more, and must not be. Deduping a write
    // is free while the broker is holding the last copy of it; unkept, a
    // skipped write is a value no subscriber connecting later can ever see.
    // This map is therefore the restate register rather than a filter: what
    // the last resolution produced, said again on the timer.
    let mut published: HashMap<String, String> = HashMap::new();
    // Built once: both the resolve and the remove arm derive their prefix from it.
    let device_root = device_root();
    // `last_online` used to be the exception to that rule — a timestamp is
    // never equal to the last one, so it could not dedupe, and the Discovered
    // table read a row's colour off its age. It was beaten on a 60s timer to
    // keep the cost down, which is a message per device per minute forever to
    // restate a fact nothing had contradicted.
    //
    // It is now `-1` while the service resolves and the table reads presence
    // directly, so the field dedupes like every other one and there is no beat
    // to keep. `online_since` is the arrival stamp, written once per spell:
    // `ServiceRemoved` forgets it below, so a service that comes back comes
    // back with a new one rather than resuming the old spell.
    let mut arrived = presence::Presence::new();

    // The DeviceRecord side, and it is joined BY HOST rather than by service.
    //
    // This agent browses services, and one machine advertises eight of them —
    // `_http`, `_ssh`, `_workstation`, `_device-info` and whatever else it is
    // running. A record per service would put eight rows in a plant
    // controller's device list for one Mac, which is the duplicate-row defect
    // the Apple hunter already has a paragraph about, at eight times the
    // scale. So the attribute topics above stay per service, because
    // that is what the Discovered table draws; the document below is per host,
    // because that is what a device is — active since or inactive since, through
    // `apk_plugin_runner::presence` (PLAN-3318.01).
    let mut hosts: HashMap<String, DnssdHost> = HashMap::new();
    // `{hostname: the id presence was last told}`, so a move to the MAC can
    // retire the id it moved from.
    let mut reported: HashMap<String, String> = HashMap::new();

    // The restate clock. mDNS hands this loop an event when a record is
    // learned, not on a schedule; unkept, publishing nothing between events
    // means being invisible rather than being unchanged.
    let mut clock = RestateClock::new(std::time::Instant::now());

    loop {
        // Ticks the runner's watchdog: the wait is bounded by STATE_RESTATE,
        // so an idle LAN still comes round; a loop that stops coming round is a stall.
        apk_plugin_runner::tick();
        let event = match found_rx.recv_timeout(STATE_RESTATE) {
            Ok(event) => Some(event),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        };

        // Checked on the event path too, so a LAN chatty enough to keep
        // `recv_timeout` from ever expiring still restates on schedule.
        let (picture, state) = clock.due(std::time::Instant::now());
        if picture {
            restate(&mqtt_client, &published);
        }
        if state {
            restate_state(&mqtt_client, &state_publications);
        }

        let Some(event) = event else { continue };

        match event {
            ServiceEvent::ServiceResolved(info) => {
                let stype = sanitize_segment(strip_local_domain(&info.ty_domain));
                let instance = sanitize_segment(strip_local_domain(info.fullname.trim_end_matches(&info.ty_domain)));
                let prefix = format!("{device_root}/{stype}/{instance}");

                let mut addresses: Vec<String> =
                    info.addresses.iter().map(|a| a.to_string()).collect();
                addresses.sort();
                let txt = txt_document(
                    info.txt_properties
                        .iter()
                        .map(|p| (p.key().to_string(), p.val_str().to_string())),
                );
                let now_secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);

                let values = [
                    info.ty_domain.trim_end_matches('.').to_string(),
                    info.fullname.clone(),
                    info.host.trim_end_matches('.').to_string(),
                    addresses.join(", "),
                    // Non-blocking, like every other caller: unknown on the
                    // first sighting of a manufacturer, named once the worker
                    // has been round. mDNS re-announces, so it lands on its own.
                    vendors
                        .mac_of_any(addresses.iter().map(String::as_str))
                        .map(|m| m.to_string())
                        .unwrap_or_else(|| "-".to_string()),
                    vendors
                        .vendor_of_any(addresses.iter().map(String::as_str))
                        .unwrap_or_else(|| "-".to_string()),
                    info.port.to_string(),
                    txt,
                    "identified".to_string(),
                    presence::ONLINE_NOW.to_string(),
                    arrived.since(&prefix, now_secs).to_string(),
                ];
                // EVERY field, EVERY resolution — and again on the restate
                // timer. The dedupe that used to live here was free only while
                // the broker held the last copy; unkept, a skipped write is a
                // value no later subscriber can ever see. `wrote` now counts
                // what is NEWS, which is a question about the log line only.
                let mut wrote = 0usize;
                for (key, value) in DEVICE_KEYS.iter().zip(values) {
                    let topic = format!("{prefix}/{key}");
                    if published.get(&topic).is_none_or(|p| *p != value) {
                        wrote += 1;
                    }
                    published.insert(topic.clone(), value.clone());
                    say(&mqtt_client, topic, value.into_bytes());
                }
                // Fold this service into what is known about its HOST, and
                // publish the host as one document. See `hosts` above.
                let hostname = info.host.trim_end_matches('.').to_string();
                if !hostname.is_empty() {
                    let entry = hosts.entry(hostname.clone()).or_default();
                    entry
                        .service_types
                        .insert(info.ty_domain.trim_end_matches('.').to_string());
                    entry.addresses.extend(addresses.iter().cloned());
                    entry.services.insert(prefix.clone());
                    if entry.model.is_none() {
                        entry.model = txt_model(
                            info.txt_properties.iter().map(|p| (p.key(), p.val_str())),
                        );
                    }
                    let host_view = entry.clone();

                    let sighting = dnssd_sighting(&hostname, &host_view, &vendors);
                    // The link is per SERVICE row, to the one HOST document —
                    // the Discovered table draws services, presence is per host.
                    apk_plugin_runner::presence::seen(&sighting, Some(&prefix));
                    // One host, one document. The id moves from the hostname to
                    // the MAC when an address that yields one arrives — measured
                    // 2026-09-17, a Cast group said under both a millisecond
                    // apart — and the id it moved from is retired rather than
                    // left online for ever. The addresses only accumulate, so it
                    // moves once, not back and forth.
                    let id = sighting.device_id();
                    if let Some(old) = reported.insert(hostname.clone(), id.clone()) {
                        if old != id {
                            apk_plugin_runner::presence::retire(&old, &sighting);
                        }
                    }
                }

                // Announced only when it is news. A service saying the same
                // thing again is not an event worth a line.
                if wrote > 0 {
                    println!(
                        "   ✅ [DNSSD] resolved {} @ {}:{}",
                        info.fullname, info.host, info.port
                    );
                }
            }
            ServiceEvent::ServiceRemoved(stype, fullname) => {
                // Nothing to delete — nothing was retained. Dropping the
                // service from the restate register is the retraction: it is
                // never said again, so it leaves no ghost in the Discovered tab.
                let s = sanitize_segment(strip_local_domain(&stype));
                let instance = sanitize_segment(strip_local_domain(fullname.trim_end_matches(&stype)));
                let prefix = format!("{device_root}/{s}/{instance}");
                println!("   👋 [DNSSD] removed {fullname}");
                // Forget it, so a service that comes back is published in full
                // rather than mistaken for unchanged.
                published.retain(|topic, _| !topic.starts_with(&prefix));
                arrived.forget(&prefix);
                // The row's link to its host's presence goes with the row.
                apk_plugin_runner::presence::unlink(&prefix);
                // A host goes inactive only when its LAST service goes. One
                // machine dropping `_ssh` while still answering `_ipp` has not
                // left the network, and saying it gone there would take a live
                // printer out of the registry because it stopped offering a
                // shell.
                let emptied: Vec<String> = hosts
                    .iter_mut()
                    .filter_map(|(hostname, entry)| {
                        entry.services.remove(&prefix);
                        entry.services.is_empty().then(|| hostname.clone())
                    })
                    .collect();
                for hostname in emptied {
                    if let Some(gone) = hosts.remove(&hostname) {
                        let sighting = dnssd_sighting(&hostname, &gone, &vendors);
                        apk_plugin_runner::presence::gone(&sighting.device_id());
                        // A host that comes back starts its addresses again, so
                        // its first id may be the hostname: that must not retire
                        // the MAC document it is about to move back to.
                        reported.remove(&hostname);
                    }
                }
                // No topics to clear: unkept, a service leaves the bus by
                // dropping out of `published` and so out of the next restate.
                published.retain(|topic, _| !topic.starts_with(&prefix));
            }
            _ => {}
        }
    }
}

/// The `txt` topic's payload: a TXT record as a JSON object, one key per property.
///
/// A DNS-SD TXT record IS a key/value bag, and this used to publish it as
/// `k=v | k=v | k=v` -- a shape a human can read and nothing can index. The
/// console field bound to this topic was a `_TextInput` because a pipe-joined
/// string is all a text box can be given; with a document here it can be a
/// `_DataJsonTree`, which is the widget this shape has always wanted.
/// PLAN-946.02.
///
/// An empty record is `{}` and not `"-"`: the absence of properties is a fact
/// the tree can draw, whereas a dash is a sentinel every reader has to know
/// about. Duplicate keys are legal in a TXT record and illegal in a JSON
/// object -- the last one published wins, which is the same thing the pipe-join
/// did to a reader scanning left to right.
fn txt_document(properties: impl Iterator<Item = (String, String)>) -> String {
    let map: serde_json::Map<String, serde_json::Value> = properties
        .map(|(key, value)| (key, serde_json::Value::String(value)))
        .collect();
    serde_json::Value::Object(map).to_string()
}

#[cfg(test)]
mod tests {
    /// The device root is the contract's `protocols` shape, and a service
    /// prefix under it parses back as the dnssd protocol tree (RP-07).
    #[test]
    fn the_device_root_is_the_contract_protocols_root() {
        assert_eq!(super::device_root(), "APK.audio/System/Protocols/dnssd/Device");
        assert_eq!(
            super::device_root(),
            apkaudio_contracts::topics::protocols("dnssd", &["Device"]).unwrap()
        );
    }

    /// A steady known set restates its whole picture once per RESTATE and no
    /// more, while the state line keeps its 30 s beat (PLAN-3386.01).
    #[test]
    fn a_steady_picture_is_restated_once_a_window_and_the_state_line_every_beat() {
        let start = std::time::Instant::now();
        let mut clock = super::RestateClock::new(start);
        let (mut pictures, mut states) = (0, 0);
        // Ten minutes of wakes, one every STATE_RESTATE, as the loop makes them.
        let mut t = start;
        for _ in 0..20 {
            t += super::STATE_RESTATE;
            let (picture, state) = clock.due(t);
            pictures += picture as u32;
            states += state as u32;
        }
        assert_eq!(pictures, 5, "600 s / 120 s");
        assert_eq!(states, 20, "600 s / 30 s");
        // Inside the five-minute trust window, with room for a missed beat.
        assert!(super::RESTATE * 2 <= std::time::Duration::from_secs(300));
    }

    use super::{dnssd_sighting, strip_local_domain, txt_document, txt_model, DnssdHost};

    /// The unkept policy, enforced rather than merely documented.
    ///
    /// Every publish in this agent goes through `say`, the single place the QoS
    /// and retain flags are chosen. Most other agents in this tree publish
    /// retained at QoS 1, so reaching for the client directly is the natural
    /// thing for a later edit to do — and one such call would put a DNS-SD
    /// service record back into the broker's store, where it keeps answering
    /// after the thing it describes has left the network. This is the chattiest
    /// tree here, so it is also where that mistake costs most.
    ///
    /// The needles are assembled at runtime: spelled out literally they would
    /// appear in this test and match themselves.
    #[test]
    fn nothing_this_agent_publishes_is_kept() {
        let source = include_str!("lib.rs");
        let call = format!(".{}(", "publish");
        assert_eq!(
            source.matches(&call).count(),
            2,
            "every publish must go through say() or forget(); found a direct client call"
        );

        let unkept = format!("QoS::At{}Once, false", "Most");
        assert!(source.contains(&unkept), "say() must publish QoS 0, not retained");
        // forget() is retained only to delete: its payload must be empty, or
        // it would store the very thing this agent refuses to keep.
        let delete = format!("QoS::At{}Once, true, Vec::<u8>::new()", "Most");
        assert!(source.contains(&delete), "forget() must publish an empty retained payload");
        assert_eq!(source.matches(&format!("At{}Once, true", "Most")).count(), 1,
            "the only retained publish is forget()'s empty delete");

        for kept in [format!("At{}Once", "Least"), format!("Exactly{}", "Once")] {
            assert!(
                !source.contains(&kept),
                "{kept} would queue this agent's messages for absent subscribers"
            );
        }
    }

    /// The shape every record published here actually arrives in.
    #[test]
    fn strips_the_trailing_local_domain() {
        assert_eq!(strip_local_domain("_osc._udp.local."), "_osc._udp");
        assert_eq!(strip_local_domain("_http._tcp.local."), "_http._tcp");
        // mdns-sd hands back both spellings depending on the record.
        assert_eq!(strip_local_domain("_osc._udp.local"), "_osc._udp");
    }

    /// A name that has no domain on it is returned whole -- the browse loop
    /// calls this on instance names as well as service types.
    #[test]
    fn leaves_a_bare_name_alone() {
        assert_eq!(strip_local_domain("Studio Desk"), "Studio Desk");
        assert_eq!(strip_local_domain(""), "");
    }

    /// `trim_end_matches` strips EVERY trailing repetition, not one. A dot
    /// between them stops it -- `local.local.` keeps one `local`, because after
    /// the first is taken the remainder ends in `.` and no longer matches. With
    /// no separator it runs to the end and takes them all.
    ///
    /// Recorded rather than fixed: no instance on this bench is named `local`,
    /// and the result is sanitised into a topic level downstream either way.
    /// It is here so the next reader finds the edge documented rather than
    /// discovering it from a blank topic level.
    #[test]
    fn repeated_trim_is_greedy_only_without_a_separator() {
        assert_eq!(strip_local_domain("Studio.local."), "Studio");
        assert_eq!(strip_local_domain("local.local."), "local");
        assert_eq!(strip_local_domain("locallocal."), "");
    }

    /// The payload is a document, so a reader indexes it instead of splitting
    /// it on a separator that a TXT value is free to contain.
    #[test]
    fn a_txt_record_publishes_as_an_object() {
        let doc = txt_document(
            [
                ("md".to_string(), "Chromecast".to_string()),
                ("id".to_string(), "abc123".to_string()),
            ]
            .into_iter(),
        );
        let parsed: serde_json::Value = serde_json::from_str(&doc).unwrap();
        assert_eq!(parsed["md"], "Chromecast");
        assert_eq!(parsed["id"], "abc123");
    }

    /// The model is what a TXT record states, never the hostname.
    #[test]
    fn the_model_is_the_txt_record_s_not_the_hostname() {
        assert_eq!(txt_model([("id", "0bb4"), ("md", "Google Nest Mini"), ("fn", "Garage")]),
                   Some("Google Nest Mini".to_string()));
        assert_eq!(txt_model([("ty", "Brother HL-L2405W series"), ("usb_MDL", "HL-L2405W")]),
                   Some("Brother HL-L2405W series".to_string()), "most specific key first");
        assert_eq!(txt_model([("id", "0bb4"), ("md", " ")]), None);

        let vendors = apkaudio_maclookup::MacVendors::start_with_cache(None);
        let mut host = DnssdHost::default();
        host.service_types.insert("_googlecast._tcp.local".to_string());
        let hostname = "0bb426e5-069e-6ecc-0866-a8a9f387e649.local";
        assert_eq!(dnssd_sighting(hostname, &host, &vendors).model, "", "a name is not a model");
        host.model = Some("Google Nest Mini".to_string());
        let s = dnssd_sighting(hostname, &host, &vendors);
        assert_eq!(s.model, "Google Nest Mini");
        assert_eq!(s.device_id(), format!("dnssd:{hostname}"), "the id does not move with the model");
    }

    /// `{}` rather than `"-"`: an empty record is a drawable fact, not a
    /// sentinel every reader has to be told about.
    #[test]
    fn an_empty_txt_record_is_an_empty_object() {
        assert_eq!(txt_document(std::iter::empty()), "{}");
    }

    /// The old `k=v | k=v` join could not survive a value carrying a pipe, an
    /// `=` or a quote. This is why the shape changed, so it is asserted.
    #[test]
    fn a_value_carrying_the_old_separators_survives() {
        let doc = txt_document(
            [("note".to_string(), r#"a | b = "c""#.to_string())].into_iter(),
        );
        let parsed: serde_json::Value = serde_json::from_str(&doc).unwrap();
        assert_eq!(parsed["note"], r#"a | b = "c""#);
    }
}

/// One host, as a presence sighting.
///
/// IDENTITY IS THE MAC, THEN THE HOSTNAME. Not the address: DNS-SD hosts move
/// between addresses and this agent sees both families for the same box, so an
/// address-keyed id would split one machine in two. The addresses still reach
/// the document through `notes`, which is where a reader looks for where the
/// thing actually is rather than what it is.
fn dnssd_sighting(
    hostname: &str,
    host: &DnssdHost,
    vendors: &apkaudio_maclookup::MacVendors,
) -> Sighting {
    let addresses: Vec<String> = host.addresses.iter().cloned().collect();
    let mut sighting = Sighting::new("dnssd", hostname)
        .class(&dnssd_device_class(&host.service_types))
        .made_by(
            &vendors
                .vendor_of_any(addresses.iter().map(String::as_str))
                .unwrap_or_else(|| "-".to_string()),
            host.model.as_deref().unwrap_or_default(),
        )
        .status(DeviceRecordStatus::Identified);
    if let Some(mac) = vendors.mac_of_any(addresses.iter().map(String::as_str)) {
        sighting = sighting.serial(&mac.to_string());
    }
    // The service list is the only real description DNS-SD offers, and it is
    // the evidence behind `deviceClass`. Carried so a reader can disagree with
    // the classification above rather than having to trust it.
    if !host.service_types.is_empty() {
        sighting = sighting.raw_idn(
            &host.service_types.iter().cloned().collect::<Vec<_>>().join(" "),
        );
    }
    if !addresses.is_empty() {
        sighting = sighting.notes(&format!("reachable at {}", addresses.join(", ")));
    }
    sighting
}

/// This crate's own self test — what it can prove about itself with nothing
/// plugged in. Reached from the bus through `outgoing/selftest_run`; see
/// `apkaudio_contracts::self_test` for the two inputs and the withdrawal the
/// first of them performs. PLAN-459.01.
pub mod self_test;
