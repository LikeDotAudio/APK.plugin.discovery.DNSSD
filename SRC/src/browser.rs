// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! The mDNS adapter — the ONLY file in this crate that names `mdns_sd`.
//!
//! Owns: the daemon, the meta-query browse of `_services._dns-sd._udp.local.`,
//! one browse per advertised service type, and the translation of the
//! library's `ServiceEvent` into this crate's plain [`Event`]. Must not: build
//! a topic, decide what a host is, or touch the bus — that is
//! [`crate::domain`] and [`crate::topics`], which are tested without a daemon.

use mdns_sd::{ServiceDaemon, ServiceEvent};
use std::collections::HashSet;
use std::sync::mpsc::{channel, Receiver};

/// The meta-query: every advertised service TYPE answers it.
pub const META_QUERY: &str = "_services._dns-sd._udp.local.";

/// One resolved service instance, in plain values — what the library said,
/// with nothing interpreted yet.
#[derive(Debug, Clone, PartialEq)]
pub struct Service {
    /// `_ipp._tcp.local.` — the service type with its domain, as advertised.
    pub ty_domain: String,
    /// `Office Printer._ipp._tcp.local.`
    pub fullname: String,
    /// `printer.local.`
    pub host: String,
    /// Every address it resolved to, sorted.
    pub addresses: Vec<String>,
    pub port: u16,
    /// The TXT record's properties, in record order (duplicates kept).
    pub txt: Vec<(String, String)>,
}

/// What the browse hands the agent.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Resolved(Service),
    Removed { ty_domain: String, fullname: String },
}

/// Start the daemon and the meta browse. `Err` is the reason, worded for the
/// agent's `unavailable` report.
pub fn start() -> Result<Receiver<Event>, String> {
    let daemon = ServiceDaemon::new().map_err(|e| format!("mDNS daemon would not start: {e}"))?;
    let meta = daemon.browse(META_QUERY).map_err(|e| format!("meta-browse {META_QUERY} refused: {e}"))?;
    let (tx, rx) = channel::<Event>();

    // Meta-query listener: every advertised service type spawns a per-type
    // browse whose events funnel, translated, into the one channel.
    std::thread::spawn(move || {
        let mut browsing: HashSet<String> = HashSet::new();
        while let Ok(event) = meta.recv() {
            from_the_wire(&event);
            if let ServiceEvent::ServiceFound(_, fullname) = event {
                if browsing.insert(fullname.clone()) {
                    println!("   🔎 [DNSSD] service type discovered: {fullname}");
                    if let Ok(per_type) = daemon.browse(&fullname) {
                        let tx = tx.clone();
                        std::thread::spawn(move || {
                            while let Ok(ev) = per_type.recv() {
                                from_the_wire(&ev);
                                if let Some(plain) = translate(ev) {
                                    if tx.send(plain).is_err() {
                                        return;
                                    }
                                }
                            }
                        });
                    }
                }
            }
        }
    });
    Ok(rx)
}

/// TRAFFIC, counted for the loopback telemetry (ROAD-3472): the one fact that
/// moves this agent from `running` to `serving`. A found, resolved or removed
/// service is something the LAN said in mDNS; the daemon's search start/stop
/// events are its own timers and are not packets.
fn from_the_wire(event: &ServiceEvent) {
    if matches!(
        event,
        ServiceEvent::ServiceFound(..) | ServiceEvent::ServiceResolved(..) | ServiceEvent::ServiceRemoved(..)
    ) {
        apk_plugin_runner::loopback::packet_received();
    }
}

/// The library's event as this crate's — `None` for the ones nothing here reads.
fn translate(event: ServiceEvent) -> Option<Event> {
    match event {
        ServiceEvent::ServiceResolved(info) => {
            let mut addresses: Vec<String> = info.addresses.iter().map(|a| a.to_string()).collect();
            addresses.sort();
            Some(Event::Resolved(Service {
                ty_domain: info.ty_domain.clone(),
                fullname: info.fullname.clone(),
                host: info.host.clone(),
                addresses,
                port: info.port,
                txt: info.txt_properties.iter().map(|p| (p.key().to_string(), p.val_str().to_string())).collect(),
            }))
        }
        ServiceEvent::ServiceRemoved(ty_domain, fullname) => Some(Event::Removed { ty_domain, fullname }),
        _ => None,
    }
}
